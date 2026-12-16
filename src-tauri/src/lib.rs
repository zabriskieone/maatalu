//! The Maatalu app: the window, the dictation shortcut, and the commands the interface calls.
//! The logic lives in `maatalu-core`; this file connects it to the system.

use maatalu_core::catalog::{Catalog, Hardware, Kind, Model, Recommendation};
use maatalu_core::cleanup;
use maatalu_core::history::{self, Dictation};
use maatalu_core::settings::Settings;
use maatalu_core::shortcut::{Check, Platform, Shortcut};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

struct AppState {
    catalog: Catalog,
    settings: Mutex<Settings>,
    data_dir: PathBuf,
}

impl AppState {
    fn settings_path(&self) -> PathBuf { self.data_dir.join("settings.json") }
    fn history_path(&self) -> PathBuf { self.data_dir.join("history.jsonl") }
    fn models_dir(&self) -> PathBuf { self.data_dir.join("models") }
}

fn platform() -> Platform {
    if cfg!(target_os = "macos") { Platform::Mac } else { Platform::Windows }
}

fn hardware() -> Hardware {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    Hardware {
        memory_gb: sys.total_memory() as f64 / 1_073_741_824.0,
        apple_silicon: cfg!(all(target_os = "macos", target_arch = "aarch64")),
        // GPU detection arrives with the speech engine; Vulkan and Metal builds use it automatically.
        has_gpu: false,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModelView {
    #[serde(flatten)]
    model: Model,
    installed: bool,
    runs_here: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SystemInfo {
    platform: Platform,
    memory_gb: f64,
    apple_silicon: bool,
    version: String,
    recommendation: Recommendation,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    id: String,
    received: u64,
    total: u64,
    done: bool,
    error: Option<String>,
}

// MARK: commands

#[tauri::command]
fn system_info(state: State<AppState>) -> SystemInfo {
    let hw = hardware();
    SystemInfo {
        platform: platform(),
        memory_gb: (hw.memory_gb * 10.0).round() / 10.0,
        apple_silicon: hw.apple_silicon,
        version: env!("CARGO_PKG_VERSION").to_string(),
        recommendation: state.catalog.recommend(hw),
    }
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> Settings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
fn save_settings(app: AppHandle, state: State<AppState>, settings: Settings) -> Result<(), String> {
    let old = state.settings.lock().unwrap().shortcut.clone();
    settings.save(&state.settings_path()).map_err(|e| format!("Couldn't save settings: {e}"))?;
    let new = settings.shortcut.clone();
    *state.settings.lock().unwrap() = settings;
    if old != new { register_shortcut(&app, Some(&old), &new)?; }
    Ok(())
}

#[tauri::command]
fn check_shortcut(shortcut: Shortcut) -> Check {
    shortcut.check(platform())
}

#[tauri::command]
fn display_shortcut(shortcut: Shortcut) -> String {
    shortcut.display(platform())
}

#[tauri::command]
fn list_models(state: State<AppState>) -> Vec<ModelView> {
    let dir = state.models_dir();
    state.catalog.models.iter().map(|m| ModelView {
        installed: match m.engine.as_str() {
            "apple" => cfg!(target_os = "macos"),
            _ => m.download.as_ref().map(|d| dir.join(&d.filename).exists()).unwrap_or(false),
        },
        runs_here: m.runs_in_this_version(),
        model: m.clone(),
    }).collect()
}

#[tauri::command]
fn delete_model(state: State<AppState>, id: String) -> Result<(), String> {
    let m = state.catalog.get(&id).ok_or("Unknown model")?;
    let d = m.download.as_ref().ok_or("Nothing to delete")?;
    std::fs::remove_file(state.models_dir().join(&d.filename)).map_err(|e| e.to_string())
}

/// Downloads a model in the background, reporting progress as "download-progress" events, and
/// checks its SHA-256 when the catalogue has one. A partial file never takes the final name.
#[tauri::command]
async fn download_model(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    use futures_util::StreamExt;
    use sha2::{Digest, Sha256};
    use tokio::io::AsyncWriteExt;
    let m = state.catalog.get(&id).ok_or("Unknown model")?.clone();
    let d = m.download.clone().ok_or("This model has nothing to download")?;
    let dir = state.models_dir();
    tokio::fs::create_dir_all(&dir).await.map_err(|e| e.to_string())?;
    let part = dir.join(format!("{}.part", d.filename));
    let emit = |received: u64, total: u64, done: bool, error: Option<String>| {
        let _ = app.emit("download-progress", Progress { id: id.clone(), received, total, done, error });
    };
    let result: Result<(), String> = async {
        let resp = reqwest::get(&d.url).await.map_err(|e| format!("Couldn't reach Hugging Face: {e}"))?;
        if !resp.status().is_success() { return Err(format!("The download failed ({}).", resp.status())); }
        let total = resp.content_length().unwrap_or(m.size_bytes);
        let mut file = tokio::fs::File::create(&part).await.map_err(|e| e.to_string())?;
        let mut hasher = Sha256::new();
        let mut received = 0u64;
        let mut last = 0u64;
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| format!("The download stopped: {e}"))?;
            hasher.update(&chunk);
            file.write_all(&chunk).await.map_err(|e| e.to_string())?;
            received += chunk.len() as u64;
            if received - last > 4_000_000 { last = received; emit(received, total, false, None); }
        }
        file.flush().await.map_err(|e| e.to_string())?;
        if let Some(want) = &d.sha256 {
            let got = format!("{:x}", hasher.finalize());
            if &got != want { return Err("The file didn't match its checksum, so it wasn't kept.".into()); }
        }
        tokio::fs::rename(&part, dir.join(&d.filename)).await.map_err(|e| e.to_string())?;
        emit(received, total, true, None);
        Ok(())
    }.await;
    if let Err(e) = &result {
        let _ = tokio::fs::remove_file(&part).await;
        emit(0, 0, true, Some(e.clone()));
    }
    result
}

#[tauri::command]
fn recent_dictations(state: State<AppState>, limit: usize) -> Vec<Dictation> {
    history::recent(&state.history_path(), limit)
}

#[tauri::command]
fn clean_text(state: State<AppState>, text: String) -> String {
    cleanup::clean(&text, &state.settings.lock().unwrap().cleanup)
}

#[tauri::command]
fn speech_model_count(state: State<AppState>) -> usize {
    state.catalog.of_kind(Kind::Speech).count()
}

// MARK: dictation shortcut

/// Registers the dictation shortcut. Pressing and releasing it sends "dictation" events
/// ("start" / "stop") to the window; the speech engine listens for them.
fn register_shortcut(app: &AppHandle, old: Option<&Shortcut>, new: &Shortcut) -> Result<(), String> {
    let gs = app.global_shortcut();
    if let Some(old) = old { let _ = gs.unregister(old.accelerator().as_str()); }
    let accel = new.accelerator();
    gs.on_shortcut(accel.as_str(), |app, _sc, event| {
        let state = match event.state() { ShortcutState::Pressed => "start", ShortcutState::Released => "stop" };
        let _ = app.emit("dictation", state);
    })
    .map_err(|e| format!("Couldn't use {accel} as the shortcut: {e}. Another app may already use it."))
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let data_dir = app.path().app_data_dir().expect("an app data folder");
            let settings = Settings::load(&data_dir.join("settings.json"));
            let shortcut = settings.shortcut.clone();
            let days = settings.keep_history_days;
            app.manage(AppState { catalog: Catalog::bundled(), settings: Mutex::new(settings), data_dir: data_dir.clone() });
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let _ = history::prune(&data_dir.join("history.jsonl"), days, now);
            if let Err(e) = register_shortcut(app.handle(), None, &shortcut) {
                eprintln!("{e}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            system_info, get_settings, save_settings, check_shortcut, display_shortcut, list_models,
            delete_model, download_model, recent_dictations, clean_text, speech_model_count
        ])
        .run(tauri::generate_context!())
        .expect("Maatalu failed to start");
}

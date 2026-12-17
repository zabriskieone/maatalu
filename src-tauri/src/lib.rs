//! The Maatalu app: the window, the menu-bar icon, the dictation shortcut, and the commands the
//! interface calls. The logic lives in `maatalu-core`; this file connects it to the system.

mod ai;
mod importer;
mod meaning;
mod meeting;
mod paster;
mod recorder;
mod speech;

use maatalu_core::ask::{self, Passage};
use maatalu_core::assist;
use maatalu_core::catalog::{Catalog, Hardware, Kind, Model, Recommendation};
use maatalu_core::cleanup;
use maatalu_core::history::{self, Dictation};
use maatalu_core::library::{self, Attachment, Note, Segment, Source};
use maatalu_core::settings::{Mode, Settings};
use maatalu_core::shortcut::{Check, Platform, Shortcut};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

struct Recording {
    started: Instant,
    app: paster::FrontApp,
}

struct AppState {
    catalog: Catalog,
    settings: Mutex<Settings>,
    data_dir: PathBuf,
    mic: recorder::Mic,
    engine: Arc<speech::Engine>,
    recording: Mutex<Option<Recording>>,
    /// True while a dictation is being transcribed and pasted.
    busy: Arc<AtomicBool>,
    meeting: Mutex<Option<meeting::Meeting>>,
    /// No settings file existed when Maatalu started: a fresh install, so there's no "What's new" to show.
    first_run: bool,
}

impl AppState {
    fn settings_path(&self) -> PathBuf { self.data_dir.join("settings.json") }
    fn history_path(&self) -> PathBuf { self.data_dir.join("history.jsonl") }
    fn models_dir(&self) -> PathBuf { self.data_dir.join("models") }
    fn library_dir(&self) -> PathBuf { self.data_dir.join("library") }
    fn custom_dir(&self) -> PathBuf { self.data_dir.join("models").join("custom") }
    fn recordings_dir(&self) -> PathBuf { self.data_dir.join("recordings") }
    /// Files added to a note, in a folder per note.
    fn attachments_dir(&self, id: &str) -> PathBuf { self.data_dir.join("attachments").join(id) }
    fn meaning_path(&self) -> PathBuf { self.data_dir.join("meaning.bin") }

    /// The first downloaded speaker-labelling model, if any.
    fn speaker_model(&self) -> Option<PathBuf> {
        self.catalog.of_kind(Kind::Speakers)
            .filter(|m| m.runs_in_this_version())
            .filter_map(|m| m.download.as_ref().map(|d| self.models_dir().join(&d.filename)))
            .find(|p| p.exists())
    }

    /// The file for a model id: a catalogue download, or one you imported ("custom:<file>").
    fn model_file(&self, id: &str) -> Result<PathBuf, String> {
        if let Some(name) = id.strip_prefix("custom:") {
            let p = self.custom_dir().join(name);
            return if p.exists() { Ok(p) } else { Err("That imported model isn't on this computer any more.".into()) };
        }
        let m = self.catalog.get(id).ok_or("Pick a speech model in Models first.")?;
        if !m.runs_in_this_version() { return Err(format!("{} doesn't run in this version yet. Pick another in Models.", m.name)); }
        let d = m.download.as_ref().ok_or("This model has nothing to download.")?;
        let p = self.models_dir().join(&d.filename);
        if p.exists() { Ok(p) } else { Err(format!("Download {} in Models first.", m.name)) }
    }
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn new_id() -> String {
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{n:x}")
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
    /// Measured accuracy, when the Open ASR Leaderboard has measured this model.
    accuracy: Option<maatalu_core::catalog::Accuracy>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SystemInfo {
    platform: Platform,
    memory_gb: f64,
    apple_silicon: bool,
    version: String,
    recommendation: Recommendation,
    first_run: bool,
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

/// Sent as "dictation" events to the window and reflected in the menu-bar icon.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DictationEvent {
    /// "listening", "transcribing", "done" or "error".
    state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outcome: Option<paster::Outcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    app: Option<String>,
}

impl DictationEvent {
    fn state(state: &'static str) -> Self { DictationEvent { state, text: None, outcome: None, message: None, app: None } }
    fn error(message: String) -> Self { DictationEvent { message: Some(message), ..Self::state("error") } }
}

fn announce(app: &AppHandle, e: DictationEvent) {
    set_tray_state(app, e.state);
    pill_state(app, e.state);
    let _ = app.emit("dictation", e);
}

// MARK: presence (login item, Dock, menu bar), sounds and the listening pill

/// Shows the main window, giving Maatalu its Dock icon while the window is open.
fn show_main(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    if let Some(w) = app.get_webview_window("main") { let _ = w.unminimize(); let _ = w.show(); let _ = w.set_focus(); }
}

/// With the Dock switch off, the Dock icon shows only while the main window is open.
fn update_dock(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let keep = app.state::<AppState>().settings.lock().unwrap().dock_icon;
        let open = app.get_webview_window("main").and_then(|w| w.is_visible().ok()).unwrap_or(false);
        let _ = app.set_activation_policy(if keep || open { tauri::ActivationPolicy::Regular } else { tauri::ActivationPolicy::Accessory });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Applies Open at login, the menu-bar icon and the Dock icon from settings.
fn apply_presence(app: &AppHandle) {
    let s = app.state::<AppState>().settings.lock().unwrap().clone();
    {
        use tauri_plugin_autostart::ManagerExt;
        // A copy still on the disk image would vanish once it's ejected, so it is never made a login item.
        let on_image = std::env::current_exe().map(|p| p.starts_with("/Volumes/")).unwrap_or(false);
        let want = s.open_at_login && !on_image;
        let al = app.autolaunch();
        if al.is_enabled().unwrap_or(!want) != want {
            if let Err(e) = if want { al.enable() } else { al.disable() } { eprintln!("Couldn't change Open at login: {e}"); }
        }
    }
    if let Some(t) = app.tray_by_id("main") { let _ = t.set_visible(s.show_in_menu_bar); }
    update_dock(app);
}

/// A short system sound when listening starts and stops, if Sounds is on. Mac only for now.
fn chime(app: &AppHandle, name: &'static str) {
    if !app.state::<AppState>().settings.lock().unwrap().sounds { return; }
    #[cfg(target_os = "macos")]
    std::thread::spawn(move || {
        let _ = std::process::Command::new("/usr/bin/afplay").args(["-v", "0.35", &format!("/System/Library/Sounds/{name}.aiff")]).status();
    });
    #[cfg(not(target_os = "macos"))]
    let _ = name;
}

/// Counts pill updates, so a delayed hide doesn't hide a newer dictation's pill.
static PILL_TURN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The listening pill: a small window that floats above other apps without ever taking focus, so the
/// text still goes to the app you were typing in.
fn build_pill(app: &AppHandle) -> tauri::Result<()> {
    tauri::WebviewWindowBuilder::new(app, "pill", tauri::WebviewUrl::App("index.html?pill".into()))
        .title("Maatalu").inner_size(PILL_W, PILL_H).resizable(false).decorations(false).transparent(true)
        .shadow(false).always_on_top(true).visible_on_all_workspaces(true).skip_taskbar(true)
        .focusable(false).focused(false).visible(false).build()?;
    Ok(())
}
const PILL_W: f64 = 248.0;
const PILL_H: f64 = 64.0;

fn place_pill(app: &AppHandle, w: &tauri::WebviewWindow) {
    // Bottom centre of the screen the pointer is on, above the Dock.
    let monitor = app.cursor_position().ok().and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    if let Some(m) = monitor {
        let scale = m.scale_factor();
        let area = m.work_area();
        let (x, y) = (area.position.x as f64 / scale, area.position.y as f64 / scale);
        let (ww, hh) = (area.size.width as f64 / scale, area.size.height as f64 / scale);
        let _ = w.set_position(tauri::LogicalPosition::new(x + (ww - PILL_W) / 2.0, y + hh - PILL_H - 28.0));
    }
}

fn pill_state(app: &AppHandle, state: &str) {
    let Some(w) = app.get_webview_window("pill") else { return };
    let turn = PILL_TURN.fetch_add(1, Ordering::SeqCst) + 1;
    if !app.state::<AppState>().settings.lock().unwrap().listening_pill { let _ = w.hide(); return; }
    match state {
        "listening" => { place_pill(app, &w); let _ = w.show(); }
        "transcribing" => { let _ = w.show(); }
        _ => {
            // Leave the result up for a moment, then go.
            let w = w.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1800));
                if PILL_TURN.load(Ordering::SeqCst) == turn { let _ = w.hide(); }
            });
        }
    }
}

// MARK: dictation

/// Starts listening, remembering which app had focus so the text goes back there.
fn begin_dictation(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.busy.load(Ordering::SeqCst) || state.recording.lock().unwrap().is_some() { return; }
    let front = paster::front_app();
    chime(app, "Tink");
    match state.mic.start() {
        Ok(_) => {
            *state.recording.lock().unwrap() = Some(Recording { started: Instant::now(), app: front.clone() });
            announce(app, DictationEvent { app: Some(front.name), ..DictationEvent::state("listening") });
        }
        Err(e) => announce(app, DictationEvent::error(e)),
    }
}

/// Stops listening, then transcribes, tidies and delivers the text on a worker thread.
fn end_dictation(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(rec) = state.recording.lock().unwrap().take() else { return };
    let pcm = match state.mic.stop() {
        Ok(p) => p,
        Err(e) => return announce(app, DictationEvent::error(e)),
    };
    chime(app, "Pop");
    let duration_ms = rec.started.elapsed().as_millis() as u64;
    if maatalu_core::audio::is_silent(&pcm) && pcm.len() > 16_000 / 2 {
        return announce(app, DictationEvent::error(recorder::SILENT.into()));
    }
    let settings = state.settings.lock().unwrap().clone();
    let model_file = state.model_file(&settings.dictation_model);
    let (engine, busy, history_path, library_dir) = (state.engine.clone(), state.busy.clone(), state.history_path(), state.library_dir());
    busy.store(true, Ordering::SeqCst);
    announce(app, DictationEvent::state("transcribing"));
    let app = app.clone();
    std::thread::spawn(move || {
        // Only the stretch where you spoke goes to the model; with no speech at all, nothing does,
        // so a quiet room can't turn into made-up words.
        let Some(pcm) = engine.trim_to_speech(pcm) else {
            busy.store(false, Ordering::SeqCst);
            return announce(&app, DictationEvent { message: Some("Didn't hear anyone speak.".into()), ..DictationEvent::state("done") });
        };
        let result = model_file.and_then(|path| engine.transcribe(&path, &pcm, &settings.language, &settings.cleanup.custom_words, false));
        busy.store(false, Ordering::SeqCst);
        let heard = match result {
            Ok(h) => h,
            Err(e) => return announce(&app, DictationEvent::error(e)),
        };
        let text = cleanup::clean(&heard.text, &settings.cleanup);
        if text.is_empty() {
            return announce(&app, DictationEvent { message: Some("Didn't catch any words.".into()), ..DictationEvent::state("done") });
        }
        let plan = settings.paste.plan(&rec.app.id, paster::secure_field());
        let outcome = paster::deliver(&text, plan);
        if outcome == paster::Outcome::Failed {
            // Next time, type into this app instead of pasting.
            let state = app.state::<AppState>();
            let mut s = state.settings.lock().unwrap();
            if let maatalu_core::paste::Plan::Use(m) = plan { s.paste.learn_failure(&rec.app.id, m); }
            let _ = s.save(&state.settings_path());
        }
        let id = new_id();
        let _ = history::append(&history_path, &Dictation { id: id.clone(), text: text.clone(), app: rec.app.name.clone(), at: now_secs(), model: settings.dictation_model.clone(), duration_ms });
        let _ = library::save(&library_dir, &Note {
            title: Note::title_from(&text), id, source: Source::Dictation, created: now_secs(), duration_ms,
            model: settings.dictation_model.clone(), file_name: String::new(), audio: String::new(), summary: None, my_notes: String::new(), attachments: Vec::new(),
            segments: vec![Segment { start_ms: 0, end_ms: duration_ms, speaker: None, text: text.clone() }],
        });
        let message = match (outcome, plan) {
            (_, maatalu_core::paste::Plan::SecureField) => Some("A password field had focus, so the text is on the clipboard instead.".into()),
            (paster::Outcome::NeedsPermission, _) => Some("Allow Maatalu under Privacy & Security → Accessibility so it can paste for you. This time the text is on the clipboard.".into()),
            (paster::Outcome::Failed, _) => Some("Couldn't paste, so the text is on the clipboard. Next time Maatalu will type it in this app.".into()),
            (paster::Outcome::Copied, _) => Some("Copied. Paste it where you like.".into()),
            _ => None,
        };
        announce(&app, DictationEvent { text: Some(text), outcome: Some(outcome), message, app: Some(rec.app.name), ..DictationEvent::state("done") });
    });
}

fn on_shortcut(app: &AppHandle, pressed: bool) {
    let state = app.state::<AppState>();
    let mode = state.settings.lock().unwrap().mode;
    let recording = state.recording.lock().unwrap().is_some();
    match (mode, pressed, recording) {
        (Mode::Hold, true, false) | (Mode::Toggle, true, false) => begin_dictation(app),
        (Mode::Hold, false, true) | (Mode::Toggle, true, true) => end_dictation(app),
        _ => {}
    }
}

// MARK: menu-bar icon

fn set_tray_state(app: &AppHandle, state: &str) {
    if let Some(tray) = app.tray_by_id("main") {
        let tip = match state {
            "listening" => "Maatalu · listening",
            "transcribing" => "Maatalu · writing it down",
            _ => "Maatalu",
        };
        let _ = tray.set_tooltip(Some(tip));
        #[cfg(target_os = "macos")]
        let _ = tray.set_title(if state == "listening" { Some("●") } else { None });
    }
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::TrayIconBuilder;
    let open = MenuItem::with_id(app, "open", "Open Maatalu", true, None::<&str>)?;
    let dictate = MenuItem::with_id(app, "dictate", "Start or stop dictation", true, None::<&str>)?;
    let meet = MenuItem::with_id(app, "meeting", "Record a meeting…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Maatalu", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &dictate, &meet, &PredefinedMenuItem::separator(app)?, &quit])?;
    let mut builder = TrayIconBuilder::with_id("main").tooltip("Maatalu").menu(&menu).show_menu_on_left_click(true)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "open" => show_main(app),
            "dictate" => {
                let recording = app.state::<AppState>().recording.lock().unwrap().is_some();
                if recording { end_dictation(app) } else { begin_dictation(app) }
            }
            "meeting" => { show_main(app); let _ = app.emit("navigate", "meeting"); },
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() { builder = builder.icon(icon.clone()); }
    builder.build(app)?;
    Ok(())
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
        first_run: state.first_run,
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
    apply_presence(&app);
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
        accuracy: state.catalog.accuracy(&m.id).cloned(),
        model: m.clone(),
    }).collect()
}

/// Where the accuracy figures on the Models screen come from, and when they were read.
#[tauri::command]
fn accuracy_source(state: State<AppState>) -> maatalu_core::catalog::AccuracySource {
    state.catalog.accuracy_source.clone()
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
fn toggle_dictation(app: AppHandle, state: State<AppState>) {
    let recording = state.recording.lock().unwrap().is_some();
    if recording { end_dictation(&app) } else { begin_dictation(&app) }
}

#[tauri::command]
fn mic_level(state: State<AppState>) -> f32 {
    state.mic.level()
}

/// Loads the dictation model in the background so the first dictation is quick.
#[tauri::command]
fn preload_model(state: State<AppState>) {
    let id = state.settings.lock().unwrap().dictation_model.clone();
    if let Ok(path) = state.model_file(&id) {
        let engine = state.engine.clone();
        std::thread::spawn(move || { let _ = engine.preload(&path); });
    }
}

// ---- Summaries and Ask ----

#[tauri::command]
async fn ai_status(state: State<'_, AppState>) -> Result<ai::Status, String> {
    let settings = state.settings.lock().unwrap().clone();
    Ok(ai::status(&settings))
}

#[tauri::command]
async fn set_api_key(state: State<'_, AppState>, provider: String, key: String) -> Result<ai::Status, String> {
    ai::set_key(&provider, &key)?;
    let settings = state.settings.lock().unwrap().clone();
    Ok(ai::status(&settings))
}

/// Sends a tiny request to check the engine works; returns what it said.
#[tauri::command]
async fn test_ai(state: State<'_, AppState>) -> Result<String, String> {
    let settings = state.settings.lock().unwrap().clone();
    let engine = ai::current(&settings)?;
    let p = assist::Prompt { system: "Reply with one short sentence.".into(), user: "Say hello and name yourself.".into(), schema: None, max_tokens: 1_000 };
    let reply = ai::complete(&engine, &p).await?;
    Ok(format!("{} answered: {}", engine.label(), reply.trim().chars().take(200).collect::<String>()))
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SummaryProgress { id: String, step: usize, steps: usize }

/// Summarises a note, in parts if it's long for the engine, and saves the summary with it.
#[tauri::command]
async fn summarize_note(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<Note, String> {
    let settings = state.settings.lock().unwrap().clone();
    let engine = ai::current(&settings)?;
    let dir = state.library_dir();
    let note = library::list(&dir).into_iter().find(|n| n.id == id).ok_or("That note is gone.")?;
    let mut summary = ai::summarize(&engine, &note, |step, steps| { let _ = app.emit("summary-progress", SummaryProgress { id: id.clone(), step, steps }); }).await?;
    summary.engine = engine.label();
    summary.created = now_secs();
    // Read the note again: it may have been renamed while the summary was being written.
    let mut fresh = library::list(&dir).into_iter().find(|n| n.id == id).ok_or("That note was deleted.")?;
    fresh.summary = Some(summary);
    library::save(&dir, &fresh).map_err(|e| format!("Couldn't save the summary: {e}"))?;
    Ok(fresh)
}

#[tauri::command]
fn clear_summary(state: State<AppState>, id: String) -> Result<(), String> {
    let dir = state.library_dir();
    let mut note = library::list(&dir).into_iter().find(|n| n.id == id).ok_or("That note is gone.")?;
    note.summary = None;
    library::save(&dir, &note).map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    question: String,
    /// The engine's answer, with [n] marks pointing into `passages` (1-based); none without an engine.
    answer: Option<String>,
    engine: Option<String>,
    /// The passages the answer was written from, or the best matches when there's no answer.
    passages: Vec<Passage>,
    /// The passage numbers the answer cites, in order.
    cited: Vec<usize>,
    /// Why there's no answer, when there isn't one.
    problem: Option<String>,
    /// Whether passages were also matched by meaning (on a Mac), not just by words.
    by_meaning: bool,
}

/// Answers a question from the Library (or one note) with an AI engine; falls back to the best matching moments.
#[tauri::command]
async fn ask_library(state: State<'_, AppState>, question: String, note_id: Option<String>) -> Result<Answer, String> {
    let question = question.trim().to_string();
    if question.is_empty() { return Err("Type a question first.".into()); }
    let settings = state.settings.lock().unwrap().clone();
    let mut notes = library::list(&state.library_dir());
    if let Some(id) = &note_id { notes.retain(|n| &n.id == id); }
    // Rank by words and, on a Mac, by meaning. Making vectors for new passages can take a moment the first time.
    let (index, whole) = (state.meaning_path(), note_id.is_none());
    let (ranked, by_meaning, notes) = {
        let q = question.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let mut embed = |query: &str, texts: &[String]| meaning::vectors(&index, query, texts, whole);
            let (ranked, used) = ask::search_hybrid(&notes, &q, 40, &mut embed);
            (ranked, used, notes)
        }).await.map_err(|e| e.to_string())?
    };
    let best: Vec<Passage> = ranked.iter().take(8).cloned().collect();
    let none = |problem: String, passages: Vec<Passage>| Answer { question: question.clone(), answer: None, engine: None, passages, cited: vec![], problem: Some(problem), by_meaning };
    let engine = match ai::current(&settings) {
        Ok(e) => e,
        Err(why) => return Ok(none(why, best)),
    };
    match ai::answer(&engine, &notes, &question, ranked).await {
        Ok((reply, passages, cited)) => Ok(Answer { question, answer: Some(reply), engine: Some(engine.label()), passages, cited, problem: None, by_meaning }),
        Err(e) => Ok(none(e, best)),
    }
}

#[tauri::command]
fn library_list(state: State<AppState>) -> Vec<Note> {
    library::list(&state.library_dir())
}

#[tauri::command]
fn library_delete(state: State<AppState>, id: String) -> Result<(), String> {
    let dir = state.library_dir();
    if let Some(n) = library::list(&dir).into_iter().find(|n| n.id == id) {
        if !n.audio.is_empty() && !n.audio.contains(['/', '\\']) { let _ = std::fs::remove_file(state.recordings_dir().join(&n.audio)); }
        if !n.attachments.is_empty() && safe_id(&id) { let _ = std::fs::remove_dir_all(state.attachments_dir(&id)); }
    }
    library::delete(&dir, &id).map_err(|e| e.to_string())
}

/// Note ids are generated hex; anything else is refused before it touches a path.
fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn load_note(state: &AppState, id: &str) -> Result<Note, String> {
    if !safe_id(id) { return Err("That note is gone.".into()); }
    library::list(&state.library_dir()).into_iter().find(|n| n.id == id).ok_or_else(|| "That note is gone.".into())
}

/// The most one added file may be.
const MAX_ATTACHMENT_BYTES: u64 = 500 * 1024 * 1024;

#[tauri::command]
fn note_set_notes(state: State<AppState>, id: String, text: String) -> Result<Note, String> {
    let mut note = load_note(&state, &id)?;
    note.my_notes = text.trim_end().chars().take(100_000).collect();
    library::save(&state.library_dir(), &note).map_err(|e| e.to_string())?;
    Ok(note)
}

/// Copies files into the note's folder and reads their text where Maatalu can.
#[tauri::command]
async fn note_add_files(state: State<'_, AppState>, id: String, paths: Vec<String>) -> Result<Note, String> {
    let mut note = load_note(&state, &id)?;
    let dir = state.attachments_dir(&id);
    let library_dir = state.library_dir();
    tauri::async_runtime::spawn_blocking(move || {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut skipped = Vec::new();
        for p in paths {
            let src = PathBuf::from(&p);
            let name = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
            let meta = match std::fs::metadata(&src) { Ok(m) if m.is_file() => m, _ => { skipped.push(name); continue } };
            if meta.len() > MAX_ATTACHMENT_BYTES { skipped.push(format!("{name} (over 500 MB)")); continue; }
            let taken: Vec<String> = note.attachments.iter().map(|a| a.file.clone()).collect();
            let file = library::stored_name(&name, &taken);
            std::fs::copy(&src, dir.join(&file)).map_err(|e| format!("Couldn't copy {name}: {e}"))?;
            let text = match std::fs::read(dir.join(&file)) {
                Ok(b) if meta.len() <= 20 * 1024 * 1024 => library::attachment_text(&name, &b),
                _ => String::new(),
            };
            note.attachments.push(Attachment { file, name, added: now_secs(), bytes: meta.len(), text });
        }
        library::save(&library_dir, &note).map_err(|e| e.to_string())?;
        if !skipped.is_empty() && note.attachments.is_empty() { return Err(format!("Couldn't add {}.", skipped.join(", "))); }
        Ok(note)
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn note_remove_file(state: State<AppState>, id: String, file: String) -> Result<Note, String> {
    let mut note = load_note(&state, &id)?;
    let Some(i) = note.attachments.iter().position(|a| a.file == file) else { return Ok(note) };
    note.attachments.remove(i);
    if !file.contains(['/', '\\']) && !file.starts_with('.') { let _ = std::fs::remove_file(state.attachments_dir(&id).join(&file)); }
    library::save(&state.library_dir(), &note).map_err(|e| e.to_string())?;
    Ok(note)
}

/// Opens an added file in the app the computer uses for it.
#[tauri::command]
fn note_open_file(app: AppHandle, state: State<AppState>, id: String, file: String) -> Result<(), String> {
    let note = load_note(&state, &id)?;
    let a = note.attachments.iter().find(|a| a.file == file).ok_or("That file is gone.")?;
    let path = state.attachments_dir(&id).join(&a.file);
    if !path.exists() { return Err("That file is gone from Maatalu's folder.".into()); }
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_path(path.to_string_lossy().to_string(), None::<&str>).map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Update {
    version: String,
    /// The release page, with what's new.
    page: String,
    /// The file for this computer, when the release has one.
    download: Option<String>,
}

/// Asks GitHub for the latest Maatalu release. Only the request itself is sent: no notes, settings or ids.
#[tauri::command]
async fn check_update() -> Result<Option<Update>, String> {
    let current = env!("CARGO_PKG_VERSION");
    let res = reqwest::Client::builder().timeout(std::time::Duration::from_secs(15)).build().map_err(|e| e.to_string())?
        .get("https://api.github.com/repos/zabriskieone/maatalu/releases/latest")
        .header("User-Agent", format!("Maatalu/{current}"))
        .header("Accept", "application/vnd.github+json")
        .send().await.map_err(|_| "Couldn't reach GitHub. Check your connection.".to_string())?;
    // No published release yet.
    if res.status() == reqwest::StatusCode::NOT_FOUND { return Ok(None); }
    if !res.status().is_success() { return Err(format!("GitHub answered {}.", res.status())); }
    let v: serde_json::Value = serde_json::from_slice(&res.bytes().await.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let tag = v.get("tag_name").and_then(|t| t.as_str()).unwrap_or_default();
    if v.get("draft").and_then(|d| d.as_bool()) == Some(true) || !maatalu_core::update::is_newer(tag, current) { return Ok(None); }
    let assets: Vec<(String, String)> = v.get("assets").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| {
        Some((x.get("name")?.as_str()?.to_string(), x.get("browser_download_url")?.as_str()?.to_string()))
    }).collect()).unwrap_or_default();
    let names: Vec<&str> = assets.iter().map(|(n, _)| n.as_str()).collect();
    let pick = maatalu_core::update::pick_download(&names, std::env::consts::OS, std::env::consts::ARCH);
    // Only links on GitHub are opened.
    let page = v.get("html_url").and_then(|u| u.as_str()).filter(|u| u.starts_with("https://github.com/")).unwrap_or("https://github.com/zabriskieone/maatalu/releases/latest");
    Ok(Some(Update {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        page: page.to_string(),
        download: pick.map(|i| assets[i].1.clone()).filter(|u| u.starts_with("https://github.com/")),
    }))
}

#[tauri::command]
fn library_rename(state: State<AppState>, id: String, title: String) -> Result<(), String> {
    let dir = state.library_dir();
    let mut note = library::list(&dir).into_iter().find(|n| n.id == id).ok_or("That note is gone.")?;
    note.title = title.trim().chars().take(120).collect();
    library::save(&dir, &note).map_err(|e| e.to_string())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportProgress {
    file: String,
    /// 0–1
    done: f32,
    finished: bool,
    error: Option<String>,
    note_id: Option<String>,
}

/// Imports audio, video and transcript files into the Library. Audio is transcribed with the
/// chosen model (`model` may be empty for the meeting model). Progress arrives as
/// "import-progress" events, one file at a time.
#[tauri::command]
fn import_files(app: AppHandle, state: State<AppState>, paths: Vec<String>, model: Option<String>, language: Option<String>) -> Result<(), String> {
    let settings = state.settings.lock().unwrap().clone();
    let model_id = model.filter(|m| !m.is_empty()).unwrap_or(settings.meeting_model.clone());
    let language = language.unwrap_or(settings.language.clone());
    let needs_model = paths.iter().any(|p| library::import_kind(p) == Some(Source::ImportedAudio));
    let model_file = if needs_model { Some(state.model_file(&model_id)?) } else { None };
    let (engine, dir, words) = (state.engine.clone(), state.library_dir(), settings.cleanup.custom_words.clone());
    std::thread::spawn(move || {
        for p in paths {
            let path = PathBuf::from(&p);
            let file = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            let send = |done: f32, finished: bool, error: Option<String>, note_id: Option<String>| {
                let _ = app.emit("import-progress", ImportProgress { file: file.clone(), done, finished, error, note_id });
            };
            send(0.0, false, None, None);
            let result: Result<Note, String> = (|| {
                let stem = path.file_stem().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| "Imported".into());
                match library::import_kind(&file) {
                    Some(Source::ImportedText) => {
                        let text = std::fs::read_to_string(&path).map_err(|e| format!("Couldn't read the file: {e}"))?;
                        let segments = library::parse_transcript(&file, &text);
                        if segments.is_empty() { return Err("There's no text in this file.".into()); }
                        let duration_ms = segments.iter().map(|s| s.end_ms).max().unwrap_or(0);
                        Ok(Note { id: new_id(), title: stem, source: Source::ImportedText, created: now_secs(), duration_ms, model: String::new(), file_name: file.clone(), audio: String::new(), summary: None, my_notes: String::new(), attachments: Vec::new(), segments })
                    }
                    Some(_) => {
                        let pcm = importer::load_audio(&path)?;
                        let mf = model_file.as_ref().ok_or("No model")?;
                        let heard = engine.transcribe_long(mf, &pcm, &language, &words, true, |d| send(d * 0.99, false, None, None))?;
                        if heard.segments.is_empty() { return Err("Didn't hear any speech in this file.".into()); }
                        let duration_ms = (pcm.len() as u64 * 1000) / importer::RATE as u64;
                        Ok(Note { id: new_id(), title: stem, source: Source::ImportedAudio, created: now_secs(), duration_ms, model: model_id.clone(), file_name: file.clone(), audio: String::new(), summary: None, my_notes: String::new(), attachments: Vec::new(), segments: heard.segments })
                    }
                    None => Err("Maatalu can't import this kind of file.".into()),
                }
            })();
            match result.and_then(|n| library::save(&dir, &n).map(|_| n.id).map_err(|e| e.to_string())) {
                Ok(id) => send(1.0, true, None, Some(id)),
                Err(e) => send(1.0, true, Some(e), None),
            }
        }
    });
    Ok(())
}

/// Copies your own GGUF model into Maatalu so it appears in Models as "custom:<file>".
#[tauri::command]
fn import_model(state: State<AppState>, path: String) -> Result<String, String> {
    let src = PathBuf::from(&path);
    let name = src.file_name().ok_or("Pick a model file.")?.to_string_lossy().into_owned();
    if !name.to_ascii_lowercase().ends_with(".gguf") {
        return Err("Maatalu runs speech models in GGUF format, the format transcribe.cpp uses.".into());
    }
    // Make sure it really is a speech model before keeping it.
    transcribe_cpp::Model::load(&src).map_err(|e| format!("This file isn't a speech model Maatalu can run: {e}"))?;
    let dir = state.custom_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::copy(&src, dir.join(&name)).map_err(|e| format!("Couldn't copy the model: {e}"))?;
    Ok(format!("custom:{name}"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CustomModel { id: String, name: String, size_bytes: u64 }

#[tauri::command]
fn custom_models(state: State<AppState>) -> Vec<CustomModel> {
    std::fs::read_dir(state.custom_dir()).map(|rd| rd.filter_map(|e| e.ok()).filter_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        name.ends_with(".gguf").then(|| CustomModel { id: format!("custom:{name}"), size_bytes: e.metadata().map(|m| m.len()).unwrap_or(0), name })
    }).collect()).unwrap_or_default()
}

#[tauri::command]
fn delete_custom_model(state: State<AppState>, id: String) -> Result<(), String> {
    let name = id.strip_prefix("custom:").ok_or("Not an imported model")?;
    if name.contains(['/', '\\']) { return Err("Bad name".into()); }
    state.engine.unload();
    std::fs::remove_file(state.custom_dir().join(name)).map_err(|e| e.to_string())
}

/// Saves an export where you chose in the Save dialog.
#[tauri::command]
fn write_text_file(path: String, text: String) -> Result<(), String> {
    std::fs::write(&path, text).map_err(|e| format!("Couldn't save the file: {e}"))
}

// MARK: meetings

/// Starts recording a meeting. The interface shows the consent note first and only calls this
/// once the person has confirmed everyone knows.
#[tauri::command]
fn start_meeting(app: AppHandle, state: State<AppState>, title: String, consent: bool) -> Result<(), String> {
    if !consent { return Err("Please confirm that everyone knows they're being recorded.".into()); }
    let mut slot = state.meeting.lock().unwrap();
    if slot.is_some() { return Err("A meeting is already being recorded.".into()); }
    let settings = state.settings.lock().unwrap().clone();
    // The meeting model, or the dictation model if that's the only one downloaded.
    let (model, model_id) = match state.model_file(&settings.meeting_model) {
        Ok(p) => (p, settings.meeting_model.clone()),
        Err(e) => match state.model_file(&settings.dictation_model) {
            Ok(p) => (p, settings.dictation_model.clone()),
            Err(_) => return Err(e),
        },
    };
    let m = meeting::start(app, state.engine.clone(), meeting::StartOptions {
        title, settings, model, model_id, speaker_model: state.speaker_model(),
        library_dir: state.library_dir(), recordings_dir: state.recordings_dir(),
    })?;
    *slot = Some(m);
    Ok(())
}

#[tauri::command]
fn pause_meeting(state: State<AppState>, paused: bool) {
    if let Some(m) = state.meeting.lock().unwrap().as_ref() { m.set_paused(paused); }
}

/// Stops recording; the note is saved in the background and a "meeting-state" event says when.
#[tauri::command]
fn stop_meeting(state: State<AppState>) {
    if let Some(m) = state.meeting.lock().unwrap().take() { m.stop(); }
}

#[tauri::command]
fn meeting_levels(state: State<AppState>) -> Option<meeting::Levels> {
    state.meeting.lock().unwrap().as_ref().map(|m| m.levels())
}

#[tauri::command]
fn has_speaker_model(state: State<AppState>) -> bool {
    state.speaker_model().is_some()
}

/// Renames a speaker everywhere in a note, summary included, and hands back the note.
#[tauri::command]
fn library_rename_speaker(state: State<AppState>, id: String, from: String, to: String) -> Result<Note, String> {
    let to: String = to.trim().chars().take(60).collect();
    if to.is_empty() { return Err("Type a name.".into()); }
    let dir = state.library_dir();
    let mut note = library::list(&dir).into_iter().find(|n| n.id == id).ok_or("That note is gone.")?;
    maatalu_core::meeting::rename_speaker(&mut note.segments, &from, &to);
    if let Some(s) = note.summary.as_mut() { s.rename_person(&from, &to); }
    library::save(&dir, &note).map_err(|e| e.to_string())?;
    Ok(note)
}

/// Gives one passage to a different speaker, and hands back the note.
#[tauri::command]
fn library_set_speaker(state: State<AppState>, id: String, index: usize, speaker: String) -> Result<Note, String> {
    let speaker: String = speaker.trim().chars().take(60).collect();
    if speaker.is_empty() { return Err("Type a name.".into()); }
    let dir = state.library_dir();
    let mut note = library::list(&dir).into_iter().find(|n| n.id == id).ok_or("That note is gone.")?;
    maatalu_core::meeting::set_speaker(&mut note.segments, index, &speaker);
    library::save(&dir, &note).map_err(|e| e.to_string())?;
    Ok(note)
}

/// Where a note's kept recording is, for playback.
#[tauri::command]
fn recording_path(state: State<AppState>, file: String) -> Result<String, String> {
    if file.contains(['/', '\\']) || file.is_empty() { return Err("No recording".into()); }
    let p = state.recordings_dir().join(file);
    if p.exists() { Ok(p.to_string_lossy().into_owned()) } else { Err("The recording isn't on this computer any more.".into()) }
}

/// Opens the system's print dialog for the window; "Save as PDF" is in it on Mac and Windows.
#[tauri::command]
fn print_page(window: tauri::WebviewWindow) -> Result<(), String> {
    window.print().map_err(|e| e.to_string())
}

#[tauri::command]
fn speech_model_count(state: State<AppState>) -> usize {
    state.catalog.of_kind(Kind::Speech).count()
}

// MARK: dictation shortcut

/// Registers the dictation shortcut: hold to talk, or tap to start and stop, per Settings.
fn register_shortcut(app: &AppHandle, old: Option<&Shortcut>, new: &Shortcut) -> Result<(), String> {
    let gs = app.global_shortcut();
    if let Some(old) = old { let _ = gs.unregister(old.accelerator().as_str()); }
    let accel = new.accelerator();
    gs.on_shortcut(accel.as_str(), |app, _sc, event| {
        on_shortcut(app, event.state() == ShortcutState::Pressed);
    })
    .map_err(|e| format!("Couldn't use {accel} as the shortcut: {e}. Another app may already use it."))
}

pub fn run() {
    tauri::Builder::default()
        // One Maatalu at a time, even across copies (one in Applications, one still on the disk image):
        // opening it again brings the running one forward instead of starting a second.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        // Open at login starts Maatalu quietly in the menu bar (--hidden), not with its window open.
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let data_dir = app.path().app_data_dir().expect("an app data folder");
            // Earlier versions may not have written settings, so any of Maatalu's files means it has been used before.
            let first_run = std::fs::read_dir(&data_dir).map(|mut d| d.next().is_none()).unwrap_or(true);
            let settings = Settings::load(&data_dir.join("settings.json"));
            if first_run { let _ = settings.save(&data_dir.join("settings.json")); }
            let shortcut = settings.shortcut.clone();
            let days = settings.keep_history_days;
            let engine = Arc::new(speech::Engine::default());
            engine.set_vad_dir(&data_dir.join("detector"));
            app.manage(AppState {
                catalog: Catalog::bundled(), settings: Mutex::new(settings), data_dir: data_dir.clone(),
                mic: recorder::Mic::spawn(), engine,
                recording: Mutex::new(None), busy: Arc::new(AtomicBool::new(false)), meeting: Mutex::new(None),
                first_run,
            });
            let _ = history::prune(&data_dir.join("history.jsonl"), days, now_secs());
            if let Err(e) = build_tray(app) { eprintln!("Couldn't add the menu-bar icon: {e}"); }
            if let Err(e) = build_pill(app.handle()) { eprintln!("Couldn't make the listening pill: {e}"); }
            apply_presence(app.handle());
            if !std::env::args().any(|a| a == "--hidden") { show_main(app.handle()); }
            if let Err(e) = register_shortcut(app.handle(), None, &shortcut) {
                eprintln!("{e}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            system_info, get_settings, save_settings, check_shortcut, display_shortcut, list_models, accuracy_source,
            delete_model, download_model, recent_dictations, clean_text, speech_model_count,
            toggle_dictation, mic_level, preload_model, library_list, library_delete, library_rename,
            import_files, import_model, custom_models, delete_custom_model, write_text_file,
            start_meeting, pause_meeting, stop_meeting, meeting_levels, has_speaker_model, library_set_speaker,
            library_rename_speaker, recording_path, print_page, ai_status, set_api_key, test_ai,
            summarize_note, clear_summary, ask_library, note_set_notes, note_add_files, note_remove_file,
            note_open_file, check_update
        ])
        .build(tauri::generate_context!())
        .expect("Maatalu failed to start")
        .run(|app, event| {
            // Closing the window keeps Maatalu running in the menu bar, so the dictation shortcut still works.
            // Quit from the menu-bar icon or with ⌘Q.
            if let tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::CloseRequested { api, .. }, .. } = &event {
                if label == "main" {
                    api.prevent_close();
                    if let Some(w) = app.get_webview_window("main") { let _ = w.hide(); }
                    update_dock(app);
                }
            }
            // Clicking the Dock icon (or opening Maatalu again) brings the window back.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = &event { show_main(app); }
            if let tauri::RunEvent::Exit = event {
                // Release the speech models before the process ends. On Apple-silicon Macs the
                // models live on the GPU, and the GPU library checks at exit that every buffer
                // was released; one still loaded made every quit end in a crash report.
                let freed = app.try_state::<AppState>().map(|s| s.engine.try_unload()).unwrap_or(true);
                #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
                if !freed {
                    // A transcription or speaker labelling is still running: skip the C++ clean-up rather than wait
                    // for it or crash. Notes and recordings are already written by this point.
                    unsafe { libc::_exit(0) }
                }
                let _ = freed;
            }
        });
}

/// End-to-end checks of the speech engine on real files. They need a model and a recording, so
/// they only run when MAATALU_TEST_MODEL and MAATALU_TEST_AUDIO point at them.
#[cfg(test)]
mod engine_tests {
    use super::*;

    fn inputs() -> Option<(PathBuf, PathBuf)> {
        Some((std::env::var_os("MAATALU_TEST_MODEL")?.into(), std::env::var_os("MAATALU_TEST_AUDIO")?.into()))
    }

    #[test]
    fn transcribes_a_file() {
        let Some((model, audio)) = inputs() else { return };
        let pcm = importer::load_audio(&audio).expect("audio loads");
        assert!(pcm.len() > 16_000, "decoded {} samples", pcm.len());
        let engine = speech::Engine::default();
        engine.preload(&model).unwrap();
        println!("limits: {}", engine.describe());
        let heard = engine.transcribe(&model, &pcm, "auto", &[], false).expect("transcribes");
        println!("heard: {}", heard.text);
        let words = heard.text.to_lowercase();
        assert!(words.contains("test") || words.contains("quick"), "unexpected: {}", heard.text);
        let mut steps = 0;
        let long = engine.transcribe_long(&model, &pcm, &std::env::var("MAATALU_TEST_LANG").unwrap_or("auto".into()), &[], true, |_| steps += 1).expect("long transcribes");
        assert!(steps >= 1 && !long.segments.is_empty());
        println!("segments: {} long: {}", long.segments.len(), long.text.chars().take(160).collect::<String>());
    }

    /// Plays a recording through the meeting pipeline as if it were arriving live: pieces cut
    /// at pauses, transcribed with offsets, then speakers labelled if MAATALU_TEST_SPEAKERS
    /// points at a speaker model.
    #[test]
    fn meeting_pipeline_on_a_file() {
        use maatalu_core::meeting::{self as logic, Chunker};
        let Some((model, audio)) = inputs() else { return };
        let pcm = importer::load_audio(&audio).expect("audio loads");
        let engine = speech::Engine::default();
        let mut chunker = Chunker::default();
        let mut segs = Vec::new();
        let run = |at: usize, piece: Vec<f32>, segs: &mut Vec<Segment>| {
            let off = at as u64 * 1000 / 16_000;
            for mut s in engine.transcribe(&model, &piece, "auto", &[], true).unwrap().segments {
                s.start_ms += off; s.end_ms += off; segs.push(s);
            }
        };
        for block in pcm.chunks(8_000) {
            chunker.push(block);
            if let Some((at, p)) = chunker.take(16_000, 16_000 * 12, 16_000 * 28, 16_000 * 4, false) { run(at, p, &mut segs); }
        }
        while let Some((at, p)) = chunker.take(16_000, 16_000 * 12, 16_000 * 28, 16_000 * 4, true) { run(at, p, &mut segs); }
        assert!(!segs.is_empty());
        if let Some(spk) = std::env::var_os("MAATALU_TEST_SPEAKERS") {
            let turns = engine.speakers(std::path::Path::new(&spk), &pcm).expect("speakers");
            println!("turns: {:?}", turns.iter().map(|t| (t.start_ms, t.end_ms, t.speaker)).collect::<Vec<_>>());
            logic::label_speakers(&mut segs, &turns);
        }
        for s in logic::merge(vec![], segs) {
            println!("[{:>6} → {:>6}] {}: {}", s.start_ms, s.end_ms, s.speaker.unwrap_or_default(), s.text);
        }
    }

    /// Summarises and asks about a made-up meeting with a local model server (Ollama, LM Studio,
    /// llama.cpp) when MAATALU_TEST_LLM_URL and MAATALU_TEST_LLM_MODEL are set. Long notes are split
    /// to exercise merging; MAATALU_TEST_LLM_CHUNK sets the piece size.
    #[test]
    fn summarizes_and_answers_with_a_local_model() {
        let (Ok(url), Ok(model)) = (std::env::var("MAATALU_TEST_LLM_URL"), std::env::var("MAATALU_TEST_LLM_MODEL")) else { return };
        let lines = [
            (0, "Priya", "Thanks everyone. Two things today: the launch date and the beta feedback."),
            (35_000, "Sam", "The beta testers loved import, but three of them said the meeting summary button was hard to find."),
            (80_000, "Priya", "Then let's move Summarize to the top of the note. Sam, can you do that by Wednesday?"),
            (110_000, "Sam", "Yes, I'll have it done by Wednesday."),
            (150_000, "Lee", "On the launch: marketing needs two weeks for the website, so March 3rd is the earliest."),
            (200_000, "Priya", "Agreed. We launch on March 3rd. Lee, please send the press kit to the design team by Friday."),
            (240_000, "Lee", "Will do. I'll also book the photographer for the screenshots."),
        ];
        let note = Note {
            id: "test".into(), title: "Launch sync".into(), source: Source::Meeting, created: 0, duration_ms: 260_000,
            model: String::new(), file_name: String::new(), audio: String::new(), summary: None, my_notes: String::new(), attachments: Vec::new(),
            segments: lines.iter().map(|(t, who, text)| Segment { start_ms: *t, end_ms: t + 20_000, speaker: Some((*who).into()), text: (*text).into() }).collect(),
        };
        let engine = ai::Engine::Local { url: url.trim_end_matches('/').into(), model };
        let steps = std::sync::Mutex::new(Vec::new());
        let s = tauri::async_runtime::block_on(ai::summarize(&engine, &note, |a, b| steps.lock().unwrap().push((a, b)))).expect("summary");
        println!("steps {:?}\n{}", steps.lock().unwrap(), serde_json::to_string_pretty(&s).unwrap());
        assert!(!s.overview.is_empty());
        assert!(s.points.iter().chain(&s.decisions).chain(&s.actions).any(|i| i.text.to_lowercase().contains("march") || i.text.contains("Wednesday")), "missed the key facts");
        let (answer, passages, cited) = tauri::async_runtime::block_on(ai::answer(&engine, std::slice::from_ref(&note), "When are we launching, and why then?", ask::search(std::slice::from_ref(&note), "When are we launching, and why then?", 40))).expect("answer");
        println!("answer: {answer}\ncited {cited:?} of {}", passages.len());
        assert!(answer.contains("March"), "answer missed the date: {answer}");
        // Small local models often leave out the [n] marks; Ask then shows every passage it used.
        let times: Vec<u64> = s.points.iter().chain(&s.decisions).chain(&s.actions).filter_map(|i| i.at_ms).collect();
        assert!(times.iter().all(|t| lines.iter().any(|(start, _, _)| start == t)), "a time matches no line: {times:?}");
    }
}

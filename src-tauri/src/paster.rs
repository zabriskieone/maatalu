//! Putting dictated text into the app you're in, following the per-app plan from
//! `maatalu_core::paste`. Whatever happens, the text is never lost: if pasting or typing fails it
//! stays on the clipboard, and it's always in the Library.

use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use maatalu_core::paste::{Method, Plan};
use std::time::Duration;

/// The app that has focus: a bundle id on a Mac (com.apple.Terminal), the program's file name
/// on Windows (WindowsTerminal.exe), and a display name for people.
#[derive(Debug, Clone, Default)]
pub struct FrontApp {
    pub id: String,
    pub name: String,
}

pub fn front_app() -> FrontApp {
    let Ok(w) = active_win_pos_rs::get_active_window() else { return FrontApp::default() };
    FrontApp { id: app_id(&w.process_path).unwrap_or_else(|| w.app_name.clone()), name: w.app_name }
}

#[cfg(target_os = "macos")]
fn app_id(path: &std::path::Path) -> Option<String> {
    // …/Terminal.app/Contents/MacOS/Terminal → …/Terminal.app/Contents/Info.plist
    let bundle = path.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"))?;
    let info: plist::Dictionary = plist::from_file(bundle.join("Contents/Info.plist")).ok()?;
    info.get("CFBundleIdentifier")?.as_string().map(str::to_string)
}

#[cfg(not(target_os = "macos"))]
fn app_id(path: &std::path::Path) -> Option<String> {
    path.file_name().map(|f| f.to_string_lossy().into_owned())
}

/// True while a password or other secure field has focus. macOS turns on "secure event input"
/// for those; Windows has no equivalent signal, so there we rely on the per-app rules.
#[cfg(target_os = "macos")]
pub fn secure_field() -> bool {
    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        fn IsSecureEventInputEnabled() -> u8;
    }
    unsafe { IsSecureEventInputEnabled() != 0 }
}

#[cfg(not(target_os = "macos"))]
pub fn secure_field() -> bool {
    false
}

/// On a Mac, pasting and typing need Accessibility permission. Returns false (and opens the
/// right System Settings pane) when Maatalu doesn't have it yet.
#[cfg(target_os = "macos")]
pub fn can_send_keys() -> bool {
    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> u8;
    }
    let trusted = unsafe { AXIsProcessTrusted() != 0 };
    if !trusted {
        let _ = std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
            .spawn();
    }
    trusted
}

#[cfg(not(target_os = "macos"))]
pub fn can_send_keys() -> bool {
    true
}

/// What happened, for the pill and the Library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Pasted,
    Typed,
    /// Left on the clipboard on purpose (Copy only, or a secure field).
    Copied,
    /// Pasting or typing failed; the text is on the clipboard instead.
    Failed,
    /// The Mac hasn't given Maatalu Accessibility permission yet; the text is on the clipboard.
    NeedsPermission,
}

fn paste_keys(enigo: &mut Enigo) -> enigo::InputResult<()> {
    let modifier = if cfg!(target_os = "macos") { Key::Meta } else { Key::Control };
    enigo.key(modifier, Direction::Press)?;
    let r = enigo.key(Key::Unicode('v'), Direction::Click);
    enigo.key(modifier, Direction::Release)?;
    r
}

/// Delivers `text` by the plan. Pasting puts the old clipboard back afterwards.
pub fn deliver(text: &str, plan: Plan) -> Outcome {
    let Ok(mut clipboard) = arboard::Clipboard::new() else { return Outcome::Failed };
    let copy = |c: &mut arboard::Clipboard| c.set_text(text.to_string()).is_ok();
    let method = match plan {
        Plan::SecureField => { copy(&mut clipboard); return Outcome::Copied; }
        Plan::Use(m) => m,
    };
    if method == Method::CopyOnly {
        return if copy(&mut clipboard) { Outcome::Copied } else { Outcome::Failed };
    }
    if !can_send_keys() {
        copy(&mut clipboard);
        return Outcome::NeedsPermission;
    }
    let Ok(mut enigo) = Enigo::new(&Settings::default()) else {
        copy(&mut clipboard);
        return Outcome::Failed;
    };
    match method {
        Method::Type => {
            if enigo.text(text).is_ok() { Outcome::Typed } else { copy(&mut clipboard); Outcome::Failed }
        }
        _ => {
            let previous = clipboard.get_text().ok();
            if !copy(&mut clipboard) { return Outcome::Failed; }
            // Give the clipboard a moment to settle before pressing paste.
            std::thread::sleep(Duration::from_millis(40));
            if paste_keys(&mut enigo).is_err() { return Outcome::Failed; }
            // Wait for the app to read the clipboard, then put back what was there.
            std::thread::sleep(Duration::from_millis(250));
            if let Some(prev) = previous { let _ = clipboard.set_text(prev); }
            Outcome::Pasted
        }
    }
}

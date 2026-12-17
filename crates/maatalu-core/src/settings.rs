//! Everything Maatalu remembers about how you like it, saved as JSON in the app's data folder.

use crate::cleanup::CleanupOptions;
use crate::paste::Rules;
use crate::shortcut::{Modifier, Shortcut};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Hold the shortcut while you speak; let go to paste.
    Hold,
    /// Tap to start, tap again to stop.
    Toggle,
}

/// What a meeting recording listens to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MeetingAudio {
    /// Your microphone and the meeting's audio (the other people).
    Both,
    MicOnly,
    SystemOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    Dark,
    Automatic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub shortcut: Shortcut,
    pub mode: Mode,
    pub paste: Rules,
    pub cleanup: CleanupOptions,
    /// "auto" or a language code such as "en", "ta", "te".
    pub language: String,
    pub dictation_model: String,
    pub meeting_model: String,
    /// Who writes summaries and answers questions: "apple-intelligence", "local" (Ollama, LM Studio and
    /// other OpenAI-compatible servers), "anthropic", "openai", "gemini", or "off".
    pub summary_engine: String,
    /// The model to ask, per engine; a missing entry uses that engine's default.
    pub ai_models: BTreeMap<String, String>,
    /// The address of a local model server.
    pub local_url: String,
    pub open_at_login: bool,
    pub show_in_menu_bar: bool,
    /// Keep Maatalu's icon in the Dock. Off, it appears there only while the Maatalu window is open.
    /// (Replaces 0.3's `showInDock`, which never took effect, so nobody had chosen it.)
    pub dock_icon: bool,
    /// The small floating pill that shows Maatalu is listening or writing.
    pub listening_pill: bool,
    pub sounds: bool,
    pub theme: Theme,
    pub keep_history_days: u32,
    pub meeting_audio: MeetingAudio,
    /// Keep a recording of each meeting so it can be played back. Off keeps transcripts only.
    pub keep_meeting_audio: bool,
    /// Tell the other speakers apart with a speaker-labelling model, when one is downloaded.
    pub label_speakers: bool,
    /// Ask GitHub, at most once a day, whether a newer Maatalu is out. Sends nothing about the person or their notes.
    pub check_updates: bool,
    /// In a call, leave out voices on your microphone that are much quieter than yours.
    pub nearby_voices: crate::voice::NearbyVoices,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            shortcut: Shortcut::new(&[Modifier::Option], "Space"),
            mode: Mode::Hold,
            paste: Rules::default(),
            cleanup: CleanupOptions::default(),
            language: "auto".into(),
            dictation_model: "parakeet-tdt-0.6b-v3".into(),
            meeting_model: "whisper-large-v3-turbo".into(),
            summary_engine: if cfg!(target_os = "macos") { "apple-intelligence" } else { "off" }.into(),
            ai_models: BTreeMap::new(),
            local_url: "http://localhost:11434/v1".into(),
            open_at_login: true,
            show_in_menu_bar: true,
            dock_icon: true,
            listening_pill: true,
            sounds: true,
            theme: Theme::Automatic,
            keep_history_days: 90,
            meeting_audio: MeetingAudio::Both,
            keep_meeting_audio: false,
            label_speakers: true,
            check_updates: true,
            nearby_voices: crate::voice::NearbyVoices::Standard,
        }
    }
}

impl Settings {
    /// Reads settings, falling back to the defaults for a missing file or any missing field.
    pub fn load(path: &Path) -> Settings {
        std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() { std::fs::create_dir_all(dir)?; }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).expect("settings serialise"))?;
        std::fs::rename(tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_fills_in_missing_fields() {
        let dir = std::env::temp_dir().join(format!("maatalu-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        let mut s = Settings::default();
        s.mode = Mode::Toggle;
        s.cleanup.custom_words.push("Maatalu".into());
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        std::fs::write(&path, r#"{"mode":"toggle"}"#).unwrap();
        let partial = Settings::load(&path);
        assert_eq!(partial.mode, Mode::Toggle);
        assert_eq!(partial.dictation_model, "parakeet-tdt-0.6b-v3");
        assert_eq!(Settings::load(&dir.join("missing.json")), Settings::default());
        std::fs::remove_dir_all(dir).ok();
    }
}

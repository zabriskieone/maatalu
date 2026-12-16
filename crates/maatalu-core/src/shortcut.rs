//! Dictation shortcuts: reading what the person pressed, checking it works, and showing it the
//! way each system writes keys. Fixes Handy's confusing shortcut setup by explaining every problem.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Modifier {
    Control,
    Option,
    Shift,
    Command,
    Fn,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcut {
    pub modifiers: Vec<Modifier>,
    /// The main key, written as the web's KeyboardEvent.code names it: "Space", "KeyD", "F5"...
    pub key: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Mac,
    Windows,
}

/// What's wrong (or worth knowing) about a shortcut, in plain words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub ok: bool,
    pub problem: Option<String>,
    pub note: Option<String>,
}

impl Shortcut {
    pub fn new(modifiers: &[Modifier], key: &str) -> Shortcut {
        let mut m = modifiers.to_vec();
        m.sort();
        m.dedup();
        Shortcut { modifiers: m, key: key.to_string() }
    }

    /// Reads "Option+Space", "Ctrl+Shift+D", "Alt+Space" or "Cmd+K".
    pub fn parse(s: &str) -> Option<Shortcut> {
        let parts: Vec<&str> = s.split('+').map(str::trim).filter(|p| !p.is_empty()).collect();
        let (last, mods) = parts.split_last()?;
        let mut m = Vec::new();
        for p in mods {
            m.push(match p.to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "⌃" => Modifier::Control,
                "alt" | "option" | "opt" | "⌥" => Modifier::Option,
                "shift" | "⇧" => Modifier::Shift,
                "cmd" | "command" | "meta" | "super" | "win" | "⌘" => Modifier::Command,
                "fn" | "globe" => Modifier::Fn,
                _ => return None,
            });
        }
        let key = match *last {
            k if k.len() == 1 && k.chars().all(|c| c.is_ascii_alphabetic()) => format!("Key{}", k.to_ascii_uppercase()),
            k if k.len() == 1 && k.chars().all(|c| c.is_ascii_digit()) => format!("Digit{k}"),
            k if k.eq_ignore_ascii_case("space") => "Space".into(),
            k => k.to_string(),
        };
        Some(Shortcut::new(&m, &key))
    }

    fn key_label(&self) -> String {
        if let Some(c) = self.key.strip_prefix("Key") { return c.into(); }
        if let Some(d) = self.key.strip_prefix("Digit") { return d.into(); }
        self.key.clone()
    }

    /// "⌥ Space" on a Mac, "Alt+Space" on Windows.
    pub fn display(&self, platform: Platform) -> String {
        let names: Vec<String> = self.modifiers.iter().map(|m| match (platform, m) {
            (Platform::Mac, Modifier::Control) => "⌃".into(),
            (Platform::Mac, Modifier::Option) => "⌥".into(),
            (Platform::Mac, Modifier::Shift) => "⇧".into(),
            (Platform::Mac, Modifier::Command) => "⌘".into(),
            (Platform::Mac, Modifier::Fn) => "fn".into(),
            (Platform::Windows, Modifier::Control) => "Ctrl".into(),
            (Platform::Windows, Modifier::Option) => "Alt".into(),
            (Platform::Windows, Modifier::Shift) => "Shift".into(),
            (Platform::Windows, Modifier::Command) => "Win".into(),
            (Platform::Windows, Modifier::Fn) => "Fn".into(),
        }).collect();
        let sep = if platform == Platform::Mac { " " } else { "+" };
        let mut all = names;
        all.push(self.key_label());
        all.join(sep)
    }

    /// The accelerator string Tauri's global-shortcut plugin takes, e.g. "Alt+Space".
    pub fn accelerator(&self) -> String {
        let mut parts: Vec<String> = self.modifiers.iter().filter(|m| **m != Modifier::Fn).map(|m| match m {
            Modifier::Control => "Control".to_string(),
            Modifier::Option => "Alt".into(),
            Modifier::Shift => "Shift".into(),
            Modifier::Command => "Super".into(),
            Modifier::Fn => unreachable!(),
        }).collect();
        parts.push(self.key.clone());
        parts.join("+")
    }

    /// Checks a shortcut before saving it: it needs a modifier (unless it's a function key),
    /// must not take over a system shortcut, and fn only works on Apple keyboards.
    pub fn check(&self, platform: Platform) -> Check {
        let is_fkey = self.key.len() >= 2 && self.key.starts_with('F') && self.key[1..].chars().all(|c| c.is_ascii_digit());
        let real_mods: Vec<_> = self.modifiers.iter().filter(|m| **m != Modifier::Fn).collect();
        if real_mods.is_empty() && !is_fkey && !self.modifiers.contains(&Modifier::Fn) {
            return Check { ok: false, problem: Some("Add ⌃, ⌥, ⇧ or ⌘, or use a function key, so normal typing doesn't start dictation.".into()), note: None };
        }
        let taken: &[(&[Modifier], &str, &str)] = match platform {
            Platform::Mac => &[
                (&[Modifier::Command], "Space", "Spotlight uses ⌘ Space."),
                (&[Modifier::Control], "Space", "macOS uses ⌃ Space to switch input sources."),
                (&[Modifier::Command], "Tab", "macOS uses ⌘ Tab to switch apps."),
                (&[Modifier::Command], "KeyQ", "⌘ Q quits the app you're in."),
                (&[Modifier::Command], "KeyW", "⌘ W closes windows."),
                (&[Modifier::Command], "KeyV", "⌘ V pastes."),
                (&[Modifier::Command], "KeyC", "⌘ C copies."),
            ],
            Platform::Windows => &[
                (&[Modifier::Option], "Tab", "Windows uses Alt+Tab to switch apps."),
                (&[Modifier::Option], "F4", "Alt+F4 closes the window you're in."),
                (&[Modifier::Command], "KeyL", "Win+L locks the computer."),
                (&[Modifier::Control], "KeyV", "Ctrl+V pastes."),
                (&[Modifier::Control], "KeyC", "Ctrl+C copies."),
            ],
        };
        for (mods, key, why) in taken {
            if self.key == *key && self.modifiers == Shortcut::new(mods, key).modifiers {
                return Check { ok: false, problem: Some(format!("{why} Pick another shortcut.")), note: None };
            }
        }
        let note = if self.modifiers.contains(&Modifier::Fn) {
            Some("fn and Globe only work on Apple keyboards. If you also use another keyboard, pick a shortcut without fn.".into())
        } else {
            None
        };
        Check { ok: true, problem: None, note }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_displays_for_each_system() {
        let s = Shortcut::parse("Alt+Space").unwrap();
        assert_eq!(s.display(Platform::Mac), "⌥ Space");
        assert_eq!(s.display(Platform::Windows), "Alt+Space");
        assert_eq!(s.accelerator(), "Alt+Space");
        let d = Shortcut::parse("ctrl + shift + d").unwrap();
        assert_eq!(d.key, "KeyD");
        assert_eq!(d.display(Platform::Mac), "⌃ ⇧ D");
        assert_eq!(Shortcut::parse("Hyper+Space"), None);
    }

    #[test]
    fn explains_problems_and_notes() {
        assert!(Shortcut::parse("Alt+Space").unwrap().check(Platform::Mac).ok);
        let bare = Shortcut::parse("D").unwrap().check(Platform::Mac);
        assert!(!bare.ok && bare.problem.unwrap().contains("normal typing"));
        assert!(Shortcut::parse("F5").unwrap().check(Platform::Windows).ok);
        let spot = Shortcut::parse("Cmd+Space").unwrap().check(Platform::Mac);
        assert!(!spot.ok && spot.problem.unwrap().contains("Spotlight"));
        assert!(!Shortcut::parse("Alt+Tab").unwrap().check(Platform::Windows).ok);
        let fnkey = Shortcut::parse("Fn+Space").unwrap().check(Platform::Mac);
        assert!(fnkey.ok && fnkey.note.unwrap().contains("Apple keyboards"));
    }
}

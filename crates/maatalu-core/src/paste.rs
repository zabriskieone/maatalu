//! How dictated text reaches the app you're in. Handy's paste was unreliable; Maatalu picks a
//! method per app, learns from failures, never types into password fields, and when a paste
//! fails it says so and leaves the text on the clipboard.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Method {
    /// Put the text on the clipboard, press paste, then put the old clipboard back.
    PasteRestore,
    /// Type the text out key by key, for apps that block paste.
    Type,
    /// Leave the text on the clipboard; the person pastes it.
    CopyOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rules {
    pub default: Method,
    /// Per app, by bundle id on a Mac (com.apple.Terminal) or program name on Windows (WindowsTerminal.exe).
    pub apps: BTreeMap<String, Method>,
}

impl Default for Rules {
    fn default() -> Rules {
        let mut apps = BTreeMap::new();
        for app in ["com.apple.Terminal", "com.googlecode.iterm2", "dev.warp.Warp-Stable", "WindowsTerminal.exe", "cmd.exe", "powershell.exe"] {
            apps.insert(app.to_string(), Method::Type);
        }
        Rules { default: Method::PasteRestore, apps }
    }
}

/// What to do for one dictation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Plan {
    Use(Method),
    /// A password or other secure field has focus: copy only, and say why.
    SecureField,
}

impl Rules {
    pub fn plan(&self, app: &str, secure_field: bool) -> Plan {
        if secure_field {
            return Plan::SecureField;
        }
        Plan::Use(*self.apps.get(app).unwrap_or(&self.default))
    }

    /// After a paste that didn't land, remember to type in that app next time.
    pub fn learn_failure(&mut self, app: &str, failed: Method) {
        if failed == Method::PasteRestore && !app.is_empty() {
            self.apps.insert(app.to_string(), Method::Type);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_per_app_and_guards_passwords() {
        let mut r = Rules::default();
        assert_eq!(r.plan("com.tinyspeck.slackmacgap", false), Plan::Use(Method::PasteRestore));
        assert_eq!(r.plan("com.apple.Terminal", false), Plan::Use(Method::Type));
        assert_eq!(r.plan("com.apple.Safari", true), Plan::SecureField);
        r.learn_failure("com.example.Locked", Method::PasteRestore);
        assert_eq!(r.plan("com.example.Locked", false), Plan::Use(Method::Type));
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(serde_json::from_str::<Rules>(&json).unwrap(), r);
    }
}

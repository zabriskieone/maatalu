//! Recent dictations, kept on this computer as one JSON line each so a crash never loses more
//! than the line being written.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dictation {
    pub id: String,
    pub text: String,
    /// The app it went into, by bundle id or program name.
    pub app: String,
    /// Seconds since 1970.
    pub at: u64,
    pub model: String,
    pub duration_ms: u64,
}

pub fn append(path: &Path, d: &Dictation) -> std::io::Result<()> {
    if let Some(dir) = path.parent() { std::fs::create_dir_all(dir)?; }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(f, "{}", serde_json::to_string(d).expect("dictation serialises"))
}

/// Newest first, skipping any line that can't be read.
pub fn recent(path: &Path, limit: usize) -> Vec<Dictation> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut all: Vec<Dictation> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    all.reverse();
    all.truncate(limit);
    all
}

/// Drops dictations older than `days` (0 keeps everything). Returns how many were removed.
pub fn prune(path: &Path, days: u32, now: u64) -> std::io::Result<usize> {
    if days == 0 { return Ok(0); }
    let cutoff = now.saturating_sub(u64::from(days) * 86_400);
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let keep: Vec<&str> = text.lines().filter(|l| serde_json::from_str::<Dictation>(l).map(|d| d.at >= cutoff).unwrap_or(false)).collect();
    let removed = text.lines().count() - keep.len();
    if removed > 0 {
        std::fs::write(path, keep.iter().map(|l| format!("{l}\n")).collect::<String>())?;
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(id: &str, at: u64) -> Dictation {
        Dictation { id: id.into(), text: format!("text {id}"), app: "com.apple.Notes".into(), at, model: "parakeet-tdt-0.6b-v3".into(), duration_ms: 1200 }
    }

    #[test]
    fn appends_lists_newest_first_and_prunes() {
        let dir = std::env::temp_dir().join(format!("maatalu-history-{}", std::process::id()));
        let path = dir.join("history.jsonl");
        std::fs::remove_dir_all(&dir).ok();
        for (i, at) in [(1, 100), (2, 200), (3, 1_000_000)] { append(&path, &d(&i.to_string(), at)).unwrap(); }
        std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"not json\n").unwrap();
        let r = recent(&path, 2);
        assert_eq!(r.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["3", "2"]);
        assert_eq!(prune(&path, 1, 1_000_000).unwrap(), 3);
        assert_eq!(recent(&path, 10).len(), 1);
        std::fs::remove_dir_all(dir).ok();
    }
}

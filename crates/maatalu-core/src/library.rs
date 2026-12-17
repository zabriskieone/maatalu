//! The Library: every dictation, imported recording and imported transcript, kept as one JSON
//! file per note on this computer. Also reads the transcript formats people bring in (plain
//! text, SRT and WebVTT subtitles, Markdown).

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Dictation,
    /// An audio or video file Maatalu transcribed.
    ImportedAudio,
    /// A transcript or notes file brought in as text.
    ImportedText,
    Meeting,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub start_ms: u64,
    pub end_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
    pub text: String,
}

/// A file added to a note: slides, an agenda, notes from someone else. Kept in the note's own folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    /// The stored copy's name inside the note's attachments folder.
    pub file: String,
    /// The name it had when it was added.
    pub name: String,
    /// Seconds since 1970.
    pub added: u64,
    pub bytes: u64,
    /// Text read from it (plain text, Markdown, subtitles, CSV), used by summaries and Ask; empty when
    /// Maatalu can't read the file's text.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub title: String,
    pub source: Source,
    /// Seconds since 1970.
    pub created: u64,
    pub duration_ms: u64,
    /// The model that transcribed it, or empty for imported text.
    pub model: String,
    /// The file it came from, by name only.
    #[serde(default)]
    pub file_name: String,
    /// A kept recording of a meeting, by file name in the recordings folder; empty if none.
    #[serde(default)]
    pub audio: String,
    /// An AI summary, once one has been made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<crate::assist::Summary>,
    /// The person's own notes on it, typed in Maatalu.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub my_notes: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
    pub segments: Vec<Segment>,
}

impl Note {
    /// The whole note as plain text, one segment per paragraph.
    pub fn text(&self) -> String {
        self.segments.iter().map(|s| s.text.trim()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n")
    }

    /// A title from the first few words, for notes that came without one.
    pub fn title_from(text: &str) -> String {
        let words: Vec<&str> = text.split_whitespace().take(8).collect();
        if words.is_empty() { return "Untitled note".into(); }
        let mut t = words.join(" ");
        if text.split_whitespace().count() > 8 { t.push('…'); }
        t
    }
}

fn note_path(dir: &Path, id: &str) -> std::path::PathBuf {
    dir.join(format!("{id}.json"))
}

/// Saves a note, writing to a temporary file first so a crash never leaves half a note.
pub fn save(dir: &Path, note: &Note) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{}.tmp", note.id));
    std::fs::write(&tmp, serde_json::to_vec_pretty(note).expect("note serialises"))?;
    std::fs::rename(tmp, note_path(dir, &note.id))
}

/// Every note, newest first. Files that can't be read are skipped.
pub fn list(dir: &Path) -> Vec<Note> {
    let mut notes: Vec<Note> = std::fs::read_dir(dir)
        .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .filter_map(|p| std::fs::read(p).ok())
            .filter_map(|b| serde_json::from_slice(&b).ok())
            .collect())
        .unwrap_or_default();
    notes.sort_by(|a: &Note, b: &Note| b.created.cmp(&a.created).then(b.id.cmp(&a.id)));
    notes
}

pub fn delete(dir: &Path, id: &str) -> std::io::Result<()> {
    if id.contains(['/', '\\', '.']) { return Err(std::io::Error::other("bad note id")); }
    std::fs::remove_file(note_path(dir, id))
}

// MARK: reading transcripts

/// "00:01:02,500" or "01:02.500" or "1:02:03.4" → milliseconds.
fn parse_time(s: &str) -> Option<u64> {
    let s = s.trim().replace(',', ".");
    let (hms, frac) = s.split_once('.').unwrap_or((&s, "0"));
    let parts: Vec<u64> = hms.split(':').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    let secs = match parts.as_slice() {
        [h, m, s] => h * 3600 + m * 60 + s,
        [m, s] => m * 60 + s,
        _ => return None,
    };
    let frac: String = frac.chars().take(3).collect();
    let ms = format!("{frac:0<3}").parse::<u64>().ok()?;
    Some(secs * 1000 + ms)
}

/// Splits "Speaker: text" or WebVTT "<v Speaker>text" into speaker and text.
fn split_speaker(line: &str) -> (Option<String>, String) {
    if let Some((name, text)) = line.strip_prefix("<v ").and_then(|rest| rest.split_once('>')) {
        return (Some(name.trim().to_string()), text.replace("</v>", "").trim().to_string());
    }
    if let Some((name, text)) = line.split_once(": ") {
        let n = name.trim();
        if !n.is_empty() && n.len() <= 32 && n.split_whitespace().count() <= 3 && !n.contains(['.', '?', '!']) {
            return (Some(n.to_string()), text.trim().to_string());
        }
    }
    (None, line.trim().to_string())
}

/// Reads SRT or WebVTT cues.
pub fn parse_subtitles(text: &str) -> Vec<Segment> {
    let text = text.replace("\r\n", "\n");
    let mut out = Vec::new();
    for block in text.split("\n\n") {
        let lines: Vec<&str> = block.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let Some(i) = lines.iter().position(|l| l.contains("-->")) else { continue };
        let (a, b) = lines[i].split_once("-->").unwrap();
        let b = b.split_whitespace().next().unwrap_or("");
        let (Some(start_ms), Some(end_ms)) = (parse_time(a), parse_time(b)) else { continue };
        let body = lines[i + 1..].join(" ");
        if body.is_empty() { continue; }
        let (speaker, text) = split_speaker(&body);
        out.push(Segment { start_ms, end_ms, speaker, text });
    }
    out
}

/// Reads plain text or Markdown notes: one segment per paragraph, keeping "Name: …" speakers.
pub fn parse_plain(text: &str) -> Vec<Segment> {
    text.replace("\r\n", "\n").split("\n\n")
        .map(|p| p.lines().map(str::trim).collect::<Vec<_>>().join(" "))
        .filter(|p| !p.trim().is_empty())
        .map(|p| { let (speaker, text) = split_speaker(&p); Segment { start_ms: 0, end_ms: 0, speaker, text } })
        .collect()
}

/// Picks a reader by file extension.
pub fn parse_transcript(file_name: &str, text: &str) -> Vec<Segment> {
    let lower = file_name.to_ascii_lowercase();
    if lower.ends_with(".srt") || lower.ends_with(".vtt") { parse_subtitles(text) } else { parse_plain(text) }
}

/// The most text kept from one added file.
pub const MAX_ATTACHMENT_TEXT: usize = 200_000;

/// The readable text of an added file, by its name: plain text, Markdown and CSV as they are, subtitles
/// without their numbers and times. Empty for anything else (PDFs, slides, images), which are kept but not read.
pub fn attachment_text(file_name: &str, bytes: &[u8]) -> String {
    let ext = file_name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    let raw = String::from_utf8_lossy(bytes);
    let text = match ext.as_str() {
        "srt" | "vtt" => parse_subtitles(&raw).into_iter().map(|s| s.text).collect::<Vec<_>>().join("\n"),
        "txt" | "md" | "markdown" | "csv" | "tsv" => raw.replace("\r\n", "\n"),
        _ => return String::new(),
    };
    let text = text.trim();
    match text.char_indices().nth(MAX_ATTACHMENT_TEXT) {
        Some((cut, _)) => text[..cut].to_string(),
        None => text.to_string(),
    }
}

/// A safe file name for a stored copy: no folders or odd characters, and not one already `taken`.
pub fn stored_name(name: &str, taken: &[String]) -> String {
    let base: String = name.rsplit(['/', '\\']).next().unwrap_or_default().chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ' | '(' | ')') { c } else { '_' })
        .collect();
    let base = base.trim().trim_start_matches('.').to_string();
    let base = if base.is_empty() { "file".to_string() } else { base };
    let (stem, ext) = match base.rfind('.') {
        Some(i) if i > 0 => (base[..i].to_string(), base[i..].to_string()),
        _ => (base.clone(), String::new()),
    };
    let mut candidate = base.clone();
    let mut n = 2;
    while taken.iter().any(|t| t.eq_ignore_ascii_case(&candidate)) {
        candidate = format!("{stem} ({n}){ext}");
        n += 1;
    }
    candidate
}

/// What kind of file an import is, by extension.
pub fn import_kind(file_name: &str) -> Option<Source> {
    let ext = file_name.rsplit('.').next()?.to_ascii_lowercase();
    match ext.as_str() {
        "mp3" | "m4a" | "wav" | "aac" | "flac" | "ogg" | "aiff" | "aif" | "mp4" | "mov" | "caf" => Some(Source::ImportedAudio),
        "txt" | "md" | "srt" | "vtt" => Some(Source::ImportedText),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_srt_with_speakers() {
        let srt = "1\n00:00:01,000 --> 00:00:03,500\nPriya: Let's start with the budget.\n\n2\n00:00:04,000 --> 00:00:06,000\nSounds good.\n";
        let s = parse_subtitles(srt);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].start_ms, 1000);
        assert_eq!(s[0].end_ms, 3500);
        assert_eq!(s[0].speaker.as_deref(), Some("Priya"));
        assert_eq!(s[0].text, "Let's start with the budget.");
        assert_eq!(s[1].speaker, None);
    }

    #[test]
    fn reads_vtt_voice_tags_and_short_times() {
        let vtt = "WEBVTT\n\n00:05.250 --> 00:07.000 align:start\n<v Sam>Hello there</v>\n";
        let s = parse_subtitles(vtt);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].start_ms, 5250);
        assert_eq!(s[0].speaker.as_deref(), Some("Sam"));
        assert_eq!(s[0].text, "Hello there");
    }

    #[test]
    fn plain_text_keeps_paragraphs_and_ignores_sentences_with_colons() {
        let s = parse_plain("Alex: First point.\nStill first.\n\nThe plan is simple: ship it.");
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].speaker.as_deref(), Some("Alex"));
        assert_eq!(s[0].text, "First point. Still first.");
        assert_eq!(s[1].speaker, None);
    }

    #[test]
    fn notes_round_trip_newest_first() {
        let dir = std::env::temp_dir().join(format!("maatalu-lib-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mk = |id: &str, created| Note { id: id.into(), title: "t".into(), source: Source::Dictation, created, duration_ms: 0, model: String::new(), file_name: String::new(), audio: String::new(), summary: None, my_notes: String::new(), attachments: Vec::new(), segments: vec![Segment { start_ms: 0, end_ms: 0, speaker: None, text: id.into() }] };
        save(&dir, &mk("a", 1)).unwrap();
        save(&dir, &mk("b", 2)).unwrap();
        let all = list(&dir);
        assert_eq!(all.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        delete(&dir, "a").unwrap();
        assert!(delete(&dir, "../x").is_err());
        assert_eq!(list(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn titles_and_kinds() {
        assert_eq!(Note::title_from("one two three"), "one two three");
        assert!(Note::title_from("a b c d e f g h i j").ends_with('…'));
        assert_eq!(import_kind("call.M4A"), Some(Source::ImportedAudio));
        assert_eq!(import_kind("notes.vtt"), Some(Source::ImportedText));
        assert_eq!(import_kind("photo.png"), None);
    }

    #[test]
    fn attachment_text_by_kind() {
        assert_eq!(attachment_text("agenda.md", b"# Agenda\r\n- Budget\r\n"), "# Agenda\n- Budget");
        assert_eq!(attachment_text("call.srt", b"1\n00:00:01,000 --> 00:00:02,000\nHello there\n\n"), "Hello there");
        assert_eq!(attachment_text("slides.pdf", b"%PDF-1.7"), "");
        let long = "a".repeat(MAX_ATTACHMENT_TEXT + 10);
        assert_eq!(attachment_text("x.txt", long.as_bytes()).len(), MAX_ATTACHMENT_TEXT);
    }

    #[test]
    fn stored_names_are_safe_and_unique() {
        assert_eq!(stored_name("../../etc/passwd", &[]), "passwd");
        assert_eq!(stored_name("C:\\Users\\me\\Q3 plan.pdf", &[]), "Q3 plan.pdf");
        assert_eq!(stored_name(".hidden", &[]), "hidden");
        assert_eq!(stored_name("a:b?.txt", &[]), "a_b_.txt");
        assert_eq!(stored_name("plan.pdf", &["plan.pdf".into(), "plan (2).pdf".into()]), "plan (3).pdf");
        assert_eq!(stored_name("", &[]), "file");
    }
}

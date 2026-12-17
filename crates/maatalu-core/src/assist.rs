//! Summaries and answers: the prompts Maatalu sends to an AI engine and how it reads the replies.
//!
//! The engine itself (Apple Intelligence, a local model server or a cloud provider) lives in the app;
//! everything here is plain text in, plain data out, so it can be tested without one.

use crate::ask::Passage;
use crate::library::Note;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// One line of a summary, tied to the moment it came from when the engine said so.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_ms: Option<u64>,
    /// Who it's for, for action items.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Summary {
    pub overview: String,
    pub points: Vec<Item>,
    pub decisions: Vec<Item>,
    pub actions: Vec<Item>,
    /// The engine and model that wrote it, e.g. "Apple Intelligence" or "Claude (claude-opus-5-5)".
    pub engine: String,
    /// Seconds since 1970.
    pub created: u64,
}

impl Summary {
    /// Follows a speaker's new name: action owners always, and the summary's words too when the old
    /// name was a generic label like "Speaker 2" (a name like "You" is left alone in the prose).
    pub fn rename_person(&mut self, from: &str, to: &str) {
        let generic = from.starts_with("Speaker ");
        let swap = |t: &mut String| {
            if generic && t.contains(from) { *t = replace_whole(t, from, to); }
        };
        swap(&mut self.overview);
        for i in self.points.iter_mut().chain(self.decisions.iter_mut()).chain(self.actions.iter_mut()) {
            swap(&mut i.text);
            if i.owner.as_deref() == Some(from) { i.owner = Some(to.to_string()); }
        }
    }
}

/// Replaces `from` where it isn't part of a longer word or number ("Speaker 1" but not "Speaker 12").
fn replace_whole(text: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(from) {
        let before = rest[..i].chars().last();
        let after = rest[i + from.len()..].chars().next();
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        out.push_str(&rest[..i]);
        out.push_str(if edge(before) && edge(after) { to } else { from });
        rest = &rest[i + from.len()..];
    }
    out.push_str(rest);
    out
}

/// "4:05" or "1:02:03".
pub fn fmt_ts(ms: u64) -> String {
    let s = ms / 1000;
    let (h, m, r) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{r:02}") } else { format!("{m}:{r:02}") }
}

/// Reads "4:05", "04:05", "1:02:03" or "[4:05]" back into milliseconds.
pub fn parse_ts(s: &str) -> Option<u64> {
    let t = s.trim().trim_start_matches('[').trim_end_matches(']').trim();
    let parts: Vec<&str> = t.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 { return None; }
    let mut total = 0u64;
    for (i, p) in parts.iter().enumerate() {
        let n: u64 = p.trim().parse().ok()?;
        if i > 0 && n >= 60 { return None; }
        total = total * 60 + n;
    }
    Some(total * 1000)
}

/// The note as "[4:05] Speaker: words" lines. Notes without times (imported text) get no stamp.
pub fn transcript_lines(note: &Note) -> Vec<String> {
    let timed = note.segments.iter().any(|s| s.end_ms > 0);
    let mut lines: Vec<String> = note.segments.iter().filter(|s| !s.text.trim().is_empty()).map(|s| {
        let who = s.speaker.as_deref().map(|w| format!("{w}: ")).unwrap_or_default();
        if timed { format!("[{}] {who}{}", fmt_ts(s.start_ms), s.text.trim()) } else { format!("{who}{}", s.text.trim()) }
    }).collect();
    // The person's own notes and the text of added files follow the transcript, labelled, so summaries use them.
    let extra = |label: &str, text: &str, cap: usize, lines: &mut Vec<String>| {
        let mut used = 0;
        for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if used + l.len() > cap { break; }
            used += l.len();
            lines.push(format!("({label}) {l}"));
        }
    };
    extra("my note", &note.my_notes, 20_000, &mut lines);
    for a in &note.attachments { extra(&format!("from {}", a.name), &a.text, 20_000, &mut lines); }
    lines
}

/// Groups lines into pieces of at most `max_chars` (a single longer line becomes its own piece).
pub fn chunk_lines(lines: &[String], max_chars: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for l in lines {
        if !cur.is_empty() && cur.len() + l.len() + 1 > max_chars {
            out.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() { cur.push('\n'); }
        cur.push_str(l);
    }
    if !cur.is_empty() { out.push(cur); }
    out
}

/// A prompt for an engine: instructions, the request, and the JSON shape wanted (if any).
#[derive(Debug, Clone)]
pub struct Prompt {
    pub system: String,
    pub user: String,
    pub schema: Option<Value>,
    pub max_tokens: u32,
}

const SUMMARY_RULES: &str = "You summarise meeting transcripts and notes for the person who recorded them. \
Use only what the transcript says; never invent names, numbers, dates or decisions. \
Write in the transcript's language, in plain, short sentences. \
Lines start with a time stamp in square brackets; for each item, copy into \"at\" the stamp of the line it comes from, \
exactly as written in that line, or leave it empty if the transcript has no stamps. \
If there are no decisions or action items, return empty lists. Reply with JSON only.";

/// The JSON shape a summary comes back in. Apple Intelligence uses it for guided generation.
pub fn summary_schema() -> Value {
    let item = json!({"type": "object", "properties": {"text": {"type": "string"}, "at": {"type": "string"}}, "required": ["text", "at"]});
    let action = json!({"type": "object", "properties": {"text": {"type": "string"}, "owner": {"type": "string"}, "at": {"type": "string"}}, "required": ["text", "owner", "at"]});
    json!({
        "type": "object",
        "properties": {
            "overview": {"type": "string"},
            "points": {"type": "array", "items": item},
            "decisions": {"type": "array", "items": item},
            "actions": {"type": "array", "items": action}
        },
        "required": ["overview", "points", "decisions", "actions"]
    })
}

const SHAPE: &str = "{\"overview\": \"2-4 sentences\", \"points\": [{\"text\": \"...\", \"at\": \"m:ss\"}], \
\"decisions\": [{\"text\": \"...\", \"at\": \"...\"}], \"actions\": [{\"text\": \"...\", \"owner\": \"who, or empty\", \"at\": \"...\"}]}";

/// A prompt to summarise one piece of a note. `part` is (this piece, how many) for long notes.
pub fn summary_prompt(title: &str, text: &str, part: Option<(usize, usize)>, max_tokens: u32) -> Prompt {
    let which = match part {
        Some((i, n)) if n > 1 => format!(" This is part {} of {} of the transcript; summarise just this part.", i + 1, n),
        _ => String::new(),
    };
    Prompt {
        system: SUMMARY_RULES.into(),
        user: format!("Title: {title}.{which}\nReturn JSON shaped like {SHAPE}, with at most 8 points.\n\nTranscript:\n{text}"),
        schema: Some(summary_schema()),
        max_tokens,
    }
}

/// A prompt that merges the summaries of a long note's pieces into one.
pub fn combine_prompt(title: &str, parts: &[Summary], max_tokens: u32) -> Prompt {
    let body: Vec<Value> = parts.iter().map(|s| json!({
        "overview": s.overview,
        "points": s.points.iter().map(item_json).collect::<Vec<_>>(),
        "decisions": s.decisions.iter().map(item_json).collect::<Vec<_>>(),
        "actions": s.actions.iter().map(item_json).collect::<Vec<_>>(),
    })).collect();
    Prompt {
        system: SUMMARY_RULES.into(),
        user: format!("Title: {title}. These are summaries of consecutive parts of one transcript. \
Merge them into one summary of the whole: a single overview, at most 10 points, and every distinct decision and action item \
(drop duplicates; keep each item's \"at\").\nReturn JSON shaped like {SHAPE}.\n\nParts:\n{}", Value::Array(body)),
        schema: Some(summary_schema()),
        max_tokens,
    }
}

fn item_json(i: &Item) -> Value {
    json!({"text": i.text, "owner": i.owner.clone().unwrap_or_default(), "at": i.at_ms.map(fmt_ts).unwrap_or_default()})
}

/// The first complete JSON object in a reply, ignoring code fences and chatter around it.
fn json_object(text: &str) -> Option<Value> {
    if let Ok(v) = serde_json::from_str::<Value>(text.trim()) { if v.is_object() { return Some(v); } }
    let bytes = text.as_bytes();
    let start = text.find('{')?;
    let (mut depth, mut in_str, mut esc) = (0i32, false, false);
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        if in_str {
            if esc { esc = false } else if b == b'\\' { esc = true } else if b == b'"' { in_str = false }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => { depth -= 1; if depth == 0 { return serde_json::from_str(&text[start..=i]).ok(); } }
            _ => {}
        }
    }
    None
}

fn items(v: Option<&Value>) -> Vec<Item> {
    let Some(Value::Array(list)) = v else { return Vec::new() };
    list.iter().filter_map(|x| {
        let (text, at, owner) = match x {
            Value::String(s) => (s.clone(), None, None),
            Value::Object(o) => (
                o.get("text").and_then(Value::as_str).unwrap_or_default().to_string(),
                o.get("at").and_then(Value::as_str).and_then(parse_ts),
                o.get("owner").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(String::from),
            ),
            _ => return None,
        };
        let text = text.trim().to_string();
        (!text.is_empty()).then_some(Item { text, at_ms: at, owner })
    }).collect()
}

/// Reads an engine's reply into a summary. Accepts plain lists of strings as well as the full shape.
pub fn parse_summary(reply: &str) -> Result<Summary, String> {
    let v = json_object(reply).ok_or("The AI's reply wasn't a summary Maatalu could read. Try again, or pick another engine.")?;
    let s = Summary {
        overview: v.get("overview").and_then(Value::as_str).unwrap_or_default().trim().to_string(),
        points: items(v.get("points")),
        decisions: items(v.get("decisions")),
        actions: items(v.get("actions")),
        ..Default::default()
    };
    if s.overview.is_empty() && s.points.is_empty() {
        return Err("The AI returned an empty summary. Try again, or pick another engine.".into());
    }
    Ok(s)
}

const ASK_RULES: &str = "You answer questions about the user's own meeting transcripts, dictations and notes. \
Use only the numbered passages you are given. Answer in full sentences first; after each sentence, put the numbers of the \
passages that support it in square brackets, like \"We launch on Friday [2].\" Never reply with only numbers. \
If the passages don't contain the answer, say so plainly in one sentence. \
Answer in the question's language, briefly: a few sentences or a short list.";

/// Keeps each item's time only if it falls on a line of the note, and moves it to that line's start;
/// a time that matches no line (a model guessing or copying an example) is dropped.
pub fn anchor_times(summary: &mut Summary, note: &Note) {
    let fix = |at: Option<u64>| at.and_then(|ms| {
        note.segments.iter().filter(|s| s.end_ms > 0)
            .find(|s| ms + 1_000 >= s.start_ms && ms <= s.end_ms + 1_000)
            .map(|s| s.start_ms)
    });
    for i in summary.points.iter_mut().chain(summary.decisions.iter_mut()).chain(summary.actions.iter_mut()) {
        i.at_ms = fix(i.at_ms);
    }
}

/// A prompt to answer a question from numbered passages (numbered from 1, in the order given).
pub fn ask_prompt(question: &str, passages: &[Passage], max_tokens: u32) -> Prompt {
    let body: Vec<String> = passages.iter().enumerate().map(|(i, p)| {
        let when = match (&p.label, p.timed) {
            (Some(l), _) => format!(" ({l})"),
            (None, true) => format!(" at {}", fmt_ts(p.start_ms)),
            (None, false) => String::new(),
        };
        format!("[{}] From \"{}\"{when}:\n{}", i + 1, p.note_title, p.text)
    }).collect();
    Prompt {
        system: ASK_RULES.into(),
        user: format!("Passages:\n\n{}\n\nQuestion: {question}", body.join("\n\n")),
        schema: None,
        max_tokens,
    }
}

/// The passage numbers an answer cites, in order of first mention, without repeats (1-based, as written).
pub fn citations(answer: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let b = answer.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'[' {
            let mut j = i + 1;
            // "[1]", "[1, 3]" and "[1,3]"
            let mut nums = Vec::new();
            let mut cur = String::new();
            while j < b.len() && (b[j].is_ascii_digit() || b[j] == b',' || b[j] == b' ') {
                if b[j].is_ascii_digit() { cur.push(b[j] as char) } else if !cur.is_empty() { nums.push(std::mem::take(&mut cur)) }
                j += 1;
            }
            if j < b.len() && b[j] == b']' {
                if !cur.is_empty() { nums.push(cur) }
                for n in nums { if let Ok(n) = n.parse::<usize>() { if n > 0 && !out.contains(&n) { out.push(n) } } }
                i = j;
            }
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn summary_follows_a_renamed_speaker() {
        let item = |t: &str, o: Option<&str>| Item { text: t.into(), at_ms: None, owner: o.map(Into::into) };
        let mut s = Summary {
            overview: "Speaker 1 and Speaker 12 agreed; You took notes.".into(),
            points: vec![item("Speaker 1 raised the budget.", None)],
            decisions: vec![],
            actions: vec![item("Send the deck", Some("Speaker 1")), item("Book the room", Some("You"))],
            engine: "test".into(), created: 0,
        };
        s.rename_person("Speaker 1", "Priya");
        assert_eq!(s.overview, "Priya and Speaker 12 agreed; You took notes.");
        assert_eq!(s.points[0].text, "Priya raised the budget.");
        assert_eq!(s.actions[0].owner.as_deref(), Some("Priya"));
        s.rename_person("You", "Ganesh");
        // "You" stays in the prose, but the action owner follows
        assert_eq!(s.overview, "Priya and Speaker 12 agreed; You took notes.");
        assert_eq!(s.actions[1].owner.as_deref(), Some("Ganesh"));
    }

    use super::*;
    use crate::library::{Segment, Source};

    fn note() -> Note {
        let seg = |s: u64, who: &str, t: &str| Segment { start_ms: s, end_ms: s + 4000, speaker: Some(who.into()), text: t.into() };
        Note {
            id: "n1".into(), title: "Launch sync".into(), source: Source::Meeting, created: 0, duration_ms: 400_000,
            model: "m".into(), file_name: String::new(), audio: String::new(), summary: None, my_notes: String::new(), attachments: Vec::new(),
            segments: vec![seg(0, "You", "Let's ship on Friday."), seg(245_000, "Speaker 1", "I'll write the notes."), seg(3_725_000, "You", "Agreed.")],
        }
    }

    #[test]
    fn time_stamps_round_trip() {
        assert_eq!(fmt_ts(245_000), "4:05");
        assert_eq!(fmt_ts(3_723_000), "1:02:03");
        assert_eq!(parse_ts("4:05"), Some(245_000));
        assert_eq!(parse_ts("[1:02:03]"), Some(3_723_000));
        assert_eq!(parse_ts("04:05"), Some(245_000));
        assert_eq!(parse_ts("4:65"), None);
        assert_eq!(parse_ts(""), None);
        assert_eq!(parse_ts("soon"), None);
    }

    #[test]
    fn transcript_lines_and_chunks() {
        let lines = transcript_lines(&note());
        assert_eq!(lines[1], "[4:05] Speaker 1: I'll write the notes.");
        let chunks = chunk_lines(&lines, 70);
        assert_eq!(chunks.len(), 2);
        assert!(chunks.iter().all(|c| c.len() <= 70));
        assert_eq!(chunk_lines(&lines, 10_000).len(), 1);
        let mut text_note = note();
        for s in &mut text_note.segments { s.end_ms = 0; s.speaker = None; }
        assert_eq!(transcript_lines(&text_note)[0], "Let's ship on Friday.");
    }

    #[test]
    fn reads_summaries_in_many_shapes() {
        let reply = "Sure! Here it is:\n```json\n{\"overview\": \"They agreed to ship.\", \"points\": [{\"text\": \"Ship Friday\", \"at\": \"0:00\"}], \
\"decisions\": [{\"text\": \"Ship on Friday {final}\", \"at\": \"\"}], \"actions\": [{\"text\": \"Write notes\", \"owner\": \"Speaker 1\", \"at\": \"4:05\"}]}\n```";
        let s = parse_summary(reply).unwrap();
        assert_eq!(s.overview, "They agreed to ship.");
        assert_eq!(s.points[0].at_ms, Some(0));
        assert_eq!(s.decisions[0].text, "Ship on Friday {final}");
        assert_eq!(s.decisions[0].at_ms, None);
        assert_eq!(s.actions[0].owner.as_deref(), Some("Speaker 1"));
        assert_eq!(s.actions[0].at_ms, Some(245_000));
        let plain = parse_summary("{\"overview\": \"Short.\", \"points\": [\"one\", \"\"], \"actions\": []}").unwrap();
        assert_eq!(plain.points.len(), 1);
        assert!(plain.decisions.is_empty());
        assert!(parse_summary("I can't help with that.").is_err());
        assert!(parse_summary("{\"overview\": \"\", \"points\": []}").is_err());
    }

    #[test]
    fn prompts_carry_the_transcript_and_shape() {
        let p = summary_prompt("Launch sync", "[0:00] You: hi", Some((1, 3)), 900);
        assert!(p.user.contains("part 2 of 3") && p.user.contains("[0:00] You: hi"));
        assert!(p.schema.is_some());
        let parts = vec![parse_summary("{\"overview\": \"A\", \"actions\": [{\"text\": \"x\", \"at\": \"4:05\"}]}").unwrap()];
        let c = combine_prompt("Launch sync", &parts, 900);
        assert!(c.user.contains("\"4:05\""));
    }

    #[test]
    fn keeps_only_times_that_match_a_line() {
        let mut s = parse_summary("{\"overview\": \"x\", \"points\": [{\"text\": \"a\", \"at\": \"4:06\"}, {\"text\": \"b\", \"at\": \"9:00\"}, {\"text\": \"c\", \"at\": \"1:02:06\"}]}").unwrap();
        anchor_times(&mut s, &note());
        assert_eq!(s.points.iter().map(|i| i.at_ms).collect::<Vec<_>>(), vec![Some(245_000), None, Some(3_725_000)]);
    }

    #[test]
    fn finds_citations() {
        assert_eq!(citations("Friday [2]. Notes by Sam [1][2], and [3, 4]. Not [a] or [] or [0]."), vec![2, 1, 3, 4]);
        assert!(citations("No sources.").is_empty());
    }

    #[test]
    fn own_notes_and_files_follow_the_transcript() {
        let mut n = note();
        n.my_notes = "Check the launch checklist.".into();
        n.attachments.push(crate::library::Attachment { file: "a.md".into(), name: "a.md".into(), added: 0, bytes: 1, text: "Owner: Sam".into() });
        let lines = transcript_lines(&n);
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[3], "(my note) Check the launch checklist.");
        assert_eq!(lines[4], "(from a.md) Owner: Sam");
    }
}

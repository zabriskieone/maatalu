//! Finding the moments in the Library that answer a question.
//!
//! Each note is cut into passages of a few consecutive lines (about a minute of a meeting), and passages are
//! ranked with BM25, the standard keyword-ranking formula, so it works offline and with any language that
//! separates words with spaces. The best passages are what an AI engine answers from, and what Ask shows
//! when no engine is set up.

use crate::library::Note;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Passage {
    pub note_id: String,
    pub note_title: String,
    /// The note's date, seconds since 1970.
    pub created: u64,
    pub start_ms: u64,
    pub end_ms: u64,
    /// False for imported text, which has no times.
    pub timed: bool,
    /// Lines joined as "Speaker: words".
    pub text: String,
    pub score: f32,
}

/// How long a passage may get before a new one starts.
const MAX_MS: u64 = 60_000;
const MAX_CHARS: usize = 900;

/// Cuts a note into passages of consecutive lines.
pub fn passages(note: &Note) -> Vec<Passage> {
    let timed = note.segments.iter().any(|s| s.end_ms > 0);
    let mut out: Vec<Passage> = Vec::new();
    for s in note.segments.iter().filter(|s| !s.text.trim().is_empty()) {
        let line = match &s.speaker { Some(w) => format!("{w}: {}", s.text.trim()), None => s.text.trim().to_string() };
        let fits = out.last().is_some_and(|p| {
            p.text.len() + line.len() < MAX_CHARS && (!timed || s.start_ms.saturating_sub(p.start_ms) < MAX_MS)
        });
        if fits {
            let p = out.last_mut().unwrap();
            p.text.push('\n');
            p.text.push_str(&line);
            p.end_ms = p.end_ms.max(s.end_ms);
        } else {
            out.push(Passage {
                note_id: note.id.clone(), note_title: note.title.clone(), created: note.created,
                start_ms: s.start_ms, end_ms: s.end_ms, timed, text: line, score: 0.0,
            });
        }
    }
    out
}

const STOP: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "but", "by", "did", "do", "does", "for", "from", "had", "has", "have",
    "how", "i", "in", "is", "it", "its", "me", "my", "of", "on", "or", "our", "so", "that", "the", "their", "them",
    "there", "they", "this", "to", "was", "we", "were", "what", "when", "where", "which", "who", "why", "will", "with",
    "you", "your", "about", "said", "say", "says", "tell", "anyone", "anything", "any", "can", "could", "would", "should",
];

/// Lower-cased words without punctuation or common filler words, with a light plural/tense trim.
pub fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|w| w.trim_matches('\'').to_lowercase())
        .filter(|w| !w.is_empty() && !STOP.contains(&w.as_str()))
        .map(|w| stem(&w))
        .collect()
}

fn stem(w: &str) -> String {
    let n = w.chars().count();
    for (end, min) in [("ing", 6), ("ed", 5), ("es", 5), ("s", 4)] {
        if n >= min && w.ends_with(end) && !w.ends_with("ss") {
            return w[..w.len() - end.len()].to_string();
        }
    }
    w.to_string()
}

/// The `limit` passages across `notes` that best match `query`, best first. Nothing matches an empty query.
pub fn search(notes: &[Note], query: &str, limit: usize) -> Vec<Passage> {
    let q: HashSet<String> = words(query).into_iter().collect();
    if q.is_empty() { return Vec::new(); }
    let all: Vec<(Passage, Vec<String>)> = notes.iter().flat_map(|n| {
        let title = words(&n.title);
        passages(n).into_iter().map(move |p| {
            let mut w = words(&p.text);
            w.extend(title.iter().cloned());
            (p, w)
        }).collect::<Vec<_>>()
    }).collect();
    if all.is_empty() { return Vec::new(); }
    let n = all.len() as f32;
    let avg = all.iter().map(|(_, w)| w.len()).sum::<usize>() as f32 / n;
    let mut df: HashMap<String, f32> = HashMap::new();
    for (_, w) in &all {
        let seen: HashSet<&str> = w.iter().map(String::as_str).collect();
        for t in seen { if q.contains(t) { *df.entry(t.to_string()).or_default() += 1.0; } }
    }
    let (k1, b) = (1.2f32, 0.75f32);
    let mut scored: Vec<(Passage, f32)> = Vec::new();
    for (p, w) in all {
        let len = w.len() as f32;
        let mut tf: HashMap<&str, f32> = HashMap::new();
        for t in &w { if q.contains(t) { *tf.entry(t.as_str()).or_default() += 1.0; } }
        let score: f32 = tf.iter().map(|(t, f)| {
            let d = df[*t];
            let idf = ((n - d + 0.5) / (d + 0.5) + 1.0).ln();
            idf * f * (k1 + 1.0) / (f + k1 * (1.0 - b + b * len / avg.max(1.0)))
        }).sum();
        // Passages that contain more of the question's distinct words rank higher.
        let coverage = tf.len() as f32 / q.len() as f32;
        if score > 0.0 { scored.push((p, score * (0.5 + coverage))); }
    }
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().take(limit).map(|(mut p, s)| { p.score = s; p }).collect()
}

/// Passages for a question, filling a text budget: best matches first, then (for one note) its opening,
/// so a vague question about a single meeting still has something to go on.
pub fn context(notes: &[Note], query: &str, budget_chars: usize) -> Vec<Passage> {
    let mut picked: Vec<Passage> = Vec::new();
    let mut used = 0;
    let mut take = |p: Passage, picked: &mut Vec<Passage>| {
        if used + p.text.len() > budget_chars || picked.iter().any(|x| x.note_id == p.note_id && x.start_ms == p.start_ms) { return; }
        used += p.text.len();
        picked.push(p);
    };
    for p in search(notes, query, 40) { take(p, &mut picked); }
    if notes.len() == 1 {
        for p in passages(&notes[0]) { take(p, &mut picked); }
        // In the order they were said, for one note.
        picked.sort_by_key(|p| p.start_ms);
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{Segment, Source};

    fn note(id: &str, title: &str, lines: &[(u64, &str)]) -> Note {
        Note {
            id: id.into(), title: title.into(), source: Source::Meeting, created: 1, duration_ms: 0, model: String::new(),
            file_name: String::new(), audio: String::new(), summary: None,
            segments: lines.iter().map(|(t, s)| Segment { start_ms: *t, end_ms: t + 5000, speaker: Some("You".into()), text: (*s).into() }).collect(),
        }
    }

    #[test]
    fn words_drop_filler_and_trim_endings() {
        assert_eq!(words("What did we decide about the budgets?"), vec!["decide", "budget"]);
        assert_eq!(words("Launching, launched"), vec!["launch", "launch"]);
        assert_eq!(words("class"), vec!["class"]);
    }

    #[test]
    fn passages_group_about_a_minute() {
        let n = note("a", "Standup", &[(0, "one"), (20_000, "two"), (70_000, "three")]);
        let p = passages(&n);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].text, "You: one\nYou: two");
        assert_eq!((p[0].start_ms, p[0].end_ms), (0, 25_000));
        assert_eq!(p[1].start_ms, 70_000);
    }

    #[test]
    fn ranks_the_right_moment_first() {
        let notes = vec![
            note("a", "Budget review", &[(0, "We went over hiring plans."), (120_000, "The budget for Q3 is approved at forty thousand.")]),
            note("b", "Design crit", &[(0, "The new icons look great."), (90_000, "Colours need more contrast.")]),
        ];
        let hits = search(&notes, "What budget was approved?", 5);
        assert_eq!(hits[0].note_id, "a");
        assert_eq!(hits[0].start_ms, 120_000);
        assert!(search(&notes, "the of and", 5).is_empty());
        assert!(search(&notes, "", 5).is_empty());
        assert_eq!(search(&notes, "icons", 5)[0].note_id, "b");
    }

    #[test]
    fn context_fills_a_budget_and_keeps_one_note_in_order() {
        let n = note("a", "Sync", &[(0, "Start of the meeting."), (100_000, "We picked Friday for the launch."), (200_000, "Wrap up.")]);
        let c = context(std::slice::from_ref(&n), "launch", 10_000);
        assert_eq!(c.iter().map(|p| p.start_ms).collect::<Vec<_>>(), vec![0, 100_000, 200_000]);
        let small = context(std::slice::from_ref(&n), "launch", 40);
        assert_eq!(small.len(), 1);
        assert_eq!(small[0].start_ms, 100_000);
    }
}

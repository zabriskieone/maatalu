//! Finding the moments in the Library that answer a question.
//!
//! Each note is cut into passages of a few consecutive lines (about a minute of a meeting), and passages are
//! ranked with BM25, the standard keyword-ranking formula, so it works offline and with any language that
//! separates words with spaces. The best passages are what an AI engine answers from, and what Ask shows
//! when no engine is set up.
//!
//! On a Mac, passages are also compared by meaning: Apple's on-device sentence embeddings turn each passage
//! into a vector, so "how much money is left" can find "the budget is down to 40k" with no shared words.
//! The two rankings are blended; keyword matches always count, and a passage found only by meaning has to
//! stand clearly above the rest of the Library to be shown.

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
    /// Where the words came from when it isn't the transcript: "Your notes" or an added file's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// The label on passages from the person's own notes.
pub const MY_NOTES: &str = "Your notes";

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
                start_ms: s.start_ms, end_ms: s.end_ms, timed, text: line, score: 0.0, label: None,
            });
        }
    }
    text_passages(note, MY_NOTES, &note.my_notes, &mut out);
    for a in &note.attachments { text_passages(note, &a.name, &a.text, &mut out); }
    out
}

/// Passages from untimed text (the person's notes, an added file), a few lines at a time.
fn text_passages(note: &Note, label: &str, text: &str, out: &mut Vec<Passage>) {
    let mut cur = String::new();
    let push = |cur: &mut String, out: &mut Vec<Passage>| {
        if cur.trim().is_empty() { cur.clear(); return; }
        out.push(Passage {
            note_id: note.id.clone(), note_title: note.title.clone(), created: note.created,
            start_ms: 0, end_ms: 0, timed: false, text: std::mem::take(cur), score: 0.0, label: Some(label.to_string()),
        });
    };
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if !cur.is_empty() && cur.len() + line.len() >= MAX_CHARS { push(&mut cur, out); }
        if !cur.is_empty() { cur.push('\n'); }
        // A single very long line (a pasted paragraph) is cut at a word boundary.
        let mut rest = line;
        while rest.len() > MAX_CHARS {
            let cut = rest[..MAX_CHARS].rfind(' ').filter(|&i| i > 0).unwrap_or_else(|| {
                (0..=MAX_CHARS).rev().find(|&i| rest.is_char_boundary(i)).unwrap_or(0)
            });
            cur.push_str(&rest[..cut]);
            push(&mut cur, out);
            rest = rest[cut..].trim_start();
        }
        cur.push_str(rest);
    }
    push(&mut cur, out);
}

/// A stable 64-bit fingerprint of a passage's text (FNV-1a), for caching its vector between runs.
pub fn text_key(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// What a passage is compared by when ranking by meaning: its note's title and its words.
pub fn meaning_text(p: &Passage) -> String {
    format!("{}\n{}", p.note_title, p.text)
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
    let mut scored: Vec<(Passage, f32)> = keyword_scores(notes, query).into_iter().filter(|(_, s)| *s > 0.0).collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().take(limit).map(|(mut p, s)| { p.score = s; p }).collect()
}

/// Sentence vectors for a question and for each passage's [`meaning_text`], in order; None when there is no
/// way to make them here (not a Mac, an unsupported language). A passage with no vector gets an empty one.
pub type Embed<'a> = dyn FnMut(&str, &[String]) -> Option<(Vec<f32>, Vec<Vec<f32>>)> + 'a;

/// Like [`search`], but also by meaning when `embed` can make vectors. Returns the passages and whether
/// meaning was used.
pub fn search_hybrid(notes: &[Note], query: &str, limit: usize, embed: &mut Embed) -> (Vec<Passage>, bool) {
    let scored = keyword_scores(notes, query);
    if scored.is_empty() || query.trim().is_empty() { return (Vec::new(), false); }
    let texts: Vec<String> = scored.iter().map(|(p, _)| meaning_text(p)).collect();
    let Some((qv, vecs)) = embed(query.trim(), &texts) else { return (search(notes, query, limit), false) };
    if qv.is_empty() || vecs.len() != scored.len() { return (search(notes, query, limit), false); }
    let cos: Vec<Option<f32>> = vecs.iter().map(|v| cosine(&qv, v)).collect();
    let known: Vec<f32> = cos.iter().flatten().copied().collect();
    if known.len() < 8 { return (search(notes, query, limit), false); }
    // How far each passage stands above the Library as a whole, in standard deviations. This needs no
    // knowledge of how a particular embedding scales its similarities.
    let mean = known.iter().sum::<f32>() / known.len() as f32;
    let sd = (known.iter().map(|c| (c - mean).powi(2)).sum::<f32>() / known.len() as f32).sqrt().max(1e-6);
    let top_kw = scored.iter().map(|(_, s)| *s).fold(0.0f32, f32::max);
    let mut out: Vec<(Passage, f32)> = scored.into_iter().zip(cos).filter_map(|((p, kw), c)| {
        let z = c.map(|c| (c - mean) / sd).unwrap_or(f32::MIN);
        let meaning = ((z - 0.5) / 2.5).clamp(0.0, 1.0);
        let keyword = if top_kw > 0.0 { kw / top_kw } else { 0.0 };
        // Keyword matches always count; a meaning-only match must be a clear outlier.
        let keep = kw > 0.0 || z >= MEANING_ONLY_Z;
        keep.then_some((p, 0.55 * keyword + 0.45 * meaning))
    }).collect();
    out.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    (out.into_iter().take(limit).map(|(mut p, s)| { p.score = s; p }).collect(), true)
}

/// How many standard deviations above the Library's average a passage must be to be shown on meaning alone.
const MEANING_ONLY_Z: f32 = 2.0;

fn cosine(a: &[f32], b: &[f32]) -> Option<f32> {
    if a.is_empty() || a.len() != b.len() { return None; }
    let (mut dot, mut na, mut nb) = (0.0f32, 0.0f32, 0.0f32);
    for (x, y) in a.iter().zip(b) { dot += x * y; na += x * x; nb += y * y; }
    (na > 0.0 && nb > 0.0).then(|| dot / (na.sqrt() * nb.sqrt()))
}

/// Every passage with its keyword score (0 for no match), in Library order.
fn keyword_scores(notes: &[Note], query: &str) -> Vec<(Passage, f32)> {
    let q: HashSet<String> = words(query).into_iter().collect();
    let all: Vec<(Passage, Vec<String>)> = notes.iter().flat_map(|n| {
        let title = words(&n.title);
        passages(n).into_iter().map(move |p| {
            let mut w = words(&p.text);
            w.extend(title.iter().cloned());
            (p, w)
        }).collect::<Vec<_>>()
    }).collect();
    if all.is_empty() { return Vec::new(); }
    if q.is_empty() { return all.into_iter().map(|(p, _)| (p, 0.0)).collect(); }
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
        scored.push((p, if score > 0.0 { score * (0.5 + coverage) } else { 0.0 }));
    }
    scored
}

/// Passages for a question, filling a text budget: best matches first, then (for one note) its opening,
/// so a vague question about a single meeting still has something to go on.
pub fn context(notes: &[Note], query: &str, budget_chars: usize) -> Vec<Passage> {
    context_from(notes, search(notes, query, 40), budget_chars)
}

/// [`context`] from passages already ranked (by [`search`] or [`search_hybrid`]).
pub fn context_from(notes: &[Note], ranked: Vec<Passage>, budget_chars: usize) -> Vec<Passage> {
    let mut picked: Vec<Passage> = Vec::new();
    let mut used = 0;
    let mut take = |p: Passage, picked: &mut Vec<Passage>| {
        let same = |x: &Passage| x.note_id == p.note_id && x.start_ms == p.start_ms && x.label == p.label && x.text == p.text;
        if used + p.text.len() > budget_chars || picked.iter().any(same) { return; }
        used += p.text.len();
        picked.push(p);
    };
    for p in ranked { take(p, &mut picked); }
    if notes.len() == 1 {
        for p in passages(&notes[0]) { take(p, &mut picked); }
        // In the order they were said for one note, with the person's notes and files after the transcript.
        picked.sort_by_key(|p| (p.label.is_some(), p.start_ms));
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
            file_name: String::new(), audio: String::new(), summary: None, my_notes: String::new(), attachments: Vec::new(),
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

    #[test]
    fn own_notes_and_files_become_labelled_passages() {
        let mut n = note("a", "Vendor call", &[(0, "Hello everyone.")]);
        n.my_notes = "Follow up with Priya on the contract.\n\nAsk about the renewal discount.".into();
        n.attachments.push(crate::library::Attachment {
            file: "agenda.md".into(), name: "agenda.md".into(), added: 1, bytes: 10, text: "Item one: pricing tiers".into(),
        });
        n.attachments.push(crate::library::Attachment {
            file: "slides.pdf".into(), name: "slides.pdf".into(), added: 1, bytes: 10, text: String::new(),
        });
        let p = passages(&n);
        assert_eq!(p.len(), 3);
        assert_eq!(p[1].label.as_deref(), Some(MY_NOTES));
        assert_eq!(p[1].text, "Follow up with Priya on the contract.\nAsk about the renewal discount.");
        assert_eq!(p[2].label.as_deref(), Some("agenda.md"));
        let hits = search(&[n.clone()], "pricing tiers", 3);
        assert_eq!(hits[0].label.as_deref(), Some("agenda.md"));
        // One note: transcript first, then the person's notes and files.
        let ctx = context(&[n], "renewal", 10_000);
        assert!(ctx[0].label.is_none());
        assert_eq!(ctx.len(), 3);
    }

    #[test]
    fn long_pasted_lines_are_split() {
        let mut n = note("a", "t", &[]);
        n.my_notes = "word ".repeat(500);
        let p = passages(&n);
        assert!(p.len() >= 3);
        assert!(p.iter().all(|x| x.text.len() <= MAX_CHARS));
    }

    #[test]
    fn text_key_is_stable() {
        assert_eq!(text_key(""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(text_key("a"), 0xaf63_dc4c_8601_ec8c);
        assert_ne!(text_key("budget"), text_key("Budget"));
    }

    /// A toy embedding: one dimension per topic, so "money" and "budget" point the same way.
    fn toy(text: &str) -> Vec<f32> {
        let t = text.to_lowercase();
        let topics: [&[&str]; 4] = [&["budget", "money", "spend", "cost"], &["icon", "colour", "design"], &["hire", "hiring", "recruit"], &["weather", "rain"]];
        let mut v: Vec<f32> = topics.iter().map(|ws| ws.iter().filter(|w| t.contains(*w)).count() as f32).collect();
        v.push(0.3);
        v
    }

    fn library() -> Vec<Note> {
        let lines: Vec<(u64, &str)> = vec![
            (0, "We reviewed the icon set."), (70_000, "Colour contrast needs work."), (140_000, "Hiring two engineers."),
            (210_000, "Recruit a designer later."), (280_000, "It might rain on Friday."), (350_000, "Weather looks fine after."),
            (420_000, "The new icon is approved."), (490_000, "Design review next week."), (560_000, "Hiring freeze lifted."),
            (630_000, "The budget is down to forty thousand."),
        ];
        vec![note("a", "Weekly", &lines)]
    }

    #[test]
    fn meaning_finds_passages_without_shared_words() {
        let notes = library();
        assert!(search(&notes, "how much money is left", 5).is_empty());
        let mut embed = |q: &str, texts: &[String]| Some((toy(q), texts.iter().map(|t| toy(t)).collect()));
        let (hits, used) = search_hybrid(&notes, "how much money is left", 5, &mut embed);
        assert!(used);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].text.contains("forty thousand"));
    }

    #[test]
    fn meaning_keeps_keyword_matches_and_falls_back() {
        let notes = library();
        let mut embed = |q: &str, texts: &[String]| Some((toy(q), texts.iter().map(|t| toy(t)).collect()));
        let (hits, _) = search_hybrid(&notes, "icon", 5, &mut embed);
        assert!(hits.iter().any(|h| h.text.contains("icon set")));
        let mut none = |_: &str, _: &[String]| None;
        let (hits, used) = search_hybrid(&notes, "icon", 5, &mut none);
        assert!(!used);
        assert_eq!(hits, search(&notes, "icon", 5));
        assert!(search_hybrid(&notes, "  ", 5, &mut embed).0.is_empty());
    }
}

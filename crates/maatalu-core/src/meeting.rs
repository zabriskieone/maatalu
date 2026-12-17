//! Meeting logic that doesn't need a microphone: cutting live audio into pieces as it arrives,
//! removing the echo of other people's voices that a laptop microphone picks up, labelling
//! speakers, and putting both sides of the conversation in time order.

use crate::library::Segment;
use serde::{Deserialize, Serialize};

/// Which side of the meeting a piece of audio came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Track {
    /// Your microphone.
    Mic,
    /// The meeting's audio: everyone else, as your computer plays it.
    System,
}

/// The name used for your own voice.
pub const YOU: &str = "You";
/// The name used for the other side when speakers can't be told apart.
pub const OTHERS: &str = "Others";
/// The name for a stretch the speaker-labelling model couldn't place.
pub const UNSURE: &str = "Speaker ?";

/// Collects live audio and hands it out in pieces that end at a quiet moment, so the speech
/// model never sees half a word. Sample positions are counted from the start of the meeting.
#[derive(Debug, Default)]
pub struct Chunker {
    buf: Vec<f32>,
    /// Where `buf` starts, in samples from the start of the meeting.
    start: usize,
}

impl Chunker {
    pub fn push(&mut self, samples: &[f32]) {
        self.buf.extend_from_slice(samples);
    }

    /// Samples waiting to be transcribed.
    pub fn pending(&self) -> usize {
        self.buf.len()
    }

    /// Returns the next piece once at least `min` samples are waiting, cut at the quietest
    /// moment in the last `search` samples (never longer than `max`). With `force`, returns
    /// whatever is left. The piece comes with its start position.
    pub fn take(&mut self, rate: usize, min: usize, max: usize, search: usize, force: bool) -> Option<(usize, Vec<f32>)> {
        if self.buf.is_empty() || (!force && self.buf.len() < min) {
            return None;
        }
        let cut = if force && self.buf.len() <= max {
            self.buf.len()
        } else {
            let limit = self.buf.len().min(max);
            let parts = crate::audio::split_at_quiet(&self.buf[..limit], rate, limit.saturating_sub(1).max(1), search);
            if limit < self.buf.len() || parts.len() > 1 { parts[0].1 } else { limit }
        };
        let piece: Vec<f32> = self.buf.drain(..cut).collect();
        let at = self.start;
        self.start += cut;
        Some((at, piece))
    }
}

fn words(s: &str) -> Vec<String> {
    s.split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
        .filter(|w| !w.is_empty())
        .collect()
}

/// How much of `a`'s words also appear in `b`, from 0 to 1.
fn overlap(a: &str, b: &str) -> f32 {
    let a = words(a);
    if a.is_empty() { return 0.0; }
    let b = words(b);
    let hits = a.iter().filter(|w| b.contains(w)).count();
    hits as f32 / a.len() as f32
}

/// Without headphones, the microphone also hears the other people through the speakers, so
/// their words would appear twice. Drops microphone segments that mostly repeat what the
/// meeting audio said at about the same time.
pub fn remove_echo(mic: Vec<Segment>, system: &[Segment]) -> Vec<Segment> {
    const NEAR_MS: u64 = 4_000;
    mic.into_iter()
        .filter(|m| {
            let nearby: String = system.iter()
                .filter(|s| s.start_ms <= m.end_ms + NEAR_MS && m.start_ms <= s.end_ms + NEAR_MS)
                .map(|s| s.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            nearby.is_empty() || overlap(&m.text, &nearby) < 0.6
        })
        .collect()
}

/// A stretch of time when one speaker was talking, from a speaker-labelling model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    pub start_ms: u64,
    pub end_ms: u64,
    pub speaker: u32,
}

/// Names each meeting-audio segment after the speaker who talked most during it ("Speaker 1",
/// "Speaker 2", numbered in the order they first spoke). Segments the model didn't place are
/// labelled "Speaker ?", so they're easy to spot and rename.
pub fn label_speakers(segments: &mut [Segment], turns: &[Turn]) {
    let mut order: Vec<u32> = Vec::new();
    for t in turns {
        if !order.contains(&t.speaker) { order.push(t.speaker); }
    }
    for s in segments.iter_mut() {
        let mut best: Option<(u32, u64)> = None;
        for t in turns {
            let a = s.start_ms.max(t.start_ms);
            let b = s.end_ms.min(t.end_ms);
            if b > a {
                let d = b - a;
                // Add up time per speaker, as one speaker can have several turns in a segment.
                let total: u64 = turns.iter().filter(|u| u.speaker == t.speaker)
                    .map(|u| s.end_ms.min(u.end_ms).saturating_sub(s.start_ms.max(u.start_ms))).sum();
                if best.is_none_or(|(_, bd)| total > bd) { best = Some((t.speaker, total.max(d))); }
            }
        }
        s.speaker = Some(match best {
            Some((spk, _)) => {
                let n = order.iter().position(|x| *x == spk).unwrap_or(0) + 1;
                format!("Speaker {n}")
            }
            None => UNSURE.to_string(),
        });
    }
}

/// Both sides of the meeting in time order.
pub fn merge(mut mic: Vec<Segment>, mut system: Vec<Segment>) -> Vec<Segment> {
    for s in &mut mic { s.speaker.get_or_insert_with(|| YOU.to_string()); }
    for s in &mut system { s.speaker.get_or_insert_with(|| OTHERS.to_string()); }
    mic.append(&mut system);
    mic.sort_by(|a, b| a.start_ms.cmp(&b.start_ms).then(a.end_ms.cmp(&b.end_ms)));
    mic
}

/// Renames one speaker everywhere in a note, e.g. "Speaker 1" → "Priya".
pub fn rename_speaker(segments: &mut [Segment], from: &str, to: &str) -> usize {
    let mut n = 0;
    for s in segments.iter_mut() {
        if s.speaker.as_deref() == Some(from) { s.speaker = Some(to.to_string()); n += 1; }
    }
    n
}

/// Gives one passage to a different speaker: for the odd line the speaker model got wrong.
pub fn set_speaker(segments: &mut [Segment], index: usize, to: &str) -> bool {
    match segments.get_mut(index) {
        Some(s) if s.speaker.as_deref() != Some(to) => { s.speaker = Some(to.to_string()); true }
        _ => false,
    }
}

/// Mixes the two sides into one track for saving, keeping them in step from the start.
pub fn mix(a: &[f32], b: &[f32]) -> Vec<f32> {
    let n = a.len().max(b.len());
    (0..n).map(|i| {
        let x = a.get(i).copied().unwrap_or(0.0) + b.get(i).copied().unwrap_or(0.0);
        x.clamp(-1.0, 1.0)
    }).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn one_passage_can_change_speaker() {
        let mut segs = vec![
            Segment { start_ms: 0, end_ms: 1, speaker: Some("Speaker 1".into()), text: "a".into() },
            Segment { start_ms: 1, end_ms: 2, speaker: Some("Speaker 2".into()), text: "b".into() },
        ];
        assert!(set_speaker(&mut segs, 1, "Speaker 1"));
        assert_eq!(segs[1].speaker.as_deref(), Some("Speaker 1"));
        assert!(!set_speaker(&mut segs, 1, "Speaker 1"));
        assert!(!set_speaker(&mut segs, 9, "Priya"));
        // renaming to a name already in use merges the two
        assert_eq!(rename_speaker(&mut segs, "Speaker 1", "Priya"), 2);
        assert!(segs.iter().all(|s| s.speaker.as_deref() == Some("Priya")));
    }

    use super::*;

    fn seg(a: u64, b: u64, text: &str) -> Segment {
        Segment { start_ms: a, end_ms: b, speaker: None, text: text.into() }
    }

    #[test]
    fn chunker_waits_then_cuts_at_quiet() {
        let mut c = Chunker::default();
        // rate 100: 8 s loud, 0.5 s silent, 4 s loud
        c.push(&[0.5; 800]);
        assert!(c.take(100, 1000, 2000, 400, false).is_none(), "not enough yet");
        c.push(&[0.0; 50]);
        c.push(&[0.5; 400]);
        let (at, piece) = c.take(100, 1000, 2000, 600, false).unwrap();
        assert_eq!(at, 0);
        assert!((800..=850).contains(&piece.len()), "cut at {}", piece.len());
        let (at2, rest) = c.take(100, 1000, 2000, 600, true).unwrap();
        assert_eq!(at2, piece.len());
        assert_eq!(piece.len() + rest.len(), 1250);
        assert!(c.take(100, 1000, 2000, 600, true).is_none());
    }

    #[test]
    fn chunker_never_exceeds_max() {
        let mut c = Chunker::default();
        c.push(&vec![0.3; 5000]);
        let (_, p) = c.take(100, 1000, 2000, 300, false).unwrap();
        assert!(p.len() <= 2000);
        assert_eq!(c.pending(), 5000 - p.len());
    }

    #[test]
    fn echo_is_removed_but_your_own_words_stay() {
        let system = vec![seg(1000, 4000, "Let's ship on the fourteenth, everyone agree?")];
        let mic = vec![
            seg(1200, 4100, "let's ship on the fourteenth everyone agree"),
            seg(5000, 6000, "Yes, I agree, and I'll send the notes."),
            seg(30_000, 31_000, "ship it"),
        ];
        let kept = remove_echo(mic, &system);
        assert_eq!(kept.len(), 2);
        assert!(kept[0].text.starts_with("Yes"));
    }

    #[test]
    fn speakers_are_numbered_in_order_of_first_turn() {
        let turns = [
            Turn { start_ms: 0, end_ms: 5000, speaker: 3 },
            Turn { start_ms: 5000, end_ms: 9000, speaker: 1 },
        ];
        let mut s = vec![seg(500, 4500, "a"), seg(5500, 8800, "b"), seg(4000, 9000, "c"), seg(20_000, 21_000, "d")];
        label_speakers(&mut s, &turns);
        assert_eq!(s[0].speaker.as_deref(), Some("Speaker 1"));
        assert_eq!(s[1].speaker.as_deref(), Some("Speaker 2"));
        assert_eq!(s[2].speaker.as_deref(), Some("Speaker 2"), "mostly the second speaker");
        assert_eq!(s[3].speaker.as_deref(), Some(UNSURE));
    }

    #[test]
    fn merge_orders_both_sides_and_names_them() {
        let m = merge(vec![seg(3000, 4000, "mine")], vec![seg(1000, 2000, "theirs")]);
        assert_eq!(m[0].speaker.as_deref(), Some(OTHERS));
        assert_eq!(m[1].speaker.as_deref(), Some(YOU));
    }

    #[test]
    fn renaming_and_mixing() {
        let mut s = vec![seg(0, 1, "a"), seg(1, 2, "b")];
        s[0].speaker = Some("Speaker 1".into());
        assert_eq!(rename_speaker(&mut s, "Speaker 1", "Priya"), 1);
        assert_eq!(s[0].speaker.as_deref(), Some("Priya"));
        assert_eq!(mix(&[0.5, 0.9], &[0.25]), vec![0.75, 0.9]);
        assert_eq!(mix(&[0.8], &[0.8]), vec![1.0]);
    }
}

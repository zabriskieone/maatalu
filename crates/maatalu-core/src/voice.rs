//! Telling speech from everything else on the microphone. A small speech detector marks where
//! someone is talking; only those stretches go to the speech model, so silence and room noise
//! never become made-up words. In a call, voices much quieter than your own (people near you,
//! not on the call) can be left out too: the people on the call come in on the meeting's audio,
//! so nothing of theirs is lost.

use serde::{Deserialize, Serialize};

/// How strictly to leave out other voices that the microphone picks up in a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NearbyVoices {
    /// Keep every voice the microphone hears.
    Keep,
    /// Leave out only voices far quieter than yours.
    Gentle,
    Standard,
    /// Leave out anything noticeably quieter than you.
    Strict,
}

impl NearbyVoices {
    /// How many decibels quieter than your voice a stretch must be to be left out. Loudness
    /// falls about 6 dB each time the distance to the microphone doubles, so 10 dB is roughly
    /// someone three times further away than you.
    pub fn margin_db(self) -> Option<f32> {
        match self {
            NearbyVoices::Keep => None,
            NearbyVoices::Gentle => Some(16.0),
            NearbyVoices::Standard => Some(10.0),
            NearbyVoices::Strict => Some(6.0),
        }
    }
}

/// Joins speech stretches (in samples) that are closer than `gap` samples, pads each side by
/// `pad`, and clamps to `len`. Stretches come back in order and never overlap.
pub fn merge_spans(spans: &[(usize, usize)], gap: usize, pad: usize, len: usize) -> Vec<(usize, usize)> {
    let mut sorted: Vec<(usize, usize)> = spans.iter().copied().filter(|(a, b)| b > a && *a < len).collect();
    sorted.sort();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (a, b) in sorted {
        let (a, b) = (a.saturating_sub(pad), (b + pad).min(len));
        match out.last_mut() {
            Some(last) if a <= last.1 + gap => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// Loudness in decibels relative to full scale (0 dB is the loudest possible; speech close to a
/// laptop microphone is usually around −30 to −20 dB). Silence reads −100.
pub fn loudness_db(pcm: &[f32]) -> f32 {
    if pcm.is_empty() { return -100.0; }
    let ms = pcm.iter().map(|x| x * x).sum::<f32>() / pcm.len() as f32;
    if ms <= 1e-10 { -100.0 } else { (10.0 * ms.log10()).max(-100.0) }
}

/// A copy of `pcm` with everything outside `spans` silenced, so the speech model sees only
/// speech while times within the piece stay as they were.
pub fn keep_only(pcm: &[f32], spans: &[(usize, usize)]) -> Vec<f32> {
    let mut out = vec![0.0; pcm.len()];
    for &(a, b) in spans {
        let b = b.min(pcm.len());
        if a < b { out[a..b].copy_from_slice(&pcm[a..b]); }
    }
    out
}

/// The parts of `a..b` that fall inside `spans`.
pub fn within(spans: &[(usize, usize)], a: usize, b: usize) -> Vec<(usize, usize)> {
    spans.iter().map(|&(x, y)| (x.max(a), y.min(b))).filter(|(x, y)| y > x).collect()
}

/// How loud the speech in `ranges` is, in dB: the average of its louder half, in 30 ms frames,
/// so pauses between words don't pull it down.
pub fn active_loudness_db(pcm: &[f32], ranges: &[(usize, usize)], rate: usize) -> f32 {
    let frame = (rate * 3 / 100).max(1);
    let mut energies: Vec<f32> = Vec::new();
    for &(a, b) in ranges {
        let b = b.min(pcm.len());
        let mut at = a;
        while at < b {
            let end = (at + frame).min(b);
            let f = &pcm[at..end];
            energies.push(f.iter().map(|x| x * x).sum::<f32>() / f.len() as f32);
            at = end;
        }
    }
    if energies.is_empty() { return -100.0; }
    energies.sort_by(|x, y| y.total_cmp(x));
    let top = &energies[..energies.len().div_ceil(2)];
    let ms = top.iter().sum::<f32>() / top.len() as f32;
    if ms <= 1e-10 { -100.0 } else { (10.0 * ms.log10()).max(-100.0) }
}

/// Learns how loud your own voice is on the microphone, from the stretches of speech it hears.
/// You are the nearest speaker, so your voice is the loud end of what it hears: the level that
/// the loudest quarter of all speech time reaches.
#[derive(Debug, Default, Clone)]
pub struct VoiceLevel {
    /// (loudness, length in ms) of each stretch heard.
    heard: Vec<(f32, u64)>,
}

impl VoiceLevel {
    /// How much speech is needed before the level is trusted.
    const ENOUGH_MS: u64 = 6_000;

    pub fn add(&mut self, db: f32, ms: u64) {
        if ms > 0 && db > -90.0 { self.heard.push((db, ms)); }
    }

    /// Your voice's usual loudness, once enough speech has been heard.
    pub fn reference(&self) -> Option<f32> {
        let total: u64 = self.heard.iter().map(|h| h.1).sum();
        if total < Self::ENOUGH_MS { return None; }
        let mut loud = self.heard.clone();
        loud.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut acc = 0;
        for (db, ms) in loud {
            acc += ms;
            if acc * 4 >= total { return Some(db); }
        }
        None
    }

    /// True when a stretch this loud is someone near you rather than you.
    pub fn is_nearby(&self, db: f32, how: NearbyVoices) -> bool {
        match (how.margin_db(), self.reference()) {
            (Some(margin), Some(you)) => db < you - margin,
            _ => false,
        }
    }
}

/// Lines speech models are known to write when they hear only noise. Never said in a real
/// meeting, so dropped wherever they appear alone.
pub fn is_made_up(text: &str) -> bool {
    let t: String = text.trim().trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    matches!(t.as_str(),
        "you" | "thanks for watching" | "thank you for watching" | "please subscribe"
        | "like and subscribe" | "subtitles by the amaraorg community" | "subtitles by the amara.org community")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_stretches_join_and_padding_is_clamped() {
        let spans = [(1_000, 2_000), (2_300, 3_000), (9_000, 9_500)];
        assert_eq!(merge_spans(&spans, 500, 100, 9_550), vec![(900, 3_100), (8_900, 9_550)]);
        assert_eq!(merge_spans(&[(0, 50)], 0, 100, 1_000), vec![(0, 150)]);
        assert!(merge_spans(&[(5, 5), (2_000, 3_000)], 0, 0, 1_000).is_empty());
    }

    #[test]
    fn loudness_is_in_decibels() {
        assert_eq!(loudness_db(&[]), -100.0);
        assert_eq!(loudness_db(&[0.0; 10]), -100.0);
        assert!((loudness_db(&[1.0, -1.0]) - 0.0).abs() < 0.01);
        assert!((loudness_db(&[0.1, -0.1]) + 20.0).abs() < 0.01);
    }

    #[test]
    fn quieter_voices_are_spotted_once_yours_is_known() {
        let mut v = VoiceLevel::default();
        // Not enough speech yet: nothing is left out.
        v.add(-24.0, 3_000);
        assert!(!v.is_nearby(-50.0, NearbyVoices::Standard));
        // You, then a colleague 14 dB quieter, for less of the time.
        v.add(-25.0, 4_000);
        v.add(-23.0, 3_000);
        v.add(-38.0, 2_000);
        let you = v.reference().unwrap();
        assert!((-25.0..=-23.0).contains(&you), "reference {you}");
        assert!(v.is_nearby(-38.0, NearbyVoices::Standard));
        assert!(!v.is_nearby(-30.0, NearbyVoices::Standard));
        assert!(v.is_nearby(-30.0, NearbyVoices::Strict));
        assert!(!v.is_nearby(-38.0, NearbyVoices::Gentle));
        assert!(!v.is_nearby(-60.0, NearbyVoices::Keep));
    }

    #[test]
    fn only_speech_is_kept_and_measured() {
        let pcm: Vec<f32> = (0..100).map(|i| if (20..40).contains(&i) { 0.5 } else { 0.01 }).collect();
        let kept = keep_only(&pcm, &[(20, 40)]);
        assert_eq!(kept[19], 0.0);
        assert_eq!(kept[20], 0.5);
        assert_eq!(kept[40], 0.0);
        assert_eq!(within(&[(20, 40), (60, 80)], 30, 70), vec![(30, 40), (60, 70)]);
        assert!(within(&[(20, 40)], 50, 70).is_empty());
        // A loud stretch with a pause in it still reads as loud.
        let mut speech = vec![0.1f32; 3_000];
        speech.extend(vec![0.0f32; 1_000]);
        let db = active_loudness_db(&speech, &[(0, speech.len())], 1_000);
        assert!((db + 20.0).abs() < 0.5, "{db}");
        assert_eq!(active_loudness_db(&speech, &[], 1_000), -100.0);
    }

    #[test]
    fn made_up_lines_are_recognised() {
        assert!(is_made_up(" you "));
        assert!(is_made_up("Thanks for watching!"));
        assert!(!is_made_up("Thank you, see you Monday."));
        assert!(!is_made_up("Can you hear me?"));
    }
}

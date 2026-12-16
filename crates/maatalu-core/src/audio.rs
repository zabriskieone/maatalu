//! Small audio helpers that don't need the operating system: mixing to mono, and cutting long
//! recordings into pieces a model can take, at quiet moments so words aren't split.

/// Averages interleaved channels into one.
pub fn mix_to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 { return interleaved.to_vec(); }
    interleaved.chunks(channels).map(|f| f.iter().sum::<f32>() / f.len() as f32).collect()
}

/// True when a recording is digital silence: what a Mac sends when an app hasn't been
/// allowed to use the microphone.
pub fn is_silent(pcm: &[f32]) -> bool {
    pcm.iter().all(|x| x.abs() < 1e-4)
}

/// Splits audio into pieces no longer than `max_len` samples. Each cut is placed at the
/// quietest 100 ms in the last `search` samples before the limit. Returns (start, end) ranges.
pub fn split_at_quiet(pcm: &[f32], rate: usize, max_len: usize, search: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if pcm.is_empty() || max_len == 0 { return out; }
    let frame = (rate / 10).max(1);
    let mut start = 0;
    while pcm.len() - start > max_len {
        let limit = start + max_len;
        let from = limit.saturating_sub(search).max(start + frame);
        let mut best = limit;
        let mut best_energy = f32::MAX;
        let mut at = from;
        while at + frame <= limit {
            let e: f32 = pcm[at..at + frame].iter().map(|x| x * x).sum();
            if e < best_energy { best_energy = e; best = at + frame / 2; }
            at += frame / 2;
        }
        out.push((start, best));
        start = best;
    }
    out.push((start, pcm.len()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_stereo() {
        assert_eq!(mix_to_mono(&[1.0, 0.0, 0.5, 0.5], 2), vec![0.5, 0.5]);
        assert_eq!(mix_to_mono(&[0.2, 0.4], 1), vec![0.2, 0.4]);
    }

    #[test]
    fn silence_is_spotted() {
        assert!(is_silent(&[0.0; 100]));
        assert!(is_silent(&[]));
        assert!(!is_silent(&[0.0, 0.02, 0.0]));
    }

    #[test]
    fn short_audio_is_one_piece() {
        assert_eq!(split_at_quiet(&[0.1; 100], 10, 200, 50), vec![(0, 100)]);
    }

    #[test]
    fn cuts_at_the_quiet_gap_and_covers_everything() {
        // 10 "seconds" at rate 100: loud, with a silent stretch at 8.0–8.5 s.
        let mut pcm = vec![0.5f32; 1000];
        for x in &mut pcm[800..850] { *x = 0.0; }
        let parts = split_at_quiet(&pcm, 100, 900, 300);
        assert_eq!(parts.len(), 2);
        let cut = parts[0].1;
        assert!((800..=850).contains(&cut), "cut at {cut}");
        assert_eq!(parts[0].0, 0);
        assert_eq!(parts[1], (cut, 1000));
    }

    #[test]
    fn every_piece_respects_the_limit() {
        let pcm: Vec<f32> = (0..10_000).map(|i| ((i as f32) * 0.37).sin()).collect();
        let parts = split_at_quiet(&pcm, 100, 1000, 200);
        assert!(parts.iter().all(|(a, b)| b - a <= 1000 && b > a));
        assert_eq!(parts.last().unwrap().1, 10_000);
        assert!(parts.windows(2).all(|w| w[0].1 == w[1].0));
    }
}

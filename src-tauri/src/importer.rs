//! Reading audio and video files for Import: decode with Symphonia, mix to mono, and resample
//! to the 16 kHz every speech model expects.

use maatalu_core::audio::mix_to_mono;
use rubato::audioadapter_buffers::owned::InterleavedOwned;
use rubato::{Fft, FixedSync, Resampler};
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const RATE: usize = 16_000;

/// Decodes a file into 16 kHz mono samples.
pub fn load_audio(path: &Path) -> Result<Vec<f32>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("Couldn't open the file: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) { hint.with_extension(ext); }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|_| "Maatalu can't read this kind of file yet. Try MP3, M4A, WAV, MP4 or MOV.".to_string())?;
    let mut format = probed.format;
    let track = format.default_track().ok_or("This file has no sound in it.")?;
    let track_id = track.id;
    let rate = track.codec_params.sample_rate.ok_or("This file doesn't say its sample rate.")? as usize;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|_| "Maatalu can't decode the sound in this file yet.".to_string())?;

    let mut mono = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(format!("The file stopped partway: {e}")),
        };
        if packet.track_id() != track_id { continue; }
        match decoder.decode(&packet) {
            Ok(buf) => {
                let spec = *buf.spec();
                let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
                sb.copy_interleaved_ref(buf);
                mono.extend(mix_to_mono(sb.samples(), spec.channels.count()));
            }
            // A damaged packet: skip it and keep going.
            Err(SymError::DecodeError(_)) => continue,
            Err(e) => return Err(format!("Couldn't decode the file: {e}")),
        }
    }
    resample(&mono, rate)
}

/// Changes the sample rate to 16 kHz.
pub fn resample(mono: &[f32], from: usize) -> Result<Vec<f32>, String> {
    if from == RATE || mono.is_empty() { return Ok(mono.to_vec()); }
    let mut r = Fft::<f32>::new(from, RATE, 1024, 1, FixedSync::Input).map_err(|e| e.to_string())?;
    let input = InterleavedOwned::new_from(mono.to_vec(), 1, mono.len()).map_err(|e| e.to_string())?;
    // process_all trims the resampler's start-up delay and returns exactly the resampled audio.
    let out = r.process_all(&input, mono.len(), None).map_err(|e| e.to_string())?;
    let mut v = out.take_data();
    v.truncate(mono.len() * RATE / from);
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resamples_to_the_expected_length() {
        let tone: Vec<f32> = (0..48_000).map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5).collect();
        let out = resample(&tone, 48_000).unwrap();
        assert_eq!(out.len(), 16_000);
        let rms = (out.iter().map(|x| x * x).sum::<f32>() / out.len() as f32).sqrt();
        assert!((rms - 0.3535).abs() < 0.03, "rms {rms}");
    }
}

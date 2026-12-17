//! Recording a meeting: your microphone and the meeting's audio (the other people, as your
//! computer plays them) are captured as two tracks, transcribed live in short pieces, and, when
//! you stop, tidied into one note with speakers. Audio is written to disk as it arrives, so a
//! long meeting doesn't fill memory, and is deleted afterwards unless you chose to keep it.

use crate::speech::Engine;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use audio_capture::{AudioChunk, Recorder, RecorderConfig, Sink};
use maatalu_core::library::{self, Note, Segment, Source};
use maatalu_core::meeting::{self as logic, Chunker, Track};
use maatalu_core::settings::{MeetingAudio, Settings};
use maatalu_core::voice::{self, VoiceLevel};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const RATE: usize = 16_000;

type WavWriter = hound::WavWriter<std::io::BufWriter<std::fs::File>>;

/// One side of the meeting: waiting audio, the file it's written to, and its loudness.
struct TrackBuf {
    chunker: Mutex<Chunker>,
    wav: Mutex<Option<WavWriter>>,
    level: AtomicU32,
    /// Set once any sound arrives, to spot a microphone that only sends silence.
    heard: AtomicBool,
    paused: Arc<AtomicBool>,
}

impl TrackBuf {
    fn new(path: &Path, paused: Arc<AtomicBool>) -> Result<Arc<TrackBuf>, String> {
        let spec = hound::WavSpec { channels: 1, sample_rate: RATE as u32, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let wav = hound::WavWriter::create(path, spec).map_err(|e| format!("Couldn't create the recording file: {e}"))?;
        Ok(Arc::new(TrackBuf { chunker: Mutex::new(Chunker::default()), wav: Mutex::new(Some(wav)), level: AtomicU32::new(0), heard: AtomicBool::new(false), paused }))
    }

    fn push(&self, s: &[f32]) {
        if s.is_empty() || self.paused.load(Ordering::Relaxed) { return; }
        let rms = (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
        self.level.store((rms * 6.0).min(1.0).to_bits(), Ordering::Relaxed);
        if !self.heard.load(Ordering::Relaxed) && !maatalu_core::audio::is_silent(s) { self.heard.store(true, Ordering::Relaxed); }
        self.chunker.lock().unwrap().push(s);
        if let Some(w) = self.wav.lock().unwrap().as_mut() {
            for x in s { let _ = w.write_sample((x.clamp(-1.0, 1.0) * 32767.0) as i16); }
        }
    }

    fn level(&self) -> f32 {
        if self.paused.load(Ordering::Relaxed) { 0.0 } else { f32::from_bits(self.level.load(Ordering::Relaxed)) }
    }

    fn finish_file(&self) {
        if let Some(w) = self.wav.lock().unwrap().take() { let _ = w.finalize(); }
    }
}

struct MicSink(Arc<TrackBuf>);

impl Sink for MicSink {
    fn process_chunk(&mut self, chunk: AudioChunk<'_>) {
        let n = chunk.valid_frames.min(chunk.samples.len());
        self.0.push(&chunk.samples[..n]);
    }
}

/// Turns the device's audio (any rate, any channels) into 16 kHz mono, a block at a time.
struct Downmix {
    channels: usize,
    pending: Vec<f32>,
    resampler: Option<rubato::Fft<f32>>,
}

impl Downmix {
    fn new(rate: usize, channels: usize) -> Result<Downmix, String> {
        let resampler = if rate == RATE { None } else {
            Some(rubato::Fft::<f32>::new(rate, RATE, 1024, 1, rubato::FixedSync::Input).map_err(|e| e.to_string())?)
        };
        Ok(Downmix { channels: channels.max(1), pending: Vec::new(), resampler })
    }

    fn feed(&mut self, interleaved: &[f32], out: &TrackBuf) {
        use rubato::Resampler;
        let mono = maatalu_core::audio::mix_to_mono(interleaved, self.channels);
        let Some(r) = self.resampler.as_mut() else { return out.push(&mono) };
        self.pending.extend_from_slice(&mono);
        loop {
            let need = r.input_frames_next();
            if self.pending.len() < need { break; }
            let block: Vec<f32> = self.pending.drain(..need).collect();
            let Ok(input) = rubato::audioadapter_buffers::owned::InterleavedOwned::new_from(block, 1, need) else { break };
            match r.process(&input, None) {
                Ok(o) => out.push(&o.take_data()),
                Err(_) => break,
            }
        }
    }
}

/// Records what the computer is playing (the meeting's audio) until `stop` receives a message.
/// On a Mac this uses Core Audio's process taps (macOS 14.6 or later); on Windows, WASAPI
/// loopback. Reports back whether it started.
fn system_audio_thread(buf: Arc<TrackBuf>, started: Sender<Result<String, String>>, stop: Receiver<()>) {
    let result = (|| -> Result<cpal::Stream, String> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or("There's no speaker or headphone output to record from.")?;
        let config = device.default_output_config().map_err(|e| format!("Couldn't read the output's format: {e}"))?;
        let rate = config.sample_rate() as usize;
        let channels = config.channels() as usize;
        let stream_config = config.config();
        let err = |e| eprintln!("meeting audio: {e}");
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => {
                let mut dm = Downmix::new(rate, channels)?;
                let b = buf.clone();
                device.build_input_stream::<f32, _, _>(stream_config, move |data: &[f32], _: &cpal::InputCallbackInfo| dm.feed(data, &b), err, None)
            }
            cpal::SampleFormat::I16 => {
                let mut dm = Downmix::new(rate, channels)?;
                let b = buf.clone();
                device.build_input_stream::<i16, _, _>(stream_config, move |data: &[i16], _: &cpal::InputCallbackInfo| {
                    let f: Vec<f32> = data.iter().map(|x| *x as f32 / 32768.0).collect();
                    dm.feed(&f, &b)
                }, err, None)
            }
            other => return Err(format!("The output uses an audio format Maatalu can't record yet ({other:?}).")),
        }.map_err(|e| format!("Couldn't record the meeting's audio: {e}. On a Mac this needs macOS 14.6 or later and permission to record system audio."))?;
        stream.play().map_err(|e| format!("Couldn't start recording the meeting's audio: {e}"))?;
        Ok(stream)
    })();
    match result {
        Ok(stream) => {
            let _ = started.send(Ok("meeting audio".into()));
            let _ = stop.recv();
            drop(stream);
        }
        Err(e) => { let _ = started.send(Err(e)); }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveSegment {
    pub track: Track,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MeetingState {
    /// "recording", "paused", "finishing", "saved" or "error".
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note_id: Option<String>,
    pub mic: bool,
    pub system: bool,
    /// Why the meeting's audio isn't being recorded, if it isn't.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_problem: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Levels {
    pub mic: f32,
    pub system: f32,
    pub elapsed_ms: u64,
    pub paused: bool,
}

enum Cmd { Stop }

/// A meeting in progress. Dropping it without `stop` would leave threads running, so the app
/// always calls `stop`.
pub struct Meeting {
    cmd: Sender<Cmd>,
    mic: Option<Arc<TrackBuf>>,
    system: Option<Arc<TrackBuf>>,
    paused: Arc<AtomicBool>,
    started: Instant,
    paused_for: Arc<Mutex<(Duration, Option<Instant>)>>,
}

impl Meeting {
    pub fn levels(&self) -> Levels {
        let (total, since) = *self.paused_for.lock().unwrap();
        let paused_time = total + since.map(|t| t.elapsed()).unwrap_or_default();
        Levels {
            mic: self.mic.as_ref().map(|t| t.level()).unwrap_or(0.0),
            system: self.system.as_ref().map(|t| t.level()).unwrap_or(0.0),
            elapsed_ms: self.started.elapsed().saturating_sub(paused_time).as_millis() as u64,
            paused: self.paused.load(Ordering::Relaxed),
        }
    }

    pub fn set_paused(&self, paused: bool) {
        let was = self.paused.swap(paused, Ordering::SeqCst);
        let mut p = self.paused_for.lock().unwrap();
        match (was, paused) {
            (false, true) => p.1 = Some(Instant::now()),
            (true, false) => { if let Some(t) = p.1.take() { p.0 += t.elapsed(); } }
            _ => {}
        }
    }

    pub fn stop(self) {
        let _ = self.cmd.send(Cmd::Stop);
    }
}

pub struct StartOptions {
    pub title: String,
    pub settings: Settings,
    pub model: PathBuf,
    pub model_id: String,
    pub speaker_model: Option<PathBuf>,
    pub library_dir: PathBuf,
    pub recordings_dir: PathBuf,
}

fn emit_state(app: &AppHandle, s: MeetingState) {
    let _ = app.emit("meeting-state", s);
}

/// Starts recording. Returns once the microphone (and, if chosen, the meeting's audio) is
/// running; transcription and saving carry on in the background.
pub fn start(app: AppHandle, engine: Arc<Engine>, opt: StartOptions) -> Result<Meeting, String> {
    std::fs::create_dir_all(&opt.recordings_dir).map_err(|e| e.to_string())?;
    let id = format!("{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    let paused = Arc::new(AtomicBool::new(false));
    let want_mic = opt.settings.meeting_audio != MeetingAudio::SystemOnly;
    let want_system = opt.settings.meeting_audio != MeetingAudio::MicOnly;
    let mic_path = opt.recordings_dir.join(format!("{id}-mic.wav"));
    let sys_path = opt.recordings_dir.join(format!("{id}-meeting.wav"));

    // Microphone.
    if want_mic { crate::recorder::check_permission()?; }
    let (mic_buf, recorder) = if want_mic {
        let buf = TrackBuf::new(&mic_path, paused.clone())?;
        let rec = Recorder::<MicSink>::open(RecorderConfig::speech()).map_err(|e| format!("Couldn't open the microphone: {e}"))?;
        rec.start(MicSink(buf.clone())).map_err(|e| format!("Couldn't start the microphone: {}", e.error))?;
        (Some(buf), Some(rec))
    } else { (None, None) };

    // The meeting's audio.
    let mut system_problem = None;
    let (sys_buf, sys_stop) = if want_system {
        let buf = TrackBuf::new(&sys_path, paused.clone())?;
        let (started_tx, started_rx) = channel();
        let (stop_tx, stop_rx) = channel();
        let b = buf.clone();
        std::thread::Builder::new().name("maatalu-meeting-audio".into())
            .spawn(move || system_audio_thread(b, started_tx, stop_rx)).map_err(|e| e.to_string())?;
        match started_rx.recv_timeout(Duration::from_secs(8)) {
            Ok(Ok(_)) => (Some(buf), Some(stop_tx)),
            Ok(Err(e)) => { system_problem = Some(e); buf.finish_file(); let _ = std::fs::remove_file(&sys_path); (None, None) }
            Err(_) => { system_problem = Some("The meeting's audio didn't start in time.".into()); buf.finish_file(); let _ = std::fs::remove_file(&sys_path); (None, None) }
        }
    } else { (None, None) };

    if mic_buf.is_none() && sys_buf.is_none() {
        return Err(system_problem.unwrap_or_else(|| "Nothing to record.".into()));
    }
    let state = MeetingState {
        state: "recording".into(), mic: mic_buf.is_some(), system: sys_buf.is_some(), system_problem: system_problem.clone(), ..Default::default()
    };
    emit_state(&app, state.clone());

    let (cmd_tx, cmd_rx) = channel::<Cmd>();
    let meeting = Meeting {
        cmd: cmd_tx, mic: mic_buf.clone(), system: sys_buf.clone(), paused: paused.clone(),
        started: Instant::now(), paused_for: Arc::new(Mutex::new((Duration::ZERO, None))),
    };

    // The worker: transcribes pieces as they're ready, then finishes the note.
    std::thread::Builder::new().name("maatalu-meeting".into()).spawn(move || {
        let started_at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let tracks: Vec<(Track, Arc<TrackBuf>)> = [(Track::Mic, mic_buf), (Track::System, sys_buf)]
            .into_iter().filter_map(|(t, b)| b.map(|b| (t, b))).collect();
        // Each line with the loudness of its speech, to leave out quieter voices near you at the end.
        let mut done: Vec<(Track, Segment, f32)> = Vec::new();
        let lang = opt.settings.language.clone();
        let words = opt.settings.cleanup.custom_words.clone();
        // Quieter voices are only left out in a call, where the people on it come in on the
        // meeting's audio. In a room (microphone only), everyone is on the microphone.
        let nearby = opt.settings.nearby_voices;
        let gate = nearby.margin_db().is_some() && tracks.iter().any(|(t, _)| *t == Track::System) && tracks.iter().any(|(t, _)| *t == Track::Mic);
        let mut you = VoiceLevel::default();
        let transcribe = |track: Track, at: usize, piece: Vec<f32>, done: &mut Vec<(Track, Segment, f32)>, you: &mut VoiceLevel| {
            let offset = at as u64 * 1000 / RATE as u64;
            match heard_speech(&engine, &opt.model, &piece, &lang, &words) {
                Ok(lines) => for Line { segment: mut s, db, speech_ms } in lines {
                    s.start_ms += offset;
                    s.end_ms += offset;
                    s.text = maatalu_core::cleanup::clean(&s.text, &opt.settings.cleanup);
                    if s.text.is_empty() { continue; }
                    let nearby_voice = track == Track::Mic && gate && {
                        you.add(db, speech_ms);
                        you.is_nearby(db, nearby)
                    };
                    if !nearby_voice {
                        let _ = app.emit("meeting-segment", LiveSegment { track, start_ms: s.start_ms, end_ms: s.end_ms, text: s.text.clone() });
                    }
                    done.push((track, s, db));
                },
                Err(e) => emit_state(&app, MeetingState { state: "recording".into(), message: Some(e), ..state.clone() }),
            }
        };
        // Live: a piece every ~12 seconds, cut at a pause.
        let began = Instant::now();
        let mut warned = false;
        loop {
            let stop = matches!(cmd_rx.recv_timeout(Duration::from_millis(1500)), Ok(Cmd::Stop) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected));
            if stop { break; }
            // A microphone that has sent nothing but silence for 8 seconds is switched off.
            if !warned && began.elapsed() > Duration::from_secs(8) {
                if let Some((_, b)) = tracks.iter().find(|(t, _)| *t == Track::Mic) {
                    if !b.heard.load(Ordering::Relaxed) && !b.paused.load(Ordering::Relaxed) {
                        warned = true;
                        emit_state(&app, MeetingState { state: "recording".into(), message: Some(crate::recorder::SILENT.into()), ..state.clone() });
                    }
                }
            }
            for (t, b) in &tracks {
                let next = b.chunker.lock().unwrap().take(RATE, RATE * 12, RATE * 28, RATE * 4, false);
                if let Some((at, piece)) = next { transcribe(*t, at, piece, &mut done, &mut you); }
            }
        }

        // Stop capturing, then transcribe what's left.
        emit_state(&app, MeetingState { state: "finishing".into(), message: Some("Writing up the last few seconds…".into()), ..state.clone() });
        if let Some(r) = recorder { let _ = r.stop(); }
        if let Some(tx) = sys_stop { let _ = tx.send(()); }
        std::thread::sleep(Duration::from_millis(200));
        for (t, b) in &tracks {
            b.finish_file();
            loop {
                let next = b.chunker.lock().unwrap().take(RATE, RATE * 12, RATE * 28, RATE * 4, true);
                let Some((at, piece)) = next else { break };
                transcribe(*t, at, piece, &mut done, &mut you);
            }
        }

        // Now that the whole meeting has been heard, your voice's level is known best: leave out
        // the microphone lines that were someone quieter nearby (including early ones shown live).
        let (mic_segs, mut sys_segs): (Vec<Segment>, Vec<Segment>) = {
            let mut m = Vec::new(); let mut s = Vec::new();
            for (t, seg, db) in done {
                if t == Track::Mic {
                    if !(gate && you.is_nearby(db, nearby)) { m.push(seg) }
                } else { s.push(seg) }
            }
            (m, s)
        };
        let mic_segs = logic::remove_echo(mic_segs, &sys_segs);

        // Tell the other speakers apart, when a speaker model is downloaded.
        if let (true, Some(spk), false) = (opt.settings.label_speakers, &opt.speaker_model, sys_segs.is_empty()) {
            emit_state(&app, MeetingState { state: "finishing".into(), message: Some("Telling speakers apart…".into()), ..state.clone() });
            if let Ok(pcm) = read_wav(&sys_path) {
                match engine.speakers(spk, &pcm) {
                    Ok(turns) if !turns.is_empty() => logic::label_speakers(&mut sys_segs, &turns),
                    Ok(_) => {}
                    Err(e) => eprintln!("{e}"),
                }
            }
        }
        let segments = logic::merge(mic_segs, sys_segs);

        // Keep one mixed recording if asked; always remove the working files.
        let mut audio = String::new();
        if opt.settings.keep_meeting_audio {
            let a = read_wav(&mic_path).unwrap_or_default();
            let b = read_wav(&sys_path).unwrap_or_default();
            let name = format!("{id}.wav");
            if write_wav(&opt.recordings_dir.join(&name), &logic::mix(&a, &b)).is_ok() { audio = name; }
        }
        let _ = std::fs::remove_file(&mic_path);
        let _ = std::fs::remove_file(&sys_path);

        let duration_ms = segments.iter().map(|s| s.end_ms).max().unwrap_or(0);
        let title = if opt.title.trim().is_empty() { "Meeting".to_string() } else { opt.title.trim().to_string() };
        let note = Note {
            id: id.clone(), title, source: Source::Meeting, created: started_at, duration_ms, model: opt.model_id.clone(),
            file_name: String::new(), audio, summary: None, my_notes: String::new(), attachments: Vec::new(), segments,
        };
        match library::save(&opt.library_dir, &note) {
            Ok(()) => emit_state(&app, MeetingState { state: "saved".into(), note_id: Some(id), ..state }),
            Err(e) => emit_state(&app, MeetingState { state: "error".into(), message: Some(format!("Couldn't save the meeting: {e}")), ..state }),
        }
    }).map_err(|e| e.to_string())?;

    Ok(meeting)
}

/// A line heard in one piece of a meeting, with how loud its speech was and how long.
pub struct Line {
    /// Times are within the piece.
    pub segment: Segment,
    pub db: f32,
    pub speech_ms: u64,
}

/// Transcribes the speech in one piece of a track. Only stretches with speech go to the model:
/// the rest is silenced, so room noise and silence can't become made-up words, and times within
/// the piece don't move. A piece with no speech never reaches the model.
pub fn heard_speech(engine: &Engine, model: &Path, piece: &[f32], language: &str, words: &[String]) -> Result<Vec<Line>, String> {
    let spans = match engine.speech_spans(piece, 0.5) {
        Ok(found) => voice::merge_spans(&found, RATE / 2, RATE / 5, piece.len()),
        Err(e) => { eprintln!("{e}"); vec![(0, piece.len())] }
    };
    if spans.is_empty() { return Ok(Vec::new()); }
    let heard = engine.transcribe(model, &voice::keep_only(piece, &spans), language, words, true)?;
    let mut lines = Vec::new();
    for mut s in heard.segments {
        // Where this line sits in the piece, and how much of that is speech.
        let (a, b) = ((s.start_ms as usize * RATE / 1000).min(piece.len()), (s.end_ms as usize * RATE / 1000).min(piece.len()));
        let speech = voice::within(&spans, a, b);
        let speech_len: usize = speech.iter().map(|(x, y)| y - x).sum();
        if b > a && speech_len * 4 < b - a && speech_len < RATE / 3 { continue; } // written over silence
        // Whisper's times drift into silence around speech; the detector's are exact.
        if let (Some(first), Some(last)) = (speech.first(), speech.last()) {
            s.start_ms = (first.0 * 1000 / RATE) as u64;
            s.end_ms = (last.1 * 1000 / RATE) as u64;
        }
        s.speaker = None;
        if s.text.trim().is_empty() || voice::is_made_up(&s.text) { continue; }
        lines.push(Line { db: voice::active_loudness_db(piece, &speech, RATE), speech_ms: (speech_len * 1000 / RATE) as u64, segment: s });
    }
    Ok(lines)
}

pub fn read_wav(path: &Path) -> Result<Vec<f32>, String> {
    let mut r = hound::WavReader::open(path).map_err(|e| e.to_string())?;
    Ok(r.samples::<i16>().filter_map(Result::ok).map(|x| x as f32 / 32768.0).collect())
}

fn write_wav(path: &Path, pcm: &[f32]) -> Result<(), String> {
    let spec = hound::WavSpec { channels: 1, sample_rate: RATE as u32, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
    for x in pcm { w.write_sample((x.clamp(-1.0, 1.0) * 32767.0) as i16).map_err(|e| e.to_string())?; }
    w.finalize().map_err(|e| e.to_string())
}

/// A meeting piece through the speech detector and a real model. Needs MAATALU_TEST_MODEL (a
/// Whisper model) and MAATALU_TEST_SPEECH (a 16 kHz mono WAV of speech); skipped without.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_writes_nothing_and_speech_keeps_its_time() {
        let (Ok(model), Ok(talk)) = (std::env::var("MAATALU_TEST_MODEL"), std::env::var("MAATALU_TEST_SPEECH")) else { return };
        let (model, talk) = (PathBuf::from(model), read_wav(Path::new(&talk)).unwrap());
        let engine = Engine::default();
        engine.set_vad_dir(&std::env::temp_dir().join(format!("maatalu-vad-m-{}", std::process::id())));
        let mut x: u32 = 7;
        let mut noise = |n: usize, level: f32| -> Vec<f32> {
            (0..n).map(|_| { x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); ((x >> 8) as f32 / 16_777_216.0 * 2.0 - 1.0) * level }).collect()
        };
        // Twelve seconds of an office hum with no one speaking.
        let room = noise(RATE * 12, 0.02);
        let before = engine.transcribe(&model, &room, "en", &[], true).unwrap();
        println!("room noise, straight to the model: {:?}", before.text);
        assert!(heard_speech(&engine, &model, &room, "en", &[]).unwrap().is_empty());
        // Four seconds of hum, then speech: the words come back, timed after the hum.
        let mut piece = noise(RATE * 4, 0.02);
        piece.extend(&talk);
        let lines = heard_speech(&engine, &model, &piece, "en", &[]).unwrap();
        let text: String = lines.iter().map(|l| l.segment.text.as_str()).collect::<Vec<_>>().join(" ");
        println!("speech after hum: {text:?} at {:?}", lines.iter().map(|l| (l.segment.start_ms, l.segment.end_ms, l.db as i32)).collect::<Vec<_>>());
        assert!(text.to_lowercase().contains("country"), "{text}");
        assert!(lines[0].segment.start_ms >= 3_500, "{}", lines[0].segment.start_ms);
        assert!(lines.iter().all(|l| l.db > -30.0 && l.speech_ms > 0));
        assert!(engine.try_unload());
    }
}

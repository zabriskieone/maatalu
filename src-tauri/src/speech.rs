//! Turning audio into words with transcribe.cpp. Models stay loaded between uses, because
//! loading is the slow part; up to two are kept, so the dictation model and the meeting model
//! can both be ready. A session (the model's working memory) is kept with each.

use maatalu_core::library::Segment;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use transcribe_cpp::{Feature, Model, RunOptions, Session, TimestampKind};

/// The longest piece sent to a model at once: 28 seconds of 16 kHz audio.
const PIECE: usize = 16_000 * 28;

struct Loaded {
    path: PathBuf,
    model: Model,
    session: Session,
}

/// What a transcription produced.
pub struct Heard {
    pub text: String,
    pub segments: Vec<Segment>,
}

/// How many models stay loaded at once.
const KEEP: usize = 2;

#[derive(Default)]
pub struct Engine {
    /// Most recently used last.
    loaded: Mutex<Vec<Loaded>>,
    /// Speaker-labelling runs in progress; each loads its own model outside `loaded`.
    labelling: std::sync::atomic::AtomicUsize,
}

/// Counts a speaker-labelling run for as long as it lives.
struct Running<'a>(&'a std::sync::atomic::AtomicUsize);
impl<'a> Running<'a> {
    fn start(n: &'a std::sync::atomic::AtomicUsize) -> Self { n.fetch_add(1, std::sync::atomic::Ordering::SeqCst); Running(n) }
}
impl Drop for Running<'_> {
    fn drop(&mut self) { self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst); }
}

impl Engine {
    /// Loads a model file ahead of time so the first dictation is quick.
    pub fn preload(&self, path: &Path) -> Result<(), String> {
        let mut slots = self.loaded.lock().unwrap();
        Self::ready(&mut slots, path).map(|_| ())
    }

    /// The loaded model for `path`, loading it (and freeing the least recently used) if needed.
    fn ready<'a>(slots: &'a mut Vec<Loaded>, path: &Path) -> Result<&'a mut Loaded, String> {
        if let Some(i) = slots.iter().position(|l| l.path == path) {
            let l = slots.remove(i);
            slots.push(l);
        } else {
            while slots.len() >= KEEP { slots.remove(0); } // free memory before loading
            let model = Model::load(path).map_err(|e| format!("Couldn't load the model: {e}"))?;
            let session = model.session().map_err(|e| format!("Couldn't start the model: {e}"))?;
            slots.push(Loaded { path: path.to_path_buf(), model, session });
        }
        Ok(slots.last_mut().expect("a loaded model"))
    }

    /// The loaded model's architecture and limits, for diagnostics in tests.
    #[cfg(test)]
    pub fn describe(&self) -> String {
        let slots = self.loaded.lock().unwrap();
        let Some(l) = slots.last() else { return "no model".into() };
        let lim = l.session.limits().ok();
        format!("{} max_audio_ms={:?} n_ctx={:?}", l.model.arch(), lim.as_ref().map(|x| x.effective_max_audio_ms), lim.as_ref().map(|x| x.effective_n_ctx))
    }

    /// Finds who spoke when, with a speaker-labelling model (such as Sortformer). Long audio is
    /// handled in pieces of up to ten minutes; speaker numbers are only consistent within a
    /// piece, so later pieces are matched to earlier ones by turn order, which is good enough
    /// for meetings with a few people.
    pub fn speakers(&self, path: &Path, pcm: &[f32]) -> Result<Vec<maatalu_core::meeting::Turn>, String> {
        let _running = Running::start(&self.labelling);
        let model = Model::load(path).map_err(|e| format!("Couldn't load the speaker model: {e}"))?;
        let mut session = model.diarize_session().map_err(|e| format!("This isn't a speaker-labelling model: {e}"))?;
        let mut turns = Vec::new();
        let piece = 16_000 * 600;
        for (i, chunk) in pcm.chunks(piece).enumerate() {
            let offset = (i * piece) as u64 * 1000 / 16_000;
            let out = session.run(chunk, &Default::default()).map_err(|e| format!("Speaker labelling failed: {e}"))?;
            turns.extend(out.into_iter().filter(|t| t.t1_ms > t.t0_ms).map(|t| maatalu_core::meeting::Turn {
                start_ms: offset + t.t0_ms.max(0) as u64,
                end_ms: offset + t.t1_ms.max(0) as u64,
                speaker: t.speaker_id.max(1) as u32,
            }));
        }
        Ok(turns)
    }

    /// Frees the model's memory.
    pub fn unload(&self) {
        self.loaded.lock().unwrap().clear();
    }

    /// Frees the models if nothing is using them right now; false while a transcription or
    /// speaker labelling is running.
    pub fn try_unload(&self) -> bool {
        if self.labelling.load(std::sync::atomic::Ordering::SeqCst) > 0 { return false; }
        match self.loaded.try_lock() {
            Ok(mut slots) => { slots.clear(); true }
            Err(std::sync::TryLockError::Poisoned(p)) => { p.into_inner().clear(); true }
            Err(std::sync::TryLockError::WouldBlock) => false,
        }
    }

    /// Transcribes 16 kHz mono audio of any length. `language` is a code such as "en", or
    /// "auto". Longer recordings are cut into pieces of under 28 seconds at quiet moments
    /// (Whisper's own window is 30 seconds, and smaller models drift on longer pieces).
    pub fn transcribe(&self, path: &Path, pcm: &[f32], language: &str, vocabulary: &[String], timestamps: bool) -> Result<Heard, String> {
        self.transcribe_long(path, pcm, language, vocabulary, timestamps, |_| {})
    }

    /// As `transcribe`, reporting progress from 0 to 1 after each piece. Segment times are from
    /// the start of the recording.
    pub fn transcribe_long(&self, path: &Path, pcm: &[f32], language: &str, vocabulary: &[String], timestamps: bool, mut progress: impl FnMut(f32)) -> Result<Heard, String> {
        if pcm.len() < 16_000 / 4 {
            return Ok(Heard { text: String::new(), segments: vec![] });
        }
        self.preload(path)?;
        let parts = maatalu_core::audio::split_at_quiet(pcm, 16_000, PIECE, 16_000 * 4);
        let mut segments = Vec::new();
        let mut texts = Vec::new();
        for (i, (a, b)) in parts.iter().enumerate() {
            let offset = (*a as u64 * 1000) / 16_000;
            let heard = self.run_piece(path, &pcm[*a..*b], language, vocabulary, timestamps)?;
            for mut s in heard.segments {
                s.start_ms += offset;
                s.end_ms += offset;
                if !s.text.is_empty() { segments.push(s); }
            }
            if !heard.text.is_empty() { texts.push(heard.text); }
            progress((i + 1) as f32 / parts.len() as f32);
        }
        Ok(Heard { text: texts.join(" "), segments })
    }

    /// One piece. If the model starts repeating itself, try again in two halves before giving
    /// up on that stretch, so one bad moment doesn't lose a whole recording.
    fn run_piece(&self, path: &Path, pcm: &[f32], language: &str, vocabulary: &[String], timestamps: bool) -> Result<Heard, String> {
        match self.run_once(path, pcm, language, vocabulary, timestamps) {
            Ok(h) => Ok(h),
            Err(e) if e.contains("repeat") && pcm.len() > 16_000 * 4 => {
                let mid = pcm.len() / 2;
                let a = self.run_piece(path, &pcm[..mid], language, vocabulary, timestamps)?;
                let mut b = self.run_piece(path, &pcm[mid..], language, vocabulary, timestamps)?;
                let off = (mid as u64 * 1000) / 16_000;
                for s in &mut b.segments { s.start_ms += off; s.end_ms += off; }
                let text = [a.text, b.text].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
                Ok(Heard { text, segments: a.segments.into_iter().chain(b.segments).collect() })
            }
            Err(e) if e.contains("repeat") => Ok(Heard { text: String::new(), segments: vec![] }),
            Err(e) => Err(e),
        }
    }

    fn run_once(&self, path: &Path, pcm: &[f32], language: &str, vocabulary: &[String], timestamps: bool) -> Result<Heard, String> {
        let mut slots = self.loaded.lock().unwrap();
        let l = Self::ready(&mut slots, path)?;
        let caps = l.model.capabilities().map_err(|e| e.to_string())?;
        let mut opts = RunOptions::default();
        if language != "auto" && (caps.languages.is_empty() || caps.languages.iter().any(|c| c == language)) {
            opts.language = Some(language.to_string());
        }
        if l.model.supports(Feature::Vocabulary) {
            opts.vocabulary = vocabulary.to_vec();
        }
        // Imports need times for each paragraph. Dictation leaves the model's own default:
        // Whisper transcribes less reliably with its timestamps switched off.
        if timestamps && caps.max_timestamp_kind != TimestampKind::None { opts.timestamps = TimestampKind::Segment; }
        let t = l.session.run(pcm, &opts).map_err(|e| format!("Transcription failed: {e}"))?;
        let segments = if t.segments.is_empty() {
            vec![Segment { start_ms: 0, end_ms: (pcm.len() as u64 * 1000) / 16_000, speaker: None, text: t.text.trim().to_string() }]
        } else {
            t.segments.iter().map(|s| Segment {
                start_ms: s.t0_ms.max(0) as u64,
                end_ms: s.t1_ms.max(0) as u64,
                speaker: (s.speaker_id > 0).then(|| format!("Speaker {}", s.speaker_id)),
                text: s.text.trim().to_string(),
            }).collect()
        };
        Ok(Heard { text: t.text.trim().to_string(), segments })
    }
}

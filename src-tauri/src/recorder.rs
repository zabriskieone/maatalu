//! The microphone. One thread owns the recorder so the rest of the app only sends it "start" and
//! "stop"; audio arrives as 16 kHz mono, ready for every speech model. The current loudness is
//! kept for the listening pill's level meter.

use audio_capture::{AudioChunk, Recorder, RecorderConfig, Sink};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;

/// Collects samples and keeps a running loudness (0–1) for the level meter.
struct LevelSink {
    samples: Vec<f32>,
    level: Arc<AtomicU32>,
}

impl Sink for LevelSink {
    fn process_chunk(&mut self, chunk: AudioChunk<'_>) {
        let n = chunk.valid_frames.min(chunk.samples.len());
        let s = &chunk.samples[..n];
        self.samples.extend_from_slice(s);
        if !s.is_empty() {
            let rms = (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
            // Speech sits around 0.02–0.2 RMS; stretch that across the meter.
            let level = (rms * 6.0).min(1.0);
            self.level.store(level.to_bits(), Ordering::Relaxed);
        }
    }
}

enum Command {
    Start(Sender<Result<String, String>>),
    Stop(Sender<Result<Vec<f32>, String>>),
}

/// Fails with plain instructions when the system has said no to the microphone, and opens
/// the right settings page on a Mac.
pub fn check_permission() -> Result<(), String> {
    if audio_capture::permission_status() == audio_capture::Permission::Denied {
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("open").arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone").spawn();
        return Err(MIC_OFF.into());
    }
    Ok(())
}

pub const MIC_OFF: &str = if cfg!(target_os = "macos") {
    "Maatalu isn't allowed to use the microphone. Turn on Maatalu in System Settings → Privacy & Security → Microphone, then try again."
} else {
    "Maatalu isn't allowed to use the microphone. Turn on microphone access for desktop apps in Settings → Privacy & security → Microphone, then try again."
};

/// What to say when a recording comes back as pure silence.
pub const SILENT: &str = if cfg!(target_os = "macos") {
    "The microphone sent only silence. Check that Maatalu is on in System Settings → Privacy & Security → Microphone, and that the right microphone is chosen in Sound settings."
} else {
    "The microphone sent only silence. Check microphone access in Settings → Privacy & security → Microphone, and the input device in Sound settings."
};

/// A handle to the microphone thread. Cheap to clone.
#[derive(Clone)]
pub struct Mic {
    tx: Sender<Command>,
    level: Arc<AtomicU32>,
}

impl Mic {
    pub fn spawn() -> Mic {
        let (tx, rx) = channel::<Command>();
        let level = Arc::new(AtomicU32::new(0));
        let lv = level.clone();
        std::thread::Builder::new().name("maatalu-mic".into()).spawn(move || {
            let mut recorder: Option<Recorder<LevelSink>> = None;
            for cmd in rx {
                match cmd {
                    Command::Start(reply) => {
                        // Open the microphone fresh each time, so a device plugged in since the
                        // last dictation (or one that failed) is picked up.
                        let result = Recorder::<LevelSink>::open(RecorderConfig::speech())
                            .map_err(|e| format!("Couldn't open the microphone: {e}"))
                            .and_then(|r| {
                                let name = r.info().device.name.clone();
                                r.start(LevelSink { samples: Vec::with_capacity(16_000 * 30), level: lv.clone() })
                                    .map_err(|e| format!("Couldn't start recording: {}", e.error))?;
                                recorder = Some(r);
                                Ok(name)
                            });
                        let _ = reply.send(result);
                    }
                    Command::Stop(reply) => {
                        lv.store(0, Ordering::Relaxed);
                        let result = match recorder.take() {
                            None => Err("Maatalu wasn't recording.".to_string()),
                            Some(r) => r.stop().map(|s| s.sink.samples).map_err(|e| format!("The recording stopped early: {e}")),
                        };
                        let _ = reply.send(result);
                    }
                }
            }
        }).expect("a microphone thread");
        Mic { tx, level }
    }

    /// Starts recording; returns the microphone's name.
    pub fn start(&self) -> Result<String, String> {
        check_permission()?;
        let (tx, rx) = channel();
        self.tx.send(Command::Start(tx)).map_err(|_| "The microphone thread stopped.")?;
        rx.recv().map_err(|_| "The microphone thread stopped.".to_string())?
    }

    /// Stops recording and returns 16 kHz mono samples.
    pub fn stop(&self) -> Result<Vec<f32>, String> {
        let (tx, rx) = channel();
        self.tx.send(Command::Stop(tx)).map_err(|_| "The microphone thread stopped.")?;
        rx.recv().map_err(|_| "The microphone thread stopped.".to_string())?
    }

    /// The current loudness, 0–1.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }
}

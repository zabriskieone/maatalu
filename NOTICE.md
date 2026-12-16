# Credits

Maatalu learns from two open-source apps and reuses parts of their work, with thanks. Both are
MIT-licensed.

| Project | What Maatalu uses | Licence |
|---|---|---|
| [Handy](https://github.com/cjpais/handy) by CJ Pais | Its model catalogue ([@handy-computer/models](https://github.com/handy-computer/models) 0.5.0, copied in `tools/handy-catalog.json`) and its approach to on-device dictation | MIT, © 2025 CJ Pais |
| [transcribe.cpp / transcribe-cpp](https://github.com/handy-computer/transcribe.cpp) | The speech engine: runs Whisper, Parakeet, Moonshine and other models on this computer | MIT |
| [handy-recorder](https://github.com/handy-computer/handy-recorder) | Microphone capture at 16 kHz mono | MIT |
| [enigo](https://github.com/enigo-rs/enigo), [arboard](https://github.com/1Password/arboard), [active-win-pos-rs](https://github.com/dimusic/active-win-pos-rs) | Pressing paste or typing, the clipboard, and which app has focus | MIT (arboard: MIT or Apache-2.0) |
| [cpal](https://github.com/RustAudio/cpal) (as handy-cpal), [hound](https://github.com/ruuda/hound) | Recording the meeting's audio (Core Audio taps, WASAPI loopback), and WAV files | Apache-2.0 |
| [Symphonia](https://github.com/pdeljanov/Symphonia), [Rubato](https://github.com/HEnquist/rubato) | Reading audio and video files for Import, and changing their sample rate | MPL-2.0; MIT or Apache-2.0 |
| [Meetily](https://github.com/Zackriya-Solutions/meetily) by Zackriya Solutions | Its lists of compressed Whisper, Parakeet ONNX and built-in summary models, and its approach to private meeting notes | MIT, © 2024 Zackriya Solutions |

Each speech and language model keeps its own licence, shown on the Models screen and in
`crates/maatalu-core/data/models.json`. Models are downloaded from Hugging Face when you choose them;
none are bundled with the app.

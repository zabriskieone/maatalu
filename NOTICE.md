# Third-party licences

Maatalu includes these open-source libraries and data, under their own licences.

| Project | What Maatalu uses | Licence |
|---|---|---|
| [@handy-computer/models](https://github.com/handy-computer/models) 0.5.0 | The model catalogue (names, sizes, languages and download links), copied in `tools/catalog-source.json` | MIT, © 2025 CJ Pais |
| [transcribe.cpp / transcribe-cpp](https://github.com/handy-computer/transcribe.cpp) | The speech engine: runs Whisper, Parakeet, Moonshine and other models on this computer | MIT |
| [handy-recorder](https://github.com/handy-computer/handy-recorder) | Microphone capture at 16 kHz mono | MIT |
| [Silero VAD](https://github.com/snakers4/silero-vad) v6.2.0, in the whisper.cpp format from [ggml-org/whisper-vad](https://huggingface.co/ggml-org/whisper-vad) | The speech detector built into the app (`src-tauri/resources/silero-vad-v6.2.0.bin`, 0.9 MB): finds when someone is speaking, so only speech is transcribed | MIT, © 2020-present Silero Team |
| [enigo](https://github.com/enigo-rs/enigo), [arboard](https://github.com/1Password/arboard), [active-win-pos-rs](https://github.com/dimusic/active-win-pos-rs) | Pressing paste or typing, the clipboard, and which app has focus | MIT (arboard: MIT or Apache-2.0) |
| [cpal](https://github.com/RustAudio/cpal) (as handy-cpal), [hound](https://github.com/ruuda/hound) | Recording the meeting's audio (Core Audio taps, WASAPI loopback), and WAV files | Apache-2.0 |
| [Symphonia](https://github.com/pdeljanov/Symphonia), [Rubato](https://github.com/HEnquist/rubato) | Reading audio and video files for Import, and changing their sample rate | MPL-2.0; MIT or Apache-2.0 |
| [keyring](https://github.com/hwchen/keyring-rs) | Keeping cloud AI keys in the macOS Keychain or Windows Credential Manager | MIT or Apache-2.0 |
| [reqwest](https://github.com/seanmonstar/reqwest) | Model downloads and requests to the AI engine you choose | MIT or Apache-2.0 |
| [tauri-plugin-autostart](https://github.com/tauri-apps/plugins-workspace/tree/v2/plugins/autostart), [tauri-plugin-single-instance](https://github.com/tauri-apps/plugins-workspace/tree/v2/plugins/single-instance) | Opening at login, and keeping to one running copy | MIT or Apache-2.0 |

Each speech and language model keeps its own licence, shown on the Models screen and in
`crates/maatalu-core/data/models.json`. Models are downloaded from Hugging Face when you choose them;
apart from the small Silero speech detector above, none are bundled with the app.

### Accuracy figures

The accuracy bars and chart on the Models screen use word error rates published by the
[Hugging Face Open ASR Leaderboard](https://huggingface.co/spaces/hf-audio/open_asr_leaderboard)
(read by `tools/accuracy.py`; the date read is shown in the app). Maatalu shows them as words right out of
100 (100 minus the error rate). The leaderboard tests the original models, so the converted copies Maatalu
runs can score slightly differently. Where a compressed copy is shown, its figures are those of the
full-size model and say so.

Apple Intelligence runs through Apple's Foundation Models framework on the Mac; Maatalu doesn't include
Apple's model. Claude, OpenAI and Gemini are used only when you choose them and add your own key; their
terms apply to what you send them.

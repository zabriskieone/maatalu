# Maatalu

Dictation and meeting notes that stay on your computer, for Mac and Windows. A Zabriskie Labs app.

**Maatalu** (మాటలు, said "MAA-tuh-loo") is Telugu for "words" or "talk". Its root, మాట, also means
"a promise", as in giving your word.

- **Dictate:** hold a key anywhere, speak, and the words land where your cursor is.
- **Meet** (0.2): record a meeting with a consent note first, get a live transcript with speakers.
- **Understand** (0.3): summaries, action items, and "Ask your meetings" with answers that quote the moment.

Everything runs on your computer by default. Cloud AI (Claude, OpenAI, Gemini and others) is
optional and uses your own key.

## Status

Test builds for Mac (Apple silicon) and Windows. Working now:

- **Dictation:** hold (or tap) your shortcut in any app, speak, and the words are pasted where
  your cursor is. Terminals get the text typed instead, password fields are never typed into, and
  if a paste fails the text stays on your clipboard. A menu-bar icon shows when it's listening.
- **Meetings:** a consent note first, then your microphone and the meeting's audio (the other
  people, as your computer plays them) are recorded and transcribed live. When you stop, the echo
  of other voices is removed from your microphone, speakers are told apart (with a speaker model
  from Models) and the meeting is saved. You choose whether to keep the recording for playback.
  Meeting audio needs macOS 14.6 or later on a Mac; on Windows it uses WASAPI loopback.
- **Library:** every meeting, dictation and import, searchable; rename speakers, play a meeting
  back from any line, and export to Markdown, text, SRT or PDF.
- **Import:** bring in audio or video (MP3, M4A, WAV, MP4, MOV and more) to transcribe it, or
  transcripts and notes (TXT, Markdown, SRT, VTT).
- **Models:** every model from Handy and Meetily, downloads checked against their SHA-256, and
  your own GGUF speech models.

Coming next: the floating listening pill, sounds, open at login, then summaries and "Ask your
meetings" (0.3). See [docs/plan.md](docs/plan.md).

## Build it

You need [Rust](https://rustup.rs), Node 22, [CMake](https://cmake.org) (transcribe.cpp is
compiled from source) and, on Linux, Tauri's [system libraries](https://v2.tauri.app/start/prerequisites/)
plus `libpulse-dev` and `libasound2-dev` for the microphone.

```
npm ci
npm run tauri dev      # run it
npm run tauri build    # make an installer
cargo test -p maatalu-core
```

To check the speech engine end to end, point it at a model and a recording:

```
MAATALU_TEST_MODEL=whisper-tiny.en-Q8_0.gguf MAATALU_TEST_AUDIO=hello.mp3 cargo test -p maatalu engine_tests -- --nocapture
```

## Layout

| Folder | What's in it |
|---|---|
| `crates/maatalu-core` | The logic, tested without the interface: model catalogue and recommendations, shortcuts, paste rules, clean-up, settings, history, the Library and transcript formats, audio splitting, and meetings (live pieces, echo removal, speaker labels) |
| `src-tauri` | The app: microphone (`recorder.rs`), meetings (`meeting.rs`), speech engine and speaker labels (`speech.rs`), pasting (`paster.rs`), file import (`importer.rs`), menu-bar icon, model downloads, and the commands the interface calls |
| `src` | The interface (React) |
| `tools` | `build_catalog.py`, which builds the model catalogue from Handy's and Meetily's lists |

## Licence

MIT. Built on ideas and MIT-licensed work from Handy and Meetily; see [NOTICE.md](NOTICE.md).

# Maatalu

Dictation and meeting notes that stay on your computer, for Mac and Windows. A Zabriskie Labs app.

**Maatalu** (మాటలు, said "MAA-tuh-loo") is Telugu for "words" or "talk". Its root, మాట, also means
"a promise", as in giving your word.

- **Dictate:** hold a key anywhere, speak, and the words land where your cursor is.
- **Meet:** record a meeting with a consent note first, get a live transcript with speakers.
- **Understand:** summaries, decisions and action items, and "Ask" with answers that point to the moment.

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
- **Summaries:** one click turns a note into an overview, key points, decisions and action items
  (with owners), each linked to the moment it came from. Long meetings are summarised in parts,
  then merged. Summaries are included when you export to Markdown.
- **Your notes and files:** type your own notes on any meeting or note, and add files to it (an
  agenda, slides, someone else's notes). Text, Markdown, CSV and subtitle files are read and used by
  summaries and Ask; other files are kept with the note and open in their usual app.
- **Ask:** ask a question of the whole Library or one note. Maatalu finds the best-matching
  passages itself (offline), by keywords and, on a Mac, by meaning (Apple's on-device sentence
  embeddings, so "how much money is left" finds "the budget is down to 40k"). The AI answers only
  from those passages and shows the sources; click one to jump to that moment. With no AI engine
  set up, Ask shows the matching moments.
- **Updates:** once a day Maatalu asks GitHub whether a newer version is out and offers the
  download. Nothing else is sent; turn it off in Settings → About.
- **AI engines** (Settings → Models and AI): Apple Intelligence on the Mac (macOS 26, nothing
  leaves the computer), a local model server such as Ollama or LM Studio (nothing leaves the
  computer), or Claude, OpenAI or Gemini with your own API key, kept in the Keychain or Windows
  Credential Manager. Cloud engines receive only the transcript text being summarised or the
  passages a question is answered from, never recordings.
- **Models:** over 100 speech, speaker and summary models, downloads checked against their
  SHA-256, and your own GGUF speech models.

Coming next: the floating listening pill, sounds, open at login, and summary models that run
inside Maatalu itself. See [docs/plan.md](docs/plan.md).

## Build it

You need [Rust](https://rustup.rs), Node 22, [CMake](https://cmake.org) (transcribe.cpp is
compiled from source) and, on Linux, Tauri's [system libraries](https://v2.tauri.app/start/prerequisites/)
plus `libpulse-dev` and `libasound2-dev` for the microphone.

On a Mac, build the Apple Intelligence helper once first (it needs Xcode 26):

```
scripts/apple-ai.sh
```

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

To check summaries and Ask end to end, point them at a local model server (Ollama, LM Studio or
llama.cpp) and a model it has:

```
MAATALU_TEST_LLM_URL=http://localhost:11434/v1 MAATALU_TEST_LLM_MODEL=llama3.2 cargo test -p maatalu summarizes_and_answers -- --nocapture
```

## Layout

| Folder | What's in it |
|---|---|
| `crates/maatalu-core` | The logic, tested without the interface: model catalogue and recommendations, shortcuts, paste rules, clean-up, settings, history, the Library and transcript formats, audio splitting, meetings (live pieces, echo removal, speaker labels), Library search by keywords and meaning (`ask.rs`), version checks (`update.rs`) and the summary and Ask prompts (`assist.rs`) |
| `src-tauri` | The app: microphone (`recorder.rs`), meetings (`meeting.rs`), speech engine and speaker labels (`speech.rs`), pasting (`paster.rs`), file import (`importer.rs`), AI engines and keys (`ai.rs`), menu-bar icon, model downloads, and the commands the interface calls |
| `apple-ai` | A small Swift helper that lets Maatalu use Apple Intelligence on the Mac |
| `src` | The interface (React) |
| `tools` | `build_catalog.py`, which builds the model catalogue |

## Licence

MIT. Open-source libraries and data Maatalu includes are listed with their licences in
[NOTICE.md](NOTICE.md).

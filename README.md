<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" alt="" width="112">
</p>

<h1 align="center">Maatalu</h1>

<p align="center"><b>Dictation and meeting notes that never leave your Mac.</b><br>
Free, open source, no account, no ads. A <a href="https://zabriskielabs.com">Zabriskie Labs</a> app.</p>

<p align="center">
  <a href="https://github.com/zabriskieone/maatalu/releases/latest"><b>Download for Mac (Apple silicon)</b></a>
  &nbsp;·&nbsp; <a href="#whats-in-034">What's new</a>
  &nbsp;·&nbsp; <a href="#privacy">Privacy</a>
  &nbsp;·&nbsp; <a href="#build-it">Build it</a>
</p>

<p align="center">
  <a href="https://github.com/zabriskieone/maatalu/actions/workflows/ci.yml"><img src="https://github.com/zabriskieone/maatalu/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/zabriskieone/maatalu/releases/latest"><img src="https://img.shields.io/github/v/release/zabriskieone/maatalu?label=latest" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/macOS-13%2B%20·%20Apple%20silicon-c8102e" alt="macOS 13 or later, Apple silicon">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-MIT-555" alt="MIT licence"></a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/dictate-dark.webp">
  <img src="docs/images/dictate-light.webp" alt="Maatalu's Dictate screen">
</picture>

**Maatalu** (మాటలు, said "MAA-tuh-loo") is Telugu for "words" or "talk". Its root, మాట, also means
"a promise", as in giving your word: what you say here stays yours.

- **Dictate anywhere.** Hold a key in any app, speak, and the words land where your cursor is.
- **Record meetings.** A consent note first, then a live transcript with speakers told apart.
- **Understand them.** Summaries, decisions and action items, and *Ask* with answers that point to
  the exact moment.

Speech is turned into text on your Mac by open models you choose (Parakeet, Whisper and more).
Cloud AI (Claude, OpenAI, Gemini) is optional and uses your own key.

## Install

1. Download `Maatalu_<version>_apple-silicon.dmg` from the
   [latest release](https://github.com/zabriskieone/maatalu/releases/latest).
2. Open it and drag **Maatalu** into **Applications**.
3. Open Maatalu from Applications. It's signed and notarised by Apple, so it opens without warnings.
4. Pick a speech model on the first screen (Maatalu recommends one for your Mac) and allow the
   microphone when asked. Dictation also needs **Accessibility** access so it can paste for you.

Needs a Mac with Apple silicon (M1 or later) and macOS 13 or later; recording a meeting's audio needs macOS 14.6.
Maatalu checks for new versions once a day and shows what's new after each update.
A Windows version is planned.

## What's in 0.3.4

*At home in your menu bar.*

- **The listening pill.** A small pill floats at the bottom of your screen while Maatalu listens and
  writes, with a live level so you know it hears you. It never takes focus, so your words land where
  you were typing.
- **Open at login, quietly.** Maatalu can start when you log in and wait in the menu bar. Closing the
  window keeps it running; quit from the menu-bar icon or with ⌘Q.
- **Your Dock, your choice.** Keep Maatalu in the Dock, or let its icon appear only while the window
  is open. You can hide the menu-bar icon too.
- **A soft tick** when listening starts and stops (Settings → Dictation).
- **What's new after updating**, and every version's notes in Settings → About.
- Only one Maatalu runs at a time.

Earlier releases: [all release notes](docs/release-notes) · [releases](https://github.com/zabriskieone/maatalu/releases).

## A closer look

<table>
<tr>
<td width="50%">

**Meetings, live.** Your microphone and the meeting's audio, transcribed as people talk.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/meeting-dark.webp">
  <img src="docs/images/meeting-light.webp" alt="A meeting being recorded">
</picture>

</td>
<td width="50%">

**Your notes and files.** Add an agenda or a spreadsheet; summaries and Ask read them too.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/notes-dark.webp">
  <img src="docs/images/notes-light.webp" alt="A meeting with notes and attached files">
</picture>

</td>
</tr>
<tr>
<td>

**Ask your meetings.** Answers come only from your own notes, with sources you can click.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/ask-dark.webp">
  <img src="docs/images/ask-light.webp" alt="An answer with numbered sources">
</picture>

</td>
<td>

**Choose your models.** Over 100 speech, speaker and summary models, or bring your own.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/models-dark.webp">
  <img src="docs/images/models-light.webp" alt="The Models screen">
</picture>

</td>
</tr>
</table>

## Everything it does

- **Dictation:** hold (or tap) your shortcut in any app, speak, and the words are pasted where your
  cursor is. Terminals get the text typed instead, password fields are never typed into, and if a
  paste fails the text stays on your clipboard.
- **Meetings:** your microphone and the meeting's audio (the other people, as your Mac plays them)
  are recorded and transcribed live. A built-in speech detector (Silero VAD) sends only the moments
  with speech to the model, so silence and room noise don't become words. In a call, voices much
  quieter than yours (people near you) are left out of your side; when you stop, the echo of the
  call is removed from your microphone, speakers are told apart and the meeting is saved. You
  choose whether to keep the recording for playback.
- **Library:** every meeting, dictation and import, searchable. Rename speakers in place, play a meeting back
  from any line, and export to Markdown, text, SRT or PDF.
- **Import:** audio or video (MP3, M4A, WAV, MP4, MOV and more) to transcribe, or transcripts and
  notes (TXT, Markdown, SRT, VTT).
- **Summaries:** an overview, key points, decisions and action items (with owners), each linked to
  the moment it came from. Long meetings are summarised in parts, then merged.
- **Your notes and files:** type your own notes on any meeting and attach files. Text, Markdown, CSV
  and subtitle files are read and used by summaries and Ask; other files open in their usual app.
- **Ask:** a question of the whole Library or one note. Maatalu finds the best passages itself, by
  keywords and by meaning (Apple's on-device sentence embeddings), and the AI answers only from them.
  With no AI engine set up, Ask shows the matching moments.
- **AI engines:** Apple Intelligence (macOS 26), a local model server such as Ollama or LM Studio, or
  Claude, OpenAI or Gemini with your own key, kept in the Keychain.
- **Models:** downloads checked against their SHA-256, and your own GGUF speech models.

## Privacy

- Your recordings, transcripts, notes and files stay in Maatalu's folder on your Mac. There's no
  account and no analytics.
- Speech-to-text always runs on your Mac.
- If you choose a cloud AI engine, it receives only the text being summarised or the passages a
  question is answered from, never recordings.
- Maatalu goes online only to download models you pick, to reach the AI engine you set up, and once a
  day to ask GitHub whether a new version is out (turn it off in Settings → About).
- Recording a meeting? Maatalu shows a consent note first. Laws differ by place; check that everyone
  is happy to be recorded.

Plans and what comes next: [docs/plan.md](docs/plan.md).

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
| `crates/maatalu-core` | The logic, tested without the interface: model catalogue and recommendations, shortcuts, paste rules, clean-up, settings, history, the Library and transcript formats, audio splitting, speech detection and nearby-voice filtering (`voice.rs`), meetings (live pieces, echo removal, speaker labels), Library search by keywords and meaning (`ask.rs`), version checks (`update.rs`) and the summary and Ask prompts (`assist.rs`) |
| `src-tauri` | The app: microphone (`recorder.rs`), meetings (`meeting.rs`), speech engine and speaker labels (`speech.rs`), pasting (`paster.rs`), file import (`importer.rs`), AI engines and keys (`ai.rs`), menu-bar icon, model downloads, and the commands the interface calls |
| `apple-ai` | A small Swift helper that lets Maatalu use Apple Intelligence on the Mac |
| `src` | The interface (React) |
| `tools` | `build_catalog.py`, which builds the model catalogue |

## Licence

MIT. Open-source libraries and data Maatalu includes are listed with their licences in
[NOTICE.md](NOTICE.md).

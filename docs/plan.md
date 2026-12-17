# Maatalu: plan for 0.1 to 0.3

**Draft 1, 16 December 2026.** Items marked **Decided** come from the owner. Everything else is a
recommendation waiting for a decision (listed at the end). Mockup:
[Maatalu app mockup](https://claude.ai/artifact/6j4ipNCdoAR7etAzPfivLa).

## What Maatalu is

One app with two modes, for Mac and Windows, with everything on your computer:

- **Dictate:** hold a key anywhere, speak, and the words land where your cursor is.
- **Meet:** record a meeting (your microphone and the other people's audio), get a live transcript,
  a summary and action items, then ask questions of every meeting you've had.

## What it does better

| Common problem with dictation and meeting apps | What Maatalu does instead |
|---|---|
| Pasting the result is unreliable | A **paste engine** with three methods: paste and restore your clipboard (default), type the text out (for apps that block paste), or copy only. Maatalu remembers which works for each app, and if a paste fails it says so and leaves the text on the clipboard |
| Hotkey options are confusing | A **shortcut setup that tests the key live**, warns about conflicts with other apps, and shows hold-to-talk and tap-to-toggle side by side. It explains up front that fn/Globe only works on Apple keyboards (a hardware limit) |
| Cluttered interfaces | A calm, clear interface in one typeface (Inter), with Sindoor red only where it matters: recording, the waveform, the one main button |
| Slow or inaccurate transcription | **Parakeet V3** by default (fast on the CPU, picks the language itself), Whisper large-v3-turbo as the accuracy option, and a model manager that recommends the right model for the machine and shows each download's size |
| Weak AI summaries | Summary templates (meeting, 1:1, interview, lecture), action items with owners, every summary line linked to the moment it was said, and a choice of AI engine (below) |

## Features by release

| Release | What's in it |
|---|---|
| **0.1 Dictate** | Menu-bar (Mac) and tray (Windows) app, dictation pill, paste engine, shortcut setup, model manager (Parakeet V3, Whisper), history of dictations, custom words (names, jargon), welcome |
| **0.2 Meet** | Record microphone + system audio, live transcript, speakers told apart, consent note before every recording (**Decided**), meeting library, export to Markdown and PDF |
| **0.3 Understand** | Summaries and action items, "Ask your meetings" chat with answers that quote the moment, adding your own notes and files to a meeting |

## AI engines

**Decided:** everything on the computer by default, with the user's own keys optional.

| Engine | Where | Notes |
|---|---|---|
| Apple Intelligence | Mac only, newer Macs | Free, private, nothing to download (as in EarningsPulse 0.9) |
| A local model | Mac and Windows | Downloaded once in the model manager; runs with llama.cpp |
| Claude, OpenAI, Gemini | Both | The user's own key, kept in the Mac Keychain or Windows Credential Manager. The transcript is sent only when the user picks this engine |

Ask your meetings: keyword search plus local embeddings, so questions find meetings by meaning;
answers cite the meeting and time (or "Your notes" / the file name for added notes and files).

**Built in 0.3.3:** keyword ranking is BM25 over passages in memory rather than SQLite FTS5: it ranks
the same way, and a personal Library is small enough that an index file adds nothing. Meaning comes
from Apple's NaturalLanguage sentence embeddings on the Mac (built into macOS, no download, no
Apple Intelligence needed), cached per passage in `meaning.bin`. On Windows, and for languages Apple
has no sentence model for, Ask uses keywords only.

## How it is built (recommended)

| Choice | Recommendation | Why |
|---|---|---|
| App framework | **Tauri 2, a Rust core and a web interface**, like EarningsPulse | One codebase for Mac and Windows; small downloads; the studio already ships a Tauri app |
| Speech | Parakeet V3 and Whisper through `transcribe-cpp`, Metal on Mac, Vulkan on Windows | Proven, fast engines that run fully offline |
| Voice detection | Silero VAD | Skips silence |
| Meeting audio | Mac: Core Audio process taps; Windows: WASAPI loopback | System audio without a virtual audio driver (Mac support for taps to be verified on the minimum macOS chosen) |
| Storage | SQLite on the computer; audio kept only if the user chooses | Private and searchable |
| Code | **Public repo** (**Decided**), MIT licence like its sources | |
| Downloads | zabriskielabs.com, signed on both platforms | Same route as RidgeGlow |

## Costs

| Item | Cost |
|---|---|
| Mac signing | Already covered by the Apple Developer account |
| Windows signing | Needed so Windows doesn't warn on install. Microsoft's Artifact (Trusted) Signing has a low monthly plan (about $10 a month; price to confirm before choosing) |
| Hosting, AI | $0: downloads from R2's free tier; AI runs locally or on the user's own key |

## Decisions for the owner

1. Framework: Tauri 2 (recommended) or separate native apps for Mac and Windows.
2. Release order: Dictate first (recommended, smaller and useful at once) or Meet first.
3. Mac support: Apple silicon only (recommended) or Intel too.
4. Windows signing: pay for signing (recommended once Windows testers exist) or ship unsigned betas first.

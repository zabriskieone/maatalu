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

0.1 is being built. This first version has the app, its screens, the dictation shortcut (with
checks for conflicts), every model from Handy and Meetily with downloads, clean-up, settings and
history. Speech to text and pasting come next. See [docs/plan.md](docs/plan.md).

## Build it

You need [Rust](https://rustup.rs), Node 22 and, on Linux, Tauri's [system libraries](https://v2.tauri.app/start/prerequisites/).

```
npm ci
npm run tauri dev      # run it
npm run tauri build    # make an installer
cargo test -p maatalu-core
```

## Layout

| Folder | What's in it |
|---|---|
| `crates/maatalu-core` | The logic, tested without the interface: model catalogue and recommendations, shortcuts, pasting, clean-up, settings, history |
| `src-tauri` | The app: window, dictation shortcut, model downloads, and the commands the interface calls |
| `src` | The interface (React) |
| `tools` | `build_catalog.py`, which builds the model catalogue from Handy's and Meetily's lists |

## Licence

MIT. Built on ideas and MIT-licensed work from Handy and Meetily; see [NOTICE.md](NOTICE.md).

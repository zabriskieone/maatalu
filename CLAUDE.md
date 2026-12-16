# Working on Maatalu

- Plain, friendly English in everything people read: the app, docs, commit messages. No jargon.
- Logic goes in `crates/maatalu-core` with tests; `src-tauri` only connects it to the system.
- Everything stays on the person's computer unless they choose a cloud AI with their own key.
- Before every recording, the consent note is shown. Never skip it.
- Keep `NOTICE.md` up to date when adding open-source code or data.
- Don't name other apps in the app, docs or code comments.
- Design: Sindoor red `#D7263D`, the waveform M icon, light and dark themes (see the mockup in the design book).
- Run `cargo test -p maatalu-core` and `npm run build` before pushing.

# Credits

Maatalu learns from two open-source apps and reuses parts of their work, with thanks. Both are
MIT-licensed.

| Project | What Maatalu uses | Licence |
|---|---|---|
| [Handy](https://github.com/cjpais/handy) by CJ Pais | Its model catalogue ([@handy-computer/models](https://github.com/handy-computer/models) 0.5.0, copied in `tools/handy-catalog.json`) and its approach to on-device dictation | MIT, © 2025 CJ Pais |
| [Meetily](https://github.com/Zackriya-Solutions/meetily) by Zackriya Solutions | Its lists of compressed Whisper, Parakeet ONNX and built-in summary models, and its approach to private meeting notes | MIT, © 2024 Zackriya Solutions |

Each speech and language model keeps its own licence, shown on the Models screen and in
`crates/maatalu-core/data/models.json`. Models are downloaded from Hugging Face when you choose them;
none are bundled with the app.

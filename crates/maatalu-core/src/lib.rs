//! Maatalu's logic, kept free of the user interface and the operating system so it can be
//! tested anywhere: the model catalogue and recommendations, dictation shortcuts, how text is
//! pasted into each app, transcript clean-up, settings, dictation history, the Library of notes,
//! searching it, and the prompts behind summaries and Ask.

pub mod ask;
pub mod assist;
pub mod audio;
pub mod catalog;
pub mod cleanup;
pub mod history;
pub mod library;
pub mod meeting;
pub mod paste;
pub mod settings;
pub mod shortcut;
pub mod update;
pub mod voice;

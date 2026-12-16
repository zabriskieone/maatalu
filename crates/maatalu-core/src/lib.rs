//! Maatalu's logic, kept free of the user interface and the operating system so it can be
//! tested anywhere: the model catalogue and recommendations, dictation shortcuts, how text is
//! pasted into each app, transcript clean-up, settings, dictation history and the Library of notes.

pub mod audio;
pub mod catalog;
pub mod cleanup;
pub mod history;
pub mod library;
pub mod meeting;
pub mod paste;
pub mod settings;
pub mod shortcut;

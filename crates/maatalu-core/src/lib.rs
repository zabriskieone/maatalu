//! Maatalu's logic, kept free of the user interface and the operating system so it can be
//! tested anywhere: the model catalogue and recommendations, dictation shortcuts, how text is
//! pasted into each app, transcript clean-up, settings, and dictation history.

pub mod catalog;
pub mod cleanup;
pub mod history;
pub mod paste;
pub mod settings;
pub mod shortcut;

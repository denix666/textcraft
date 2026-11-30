//! Headless document and editing operations for TextCraft.

pub mod command;
pub mod document;
pub mod engine;
pub mod error;

pub use command::{CommandHistory, EditorCommand};
pub use document::{Document, DocumentStats};
pub use error::{EditorError, Result};
pub use ropey::Rope as TextRope;

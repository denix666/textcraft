use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use ropey::Rope;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum EditorCommand {
    SetText {
        new_text: String,
    },
    /// Position is a Unicode scalar index, never a UTF-8 byte offset.
    InsertText {
        position: usize,
        text: String,
    },
    /// Start and end are Unicode scalar indices.
    ReplaceRange {
        start: usize,
        end: usize,
        text: String,
    },
    ReplaceAll {
        find: String,
        replace: String,
    },
    Clear,
}

/// Minimal contiguous edit using Unicode scalar positions.
#[derive(Debug)]
pub(crate) struct TextChange {
    pub start: usize,
    pub removed: String,
    pub inserted: String,
    pub removed_chars: usize,
    pub inserted_chars: usize,
}

impl TextChange {
    pub fn new(start: usize, removed: String, inserted: String) -> Self {
        Self {
            start,
            removed_chars: removed.chars().count(),
            inserted_chars: inserted.chars().count(),
            removed,
            inserted,
        }
    }

    pub fn between(before: &Rope, after: &str) -> Self {
        let start = before
            .chars()
            .zip(after.chars())
            .take_while(|(a, b)| a == b)
            .count();
        let after_chars = after.chars().count();
        let mut previous = before.chars_at(before.len_chars());
        let suffix = after
            .chars()
            .rev()
            .take(before.len_chars().min(after_chars) - start)
            .take_while(|character| previous.prev() == Some(*character))
            .count();
        let byte_start = after
            .char_indices()
            .nth(start)
            .map_or(after.len(), |(byte, _)| byte);
        let byte_end = after
            .char_indices()
            .nth(after_chars - suffix)
            .map_or(after.len(), |(byte, _)| byte);
        Self::new(
            start,
            before.slice(start..before.len_chars() - suffix).to_string(),
            after[byte_start..byte_end].to_owned(),
        )
    }
}

/// Owned by a document so histories cannot be mixed between documents.
#[derive(Debug, Default)]
pub struct CommandHistory {
    undo_stack: VecDeque<TextChange>,
    redo_stack: Vec<TextChange>,
}

impl CommandHistory {
    pub const LIMIT: usize = 100;

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    pub(crate) fn record(&mut self, change: TextChange) {
        self.redo_stack.clear();
        self.undo_stack.push_back(change);
        if self.undo_stack.len() > Self::LIMIT {
            self.undo_stack.pop_front();
        }
    }

    pub(crate) fn pop_undo(&mut self) -> Option<TextChange> {
        self.undo_stack.pop_back()
    }
    pub(crate) fn pop_redo(&mut self) -> Option<TextChange> {
        self.redo_stack.pop()
    }
    pub(crate) fn push_undo(&mut self, change: TextChange) {
        self.undo_stack.push_back(change);
    }
    pub(crate) fn push_redo(&mut self, change: TextChange) {
        self.redo_stack.push(change);
    }
}

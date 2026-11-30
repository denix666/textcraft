use std::{
    fs,
    io::{BufReader, BufWriter, Write},
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

use ropey::Rope;
use serde::Serialize;

use crate::{CommandHistory, EditorCommand, EditorError, Result, command::TextChange};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct DocumentStats {
    pub characters: usize,
    pub words: usize,
    pub lines: usize,
}

#[derive(Debug)]
pub struct Document {
    content: Rope,
    flat_content: OnceLock<String>,
    file_path: Option<PathBuf>,
    is_dirty: bool,
    saved_content: Rope,
    history: CommandHistory,
    stats: DocumentStats,
    identity: u64,
    revision: u64,
    last_change: Option<EditDelta>,
}

#[derive(Clone, Copy, Debug)]
pub struct EditDelta {
    pub start: usize,
    pub removed: usize,
    pub inserted: usize,
}

fn word_count(characters: impl Iterator<Item = char>) -> usize {
    characters
        .fold((0, false), |(words, inside), character| {
            let next = !character.is_whitespace();
            (words + usize::from(next && !inside), next)
        })
        .0
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    pub fn new() -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        Self {
            content: Rope::new(),
            flat_content: OnceLock::new(),
            file_path: None,
            is_dirty: false,
            saved_content: Rope::new(),
            history: CommandHistory::default(),
            stats: DocumentStats {
                lines: 1,
                ..DocumentStats::default()
            },
            identity: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            revision: 0,
            last_change: None,
        }
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let content = fs::File::open(path)
            .and_then(|file| Rope::from_reader(BufReader::new(file)))
            .map_err(|source| EditorError::Io {
                path: path.to_owned(),
                source,
            })?;
        let mut document = Self {
            saved_content: content.clone(),
            content,
            file_path: Some(path.to_owned()),
            ..Self::new()
        };
        document.refresh();
        Ok(document)
    }

    pub fn content(&self) -> &str {
        self.flat_content.get_or_init(|| self.content.to_string())
    }

    /// Indexed, non-contiguous text access without flattening the document.
    pub fn text(&self) -> &Rope {
        &self.content
    }
    pub fn identity(&self) -> u64 {
        self.identity
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn last_change(&self) -> Option<EditDelta> {
        self.last_change
    }

    pub fn line_column(&self, position: usize) -> (usize, usize) {
        let position = position.min(self.content.len_chars());
        let line = self.content.char_to_line(position);
        (line + 1, position - self.content.line_to_char(line) + 1)
    }

    pub fn file_path(&self) -> Option<&Path> {
        self.file_path.as_deref()
    }

    pub fn is_dirty(&self) -> bool {
        self.is_dirty
    }

    pub fn history(&self) -> &CommandHistory {
        &self.history
    }

    pub fn stats(&self) -> DocumentStats {
        self.stats
    }

    /// Returns false for a command that leaves the content unchanged.
    pub fn execute(&mut self, command: EditorCommand) -> Result<bool> {
        let change = match command {
            EditorCommand::SetText { new_text } => TextChange::between(&self.content, &new_text),
            EditorCommand::ReplaceAll { find, replace } => {
                if find.is_empty() {
                    return Err(EditorError::EmptySearch);
                }
                let next = self.content().replace(&find, &replace);
                TextChange::between(&self.content, &next)
            }
            EditorCommand::InsertText { position, text } => {
                if position > self.content.len_chars() {
                    return Err(EditorError::InvalidPosition {
                        position,
                        length: self.content.len_chars(),
                    });
                }
                TextChange::new(position, String::new(), text)
            }
            EditorCommand::ReplaceRange { start, end, text } => {
                self.validate_range(start..end)?;
                TextChange::new(start, self.content.slice(start..end).to_string(), text)
            }
            EditorCommand::Clear => TextChange::new(0, self.content.to_string(), String::new()),
        };
        if change.removed == change.inserted {
            return Ok(false);
        }
        self.apply_edit(
            change.start,
            change.removed_chars,
            &change.inserted,
            change.inserted_chars,
        );
        self.history.record(change);
        Ok(true)
    }

    pub fn undo(&mut self) -> bool {
        let Some(change) = self.history.pop_undo() else {
            return false;
        };
        self.apply_edit(
            change.start,
            change.inserted_chars,
            &change.removed,
            change.removed_chars,
        );
        self.history.push_redo(change);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(change) = self.history.pop_redo() else {
            return false;
        };
        self.apply_edit(
            change.start,
            change.removed_chars,
            &change.inserted,
            change.inserted_chars,
        );
        self.history.push_undo(change);
        true
    }

    pub fn save(&mut self) -> Result<()> {
        let path = self.file_path.clone().ok_or(EditorError::MissingPath)?;
        self.save_as(path)
    }

    /// Replaces files atomically and follows existing symlinks to their targets.
    pub fn save_as(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        self.write_atomic(path).map_err(|source| EditorError::Io {
            path: path.to_owned(),
            source,
        })?;
        self.file_path = Some(path.to_owned());
        self.saved_content = self.content.clone();
        self.is_dirty = false;
        Ok(())
    }

    fn write_atomic(&self, path: &Path) -> std::io::Result<()> {
        let target = if path.try_exists()? {
            fs::canonicalize(path)?
        } else {
            path.to_owned()
        };
        let parent = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        if target.try_exists()? {
            file.as_file()
                .set_permissions(fs::metadata(&target)?.permissions())?;
        }
        {
            let mut writer = BufWriter::with_capacity(256 * 1024, file.as_file_mut());
            self.content.write_to(&mut writer)?;
            writer.flush()?;
        }
        file.as_file().sync_all()?;
        file.persist(target).map_err(|error| error.error)?;
        Ok(())
    }

    fn refresh(&mut self) {
        self.is_dirty = self.content != self.saved_content;
        self.stats = DocumentStats {
            characters: self.content.len_chars(),
            words: word_count(self.content.chars()),
            lines: self.content.len_lines(),
        };
    }

    fn validate_range(&self, range: Range<usize>) -> Result<()> {
        if range.start > range.end || range.end > self.content.len_chars() {
            return Err(EditorError::InvalidRange {
                start: range.start,
                end: range.end,
                length: self.content.len_chars(),
            });
        }
        Ok(())
    }

    fn apply_edit(&mut self, start: usize, removed: usize, inserted: &str, inserted_chars: usize) {
        let left = start.saturating_sub(1);
        let right = (start + removed + 1).min(self.content.len_chars());
        let before = word_count(self.content.slice(left..right).chars());
        self.content.remove(start..start + removed);
        self.content.insert(start, inserted);
        let after = word_count(
            self.content
                .slice(left..right - removed + inserted_chars)
                .chars(),
        );
        self.stats = DocumentStats {
            characters: self.content.len_chars(),
            lines: self.content.len_lines(),
            words: self.stats.words - before + after,
        };
        self.flat_content.take();
        self.is_dirty = self.content.len_bytes() != self.saved_content.len_bytes()
            || (!self.content.is_instance(&self.saved_content)
                && self.content != self.saved_content);
        self.revision = self.revision.wrapping_add(1);
        self.last_change = Some(EditDelta {
            start,
            removed,
            inserted: inserted_chars,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(document: &mut Document, text: &str) {
        document
            .execute(EditorCommand::SetText {
                new_text: text.into(),
            })
            .unwrap();
    }

    #[test]
    fn new_document_is_clean() {
        let document = Document::new();
        assert_eq!(document.content(), "");
        assert!(!document.is_dirty());
        assert!(document.file_path().is_none());
        assert_eq!(
            document.stats(),
            DocumentStats {
                characters: 0,
                words: 0,
                lines: 1
            }
        );
    }

    #[test]
    fn unicode_commands_and_history() {
        let mut document = Document::new();
        set(&mut document, "Привет 🌍");
        document
            .execute(EditorCommand::InsertText {
                position: 6,
                text: ", мир".into(),
            })
            .unwrap();
        assert_eq!(document.content(), "Привет, мир 🌍");
        document
            .execute(EditorCommand::ReplaceAll {
                find: "мир".into(),
                replace: "Rust".into(),
            })
            .unwrap();
        assert_eq!(document.content(), "Привет, Rust 🌍");
        document.execute(EditorCommand::Clear).unwrap();
        assert_eq!(document.content(), "");
        for expected in ["Привет, Rust 🌍", "Привет, мир 🌍", "Привет 🌍", ""]
        {
            assert!(document.undo());
            assert_eq!(document.content(), expected);
        }
        assert!(!document.undo());
        assert!(!document.is_dirty());
        for _ in 0..4 {
            assert!(document.redo());
        }
        assert!(!document.redo());
        assert_eq!(document.content(), "");
    }

    #[test]
    fn statistics_count_unicode_and_trailing_lines() {
        let mut document = Document::new();
        set(&mut document, "Привет мир\nRust 🦀\n");
        assert_eq!(
            document.stats(),
            DocumentStats {
                characters: 18,
                words: 4,
                lines: 3
            }
        );
    }

    #[test]
    fn errors_and_noops_preserve_history() {
        let mut document = Document::new();
        set(&mut document, "я");
        assert!(
            !document
                .execute(EditorCommand::SetText {
                    new_text: "я".into()
                })
                .unwrap()
        );
        assert!(matches!(
            document.execute(EditorCommand::InsertText {
                position: 2,
                text: "!".into()
            }),
            Err(EditorError::InvalidPosition { .. })
        ));
        assert!(matches!(
            document.execute(EditorCommand::ReplaceAll {
                find: "".into(),
                replace: "!".into()
            }),
            Err(EditorError::EmptySearch)
        ));
        assert_eq!(document.history().undo_len(), 1);
        assert!(document.undo());
        assert!(!document.execute(EditorCommand::Clear).unwrap());
        assert!(document.history().can_redo());
        set(&mut document, "new branch");
        assert!(!document.history().can_redo());
    }

    #[test]
    fn history_has_one_hundred_steps() {
        let mut document = Document::new();
        for n in 0..105 {
            set(&mut document, &n.to_string());
        }
        assert_eq!(document.history().undo_len(), CommandHistory::LIMIT);
        for _ in 0..100 {
            assert!(document.undo());
        }
        assert_eq!(document.content(), "4");
        assert!(!document.undo());
        for _ in 0..100 {
            assert!(document.redo());
        }
        assert_eq!(document.content(), "104");
    }

    #[test]
    fn save_open_and_saved_state_undo() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("документ.txt");
        let mut document = Document::new();
        assert!(matches!(document.save(), Err(EditorError::MissingPath)));
        set(&mut document, "Первый\r\n");
        document.save_as(&path).unwrap();
        assert!(!document.is_dirty());
        set(&mut document, "Второй");
        assert!(document.is_dirty());
        assert!(document.undo());
        assert!(!document.is_dirty());
        assert!(document.redo());
        document.save().unwrap();
        assert!(!document.is_dirty());
        assert!(document.undo());
        assert!(document.is_dirty());
        let reopened = Document::open(&path).unwrap();
        assert_eq!(reopened.content(), "Второй");
        assert!(!reopened.history().can_undo());
        assert!(!reopened.is_dirty());
    }

    #[test]
    fn failed_save_preserves_state_and_invalid_utf8_is_rejected() {
        let directory = tempfile::tempdir().unwrap();
        let mut document = Document::new();
        set(&mut document, "unsaved");
        assert!(
            document
                .save_as(directory.path().join("missing/file"))
                .is_err()
        );
        assert!(document.is_dirty());
        assert!(document.file_path().is_none());
        let path = directory.path().join("binary");
        fs::write(&path, [0xff]).unwrap();
        assert!(Document::open(path).is_err());
    }

    #[test]
    fn json_protocol_roundtrip() {
        let json = r#"{"ReplaceAll":{"find":"foo","replace":"bar"}}"#;
        let command: EditorCommand = serde_json::from_str(json).unwrap();
        assert_eq!(serde_json::to_string(&command).unwrap(), json);
        assert!(
            serde_json::from_str::<EditorCommand>(r#"{"InsertText":{"position":-1,"text":"x"}}"#)
                .is_err()
        );
    }

    #[test]
    fn unicode_patch_boundaries() {
        let mut document = Document::new();
        for (before, after) in [
            ("я", "ю"),
            ("а🌍б", "а🦀б"),
            ("аа", "а"),
            ("", "текст"),
            ("a", "ba"),
        ] {
            set(&mut document, before);
            set(&mut document, after);
            assert!(document.undo());
            assert_eq!(document.content(), before);
            assert!(document.redo());
            assert_eq!(document.content(), after);
        }
    }

    #[cfg(unix)]
    #[test]
    fn save_preserves_symlink_and_permissions() {
        use std::os::unix::{fs::PermissionsExt, fs::symlink};
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("target");
        let link = directory.path().join("link");
        fs::write(&target, "old").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
        symlink(&target, &link).unwrap();
        let mut document = Document::open(&link).unwrap();
        set(&mut document, "new");
        document.save().unwrap();
        assert!(link.is_symlink());
        assert_eq!(fs::read_to_string(&target).unwrap(), "new");
        assert_eq!(
            fs::metadata(target).unwrap().permissions().mode() & 0o777,
            0o640
        );
    }
}

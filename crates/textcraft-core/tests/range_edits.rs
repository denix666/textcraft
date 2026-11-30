use serde_json::json;
use textcraft_core::{Document, EditorCommand};

fn byte(text: &str, position: usize) -> usize {
    text.char_indices()
        .nth(position)
        .map_or(text.len(), |(index, _)| index)
}

fn check(document: &Document, expected: &str) {
    assert_eq!(document.content(), expected);
    assert_eq!(document.stats().characters, expected.chars().count());
    assert_eq!(document.stats().words, expected.split_whitespace().count());
    assert_eq!(
        document.stats().lines,
        expected.bytes().filter(|&b| b == b'\n').count() + 1
    );
    for position in [0, expected.chars().count() / 2, expected.chars().count()] {
        let prefix = &expected[..byte(expected, position)];
        assert_eq!(
            document.line_column(position),
            (
                prefix.bytes().filter(|&b| b == b'\n').count() + 1,
                prefix
                    .rsplit('\n')
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .count()
                    + 1
            )
        );
    }
}

#[test]
fn incremental_unicode_edits_and_statistics_match_a_string() {
    let mut document = Document::new();
    let mut expected = String::new();
    let mut seed = 7_u64;
    let mut history = Vec::new();
    for _ in 0..600 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let length = expected.chars().count();
        let start = seed as usize % (length + 1);
        let end = (start + ((seed >> 12) as usize % 5)).min(length);
        let insert =
            ["", "а", "hello", " 🦀 ", "\n", "\r\n", "\t", "бвг", " "][(seed >> 24) as usize % 9];
        let before = expected.clone();
        expected.replace_range(byte(&expected, start)..byte(&expected, end), insert);
        let changed = document
            .execute(EditorCommand::ReplaceRange {
                start,
                end,
                text: insert.into(),
            })
            .unwrap();
        assert_eq!(changed, before != expected);
        if changed {
            history.push(before);
        }
        check(&document, &expected);
    }
    for before in history.iter().rev().take(100) {
        assert!(document.undo());
        check(&document, before);
    }
    for _ in 0..history.len().min(100) {
        assert!(document.redo());
    }
    check(&document, &expected);
}

#[test]
fn range_errors_preserve_content_and_history() {
    let mut document = Document::new();
    document
        .execute(EditorCommand::SetText {
            new_text: "Привет 🌍".into(),
        })
        .unwrap();
    for (start, end) in [(2, 1), (0, 99), (99, 99)] {
        assert!(
            document
                .execute(EditorCommand::ReplaceRange {
                    start,
                    end,
                    text: "x".into()
                })
                .is_err()
        );
        assert_eq!(document.content(), "Привет 🌍");
        assert_eq!(document.history().undo_len(), 1);
    }
}

#[test]
fn large_indexed_range_edits_preserve_untouched_text() {
    let mut document = Document::new();
    document
        .execute(EditorCommand::SetText {
            new_text: "word ".repeat(400_000),
        })
        .unwrap();
    let middle = document.stats().characters / 2;
    document
        .execute(EditorCommand::ReplaceRange {
            start: middle,
            end: middle + 4,
            text: "слово".into(),
        })
        .unwrap();
    assert_eq!(document.text().slice(middle..middle + 5), "слово");
    assert_eq!(document.stats().words, 400_000);
    assert!(document.undo());
    assert_eq!(document.text().slice(middle..middle + 4), "word");
}

#[test]
fn protocol_inspection_of_large_documents_is_bounded_and_indexed() {
    let mut document = Document::new();
    document
        .execute(EditorCommand::SetText {
            new_text: "Привет 🦀 ".repeat(100_000),
        })
        .unwrap();
    let preview =
        textcraft_core::engine::execute(&mut document, "document.inspect", json!({})).unwrap();
    assert_eq!(preview["content_length"], 65536);
    assert_eq!(preview["content_truncated"], true);
    assert!(serde_json::to_vec(&preview).unwrap().len() < 1024 * 1024);
    let range = textcraft_core::engine::execute(
        &mut document,
        "document.inspect",
        json!({"start":500_000,"limit":20}),
    )
    .unwrap();
    assert_eq!(
        range["content"],
        document.text().slice(500_000..500_020).to_string()
    );
    assert!(
        textcraft_core::engine::execute(&mut document, "document.inspect", json!({"limit":65537}))
            .is_err()
    );
}

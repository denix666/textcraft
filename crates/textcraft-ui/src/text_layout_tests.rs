use super::*;
use textcraft_core::EditorCommand;

fn equal(actual: &LayoutIndex, expected: &LayoutIndex) {
    assert_eq!(actual.rows.len(), expected.rows.len());
    for (actual, expected) in actual.rows.iter().zip(&expected.rows) {
        assert_eq!(
            (actual.start, actual.end, actual.next),
            (expected.start, expected.end, expected.next)
        );
        assert!(
            (actual.width - expected.width).abs() < 0.1,
            "{} vs {}",
            actual.width,
            expected.width
        );
    }
}

#[test]
fn incremental_wrap_and_unwrapped_indices_match_full_layout() {
    let context = Context::default();
    let mut output = context.run_ui(egui::RawInput::default(), |ui| {
        let font = FontId::monospace(16.);
        for width in [270., f32::INFINITY] {
            let mut document = Document::new();
            document
                .execute(EditorCommand::SetText {
                    new_text: "word Привет 🦀 abcdefghijklmnopqrstuvwxyz\t ".repeat(250),
                })
                .unwrap();
            let mut index = LayoutIndex::default();
            index.ensure(&document, ui, &font, width);
            let mut seed = 11_u64;
            for round in 0..50 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                let length = document.stats().characters;
                let start = match round % 3 {
                    0 => 0,
                    1 => length / 2,
                    _ => length,
                };
                let end = (start + ((seed >> 16) as usize % 20)).min(length);
                let text = ["x", " два ", "\n", "", "\r\nтест", "long words here "]
                    [(seed >> 24) as usize % 6];
                document
                    .execute(EditorCommand::ReplaceRange {
                        start,
                        end,
                        text: text.into(),
                    })
                    .unwrap();
                index.ensure(&document, ui, &font, width);
                let mut full = LayoutIndex::default();
                full.ensure(&document, ui, &font, width);
                equal(&index, &full);
            }
        }
    });
    output.textures_delta.clear();
}

#[test]
fn wrapped_edits_reflow_locally_and_long_rows_are_tiled() {
    let context = Context::default();
    let mut output = context.run_ui(egui::RawInput::default(), |ui| {
        let mut document = Document::new();
        document
            .execute(EditorCommand::SetText {
                new_text: "one two three four ".repeat(100_000),
            })
            .unwrap();
        let mut index = LayoutIndex::default();
        let font = FontId::monospace(16.);
        index.ensure(&document, ui, &font, 800.);
        document
            .execute(EditorCommand::InsertText {
                position: 4,
                text: "x".into(),
            })
            .unwrap();
        index.ensure(&document, ui, &font, 800.);
        assert!(
            index.scanned_chars < 1000,
            "scanned {}",
            index.scanned_chars
        );
        index.ensure(&document, ui, &font, f32::INFINITY);
        assert_eq!(index.rows.len(), 1);
        let row = &index.rows[0];
        for left in [0., row.width * 0.5, (row.width - 1000.).max(0.)] {
            let (range, _) = row.visible_range(left, left + 1000.);
            assert!(range.len() <= 4096);
        }
        document
            .execute(EditorCommand::InsertText {
                position: document.stats().characters / 2,
                text: "я".into(),
            })
            .unwrap();
        index.ensure(&document, ui, &font, f32::INFINITY);
        assert_eq!(index.scanned_chars, 0);
    });
    output.textures_delta.clear();
}

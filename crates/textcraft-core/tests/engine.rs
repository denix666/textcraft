use serde_json::json;
use textcraft_core::{Document, engine};

#[test]
fn registered_commands_share_document_history() {
    let mut document = Document::new();
    engine::execute(&mut document, "edit.setText", json!({"text":"Привет"})).unwrap();
    engine::execute(
        &mut document,
        "edit.insertText",
        json!({"position":6,"text":" мир"}),
    )
    .unwrap();
    assert_eq!(document.content(), "Привет мир");
    engine::execute(&mut document, "edit.undo", json!({})).unwrap();
    assert_eq!(document.content(), "Привет");
    engine::execute(&mut document, "edit.redo", json!({})).unwrap();
    assert_eq!(
        engine::execute(&mut document, "document.inspect", json!({})).unwrap()["content"],
        "Привет мир"
    );
}

#[test]
fn malformed_parameters_never_mutate_document() {
    let mut document = Document::new();
    engine::execute(&mut document, "edit.setText", json!({"text":"keep"})).unwrap();
    for spec in engine::commands() {
        for params in [json!(null), json!([]), json!({"unexpected":true})] {
            assert!(engine::execute(&mut document, spec.id, params).is_err());
            assert_eq!(document.content(), "keep");
            assert_eq!(document.history().undo_len(), 1);
        }
    }
    for params in [
        json!({"position":-1,"text":"x"}),
        json!({"position":1.5,"text":"x"}),
        json!({"position":1}),
        json!({"position":99,"text":"x"}),
    ] {
        assert!(engine::execute(&mut document, "edit.insertText", params).is_err());
        assert_eq!(document.content(), "keep");
    }
}

#[test]
fn opening_and_new_refuse_unsaved_changes() {
    let mut document = Document::new();
    engine::execute(&mut document, "edit.setText", json!({"text":"keep"})).unwrap();
    assert!(engine::execute(&mut document, "file.new", json!({})).is_err());
    assert!(engine::execute(&mut document, "file.open", json!({"path":"missing"})).is_err());
    assert!(
        engine::execute(
            &mut document,
            "file.open",
            json!({"path":"missing","discard":true})
        )
        .is_err()
    );
    assert_eq!(document.content(), "keep");
    engine::execute(&mut document, "file.new", json!({"discard":true})).unwrap();
    assert_eq!(document.content(), "");
}

#[test]
fn save_is_explicit_and_undo_tracks_saved_content() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("document.txt");
    let mut document = Document::new();
    engine::execute(&mut document, "edit.setText", json!({"text":"first"})).unwrap();
    assert!(!path.exists());
    engine::execute(&mut document, "file.save", json!({"path":path})).unwrap();
    engine::execute(&mut document, "edit.setText", json!({"text":"second"})).unwrap();
    engine::execute(&mut document, "edit.undo", json!({})).unwrap();
    assert!(!document.is_dirty());
    assert_eq!(std::fs::read_to_string(path).unwrap(), "first");
}

use std::time::Instant;

use super::*;

fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn large_app(context: &Context) -> TextCraftApp {
    let mut document = Document::new();
    document
        .execute(EditorCommand::SetText {
            new_text: "word Привет 🦀 line\n".repeat(12_000),
        })
        .unwrap();
    TextCraftApp::with_context(context, document)
}

#[test]
fn large_editor_has_global_selection_navigation_and_shared_history() {
    let context = Context::default();
    let mut app = large_app(&context);
    let original = app.document.content().to_owned();
    frame(&mut app, &context, vec![]);
    assert!(app.edit_buffer.is_empty());
    assert!(app.large_editor.shaped_chars < 20_000);
    frame(
        &mut app,
        &context,
        vec![egui::Event::Text("Начало ".into())],
    );
    assert!(app.document.content().starts_with("Начало word"));
    frame(&mut app, &context, vec![key(Key::Z, Modifiers::COMMAND)]);
    assert_eq!(app.document.content(), original);
    frame(&mut app, &context, vec![key(Key::End, Modifiers::COMMAND)]);
    assert_eq!(app.large_editor.head, app.document.stats().characters);
    frame(
        &mut app,
        &context,
        vec![egui::Event::Paste("конец 🦀".into())],
    );
    assert!(app.document.content().ends_with("конец 🦀"));
    frame(&mut app, &context, vec![key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(app.large_editor.anchor, 0);
    assert_eq!(app.large_editor.head, app.document.stats().characters);
    frame(
        &mut app,
        &context,
        vec![egui::Event::Paste("Заменено целиком".into())],
    );
    assert_eq!(app.document.content(), "Заменено целиком");
    frame(&mut app, &context, vec![key(Key::Z, Modifiers::COMMAND)]);
    assert!(app.document.content().ends_with("конец 🦀"));
}

#[test]
fn large_editor_search_and_ime_keep_unicode_offsets() {
    let context = Context::default();
    let mut app = large_app(&context);
    frame(&mut app, &context, vec![]);
    app.search = "Привет".into();
    app.find_next();
    frame(&mut app, &context, vec![]);
    assert_eq!((app.large_editor.anchor, app.large_editor.head), (5, 11));
    frame(
        &mut app,
        &context,
        vec![egui::Event::Ime(egui::ImeEvent::Preedit {
            text: "こんにちは".into(),
            active_range_chars: None,
        })],
    );
    assert!(app.document.content().starts_with("word Привет"));
    frame(
        &mut app,
        &context,
        vec![egui::Event::Ime(egui::ImeEvent::Commit("мир".into()))],
    );
    assert!(app.document.content().starts_with("word мир 🦀"));
    app.word_wrap = false;
    frame(&mut app, &context, vec![key(Key::End, Modifiers::COMMAND)]);
    assert_eq!(app.large_editor.head, app.document.stats().characters);
    assert!(app.large_editor.shaped_chars < 20_000);
}

#[test]
fn virtual_editor_copy_and_cut_span_the_whole_document() {
    let context = Context::default();
    let mut app = large_app(&context);
    let expected = app.document.content().to_owned();
    frame(&mut app, &context, vec![]);
    frame(&mut app, &context, vec![key(Key::A, Modifiers::COMMAND)]);
    let mut output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100., 760.),
            )),
            events: vec![egui::Event::Copy],
            ..Default::default()
        },
        |ui| app.render(ui),
    );
    output.textures_delta.clear();
    assert!(
        output.platform_output.commands.iter().any(
            |command| matches!(command,egui::OutputCommand::CopyText(text) if *text==expected)
        )
    );
    frame(&mut app, &context, vec![egui::Event::Cut]);
    assert_eq!(app.document.stats().characters, 0);
    frame(&mut app, &context, vec![key(Key::Z, Modifiers::COMMAND)]);
    assert_eq!(app.document.content(), expected);
}

fn frame(app: &mut TextCraftApp, context: &Context, events: Vec<egui::Event>) -> f64 {
    let started = Instant::now();
    let mut output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100., 760.),
            )),
            events,
            ..Default::default()
        },
        |ui| app.render(ui),
    );
    output.textures_delta.clear();
    started.elapsed().as_secs_f64() * 1000.
}

/// Run explicitly with TEXTCRAFT_BENCH_FILE; never writes the source document.
#[test]
#[ignore]
fn performance_large_document() {
    let path =
        std::env::var("TEXTCRAFT_BENCH_FILE").expect("Set TEXTCRAFT_BENCH_FILE to a UTF-8 file");
    let started = Instant::now();
    let document = Document::open(&path).unwrap();
    let open_ms = started.elapsed().as_secs_f64() * 1000.;
    let characters = document.stats().characters;
    let context = Context::default();
    let started = Instant::now();
    let mut app = TextCraftApp::with_context(&context, document);
    let setup_ms = started.elapsed().as_secs_f64() * 1000.;
    let first_frame_ms = frame(&mut app, &context, vec![]);
    let mut idle: Vec<_> = (0..5).map(|_| frame(&mut app, &context, vec![])).collect();
    idle.sort_by(f64::total_cmp);
    let mut edits: Vec<_> = (0..5)
        .map(|_| frame(&mut app, &context, vec![egui::Event::Text("x".into())]))
        .collect();
    edits.sort_by(f64::total_cmp);
    assert_eq!(app.document.stats().characters, characters + 5);
    let peak = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find(|line| line.starts_with("VmHWM:"))
                .map(str::to_owned)
        });
    println!(
        "{}",
        json!({"characters":characters,"open_ms":open_ms,"setup_ms":setup_ms,"first_frame_ms":first_frame_ms,"idle_median_ms":idle[2],"edit_median_ms":edits[2],"peak_memory":peak})
    );
}

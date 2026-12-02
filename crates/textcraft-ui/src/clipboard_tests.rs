use super::*;

fn frame(
    app: &mut TextCraftApp,
    context: &Context,
    events: Vec<egui::Event>,
    action: Option<Action>,
) -> egui::FullOutput {
    let mut output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(760., 600.),
            )),
            events,
            ..Default::default()
        },
        |ui| {
            if let Some(action) = action {
                app.act(action, context);
            }
            app.render(ui);
        },
    );
    output.textures_delta.clear();
    output
}

fn copied(output: &egui::FullOutput, expected: &str) -> bool {
    output
        .platform_output
        .commands
        .iter()
        .any(|command| matches!(command, egui::OutputCommand::CopyText(text) if text == expected))
}

#[test]
fn ribbon_clipboard_requests_preserve_unicode_selection_and_core_history() {
    for large in [false, true] {
        let context = Context::default();
        let text = format!(
            "aПривет 🦀z{}",
            if large {
                " padding".repeat(30_000)
            } else {
                String::new()
            }
        );
        let mut document = Document::new();
        document
            .execute(EditorCommand::SetText {
                new_text: text.clone(),
            })
            .unwrap();
        let mut app = TextCraftApp::with_context(&context, document);
        frame(&mut app, &context, vec![], None);
        app.selection = Some((9, 1));
        frame(&mut app, &context, vec![], None);
        let history = app.document.history().undo_len();

        // Select the Edit tab, then press Copy with an idle frame between clicks.
        for pos in [egui::pos2(150., 17.), egui::pos2(60., 65.)] {
            frame(
                &mut app,
                &context,
                vec![egui::Event::PointerMoved(pos)],
                None,
            );
            for pressed in [true, false] {
                frame(
                    &mut app,
                    &context,
                    vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                    None,
                );
            }
        }
        let output = frame(&mut app, &context, vec![], None);
        assert!(output.viewport_output.values().any(|viewport| {
            viewport
                .commands
                .iter()
                .any(|command| matches!(command, ViewportCommand::RequestCopy))
        }));
        let output = frame(&mut app, &context, vec![egui::Event::Copy], None);
        assert!(
            copied(&output, "Привет 🦀"),
            "ribbon copy failed with large={large}"
        );

        for (action, event) in [
            (Action::Copy, egui::Event::Copy),
            (Action::Cut, egui::Event::Cut),
        ] {
            // Opening a ribbon or focusing another field must not lose the document selection.
            context.memory_mut(|memory| memory.request_focus(egui::Id::unique("other-field")));
            let output = frame(&mut app, &context, vec![], Some(action));
            assert_eq!(
                context.memory(|memory| memory.focused()),
                Some(panels::editor_id())
            );
            assert!(
                output
                    .viewport_output
                    .values()
                    .any(|viewport| viewport.commands.iter().any(|command| {
                        matches!(
                            (action, command),
                            (Action::Copy, ViewportCommand::RequestCopy)
                                | (Action::Cut, ViewportCommand::RequestCut)
                        )
                    }))
            );
            // The native integration delivers the requested event on the following frame.
            let output = frame(&mut app, &context, vec![event], None);
            assert!(copied(&output, "Привет 🦀"));
            if matches!(action, Action::Copy) {
                assert_eq!(app.document.content(), text);
                assert_eq!(app.document.history().undo_len(), history);
            }
        }
        assert!(app.document.content().starts_with("az"));
        assert_eq!(app.document.history().undo_len(), history + 1);

        let output = frame(&mut app, &context, vec![], Some(Action::Paste));
        assert!(output.viewport_output.values().any(|viewport| {
            viewport
                .commands
                .iter()
                .any(|command| matches!(command, ViewportCommand::RequestPaste))
        }));
        frame(
            &mut app,
            &context,
            vec![egui::Event::Paste("Привет 🦀".into())],
            None,
        );
        assert_eq!(app.document.content(), text);
        assert_eq!(app.document.history().undo_len(), history + 2);
        app.act(Action::Undo, &context);
        assert!(app.document.content().starts_with("az"));
        app.act(Action::Undo, &context);
        assert_eq!(app.document.content(), text);
        app.act(Action::Redo, &context);
        assert!(app.document.content().starts_with("az"));
    }
}

#[test]
fn native_clipboard_events_replace_selection_across_editor_modes() {
    for large in [false, true] {
        let context = Context::default();
        let mut document = Document::new();
        document
            .execute(EditorCommand::SetText {
                new_text: if large {
                    "Привет 🦀".repeat(20_000)
                } else {
                    "Привет 🦀".into()
                },
            })
            .unwrap();
        let mut app = TextCraftApp::with_context(&context, document);
        frame(&mut app, &context, vec![], None);
        app.selection = Some((0, app.document.stats().characters));
        frame(&mut app, &context, vec![], None);
        frame(
            &mut app,
            &context,
            vec![egui::Event::Paste("Новый текст 🦀".into())],
            None,
        );
        assert_eq!(app.document.content(), "Новый текст 🦀");
        frame(&mut app, &context, vec![], None);
        // A collapsed selection must not cut text or create another undo entry.
        let history = app.document.history().undo_len();
        frame(&mut app, &context, vec![egui::Event::Cut], None);
        assert_eq!(app.document.content(), "Новый текст 🦀");
        assert_eq!(app.document.history().undo_len(), history);
    }
}

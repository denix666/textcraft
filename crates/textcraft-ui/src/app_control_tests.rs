use super::*;

#[test]
fn home_ribbon_groups_fit_a_normal_desktop_window() {
    let context = Context::default();
    let mut app = TextCraftApp::with_context(&context, Document::new());
    app.set_language(Language::English);
    for _ in 0..2 {
        let mut warm_up = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100., 760.),
                )),
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        warm_up.textures_delta.clear();
    }
    let mut output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100., 760.),
            )),
            ..Default::default()
        },
        |ui| app.render(ui),
    );
    output.textures_delta.clear();
    for label in ["Document", "History", "Editing", "Display"] {
        assert!(
            output.shapes.iter().any(|clipped| {
                if let egui::Shape::Text(text) = &clipped.shape {
                    text.galley.job.text == label && clipped.clip_rect.contains(text.pos)
                } else {
                    false
                }
            }),
            "Ribbon group is outside the visible area: {label}"
        );
    }
}

#[test]
fn ui_configuration_is_validated_before_any_change() {
    let context = Context::default();
    let mut app = TextCraftApp::with_context(&context, Document::new());
    app.set_language(Language::English);
    for params in [
        json!({"language":"xx"}),
        json!({"font_size":9}),
        json!({"font_size":41}),
        json!({"language":"ru","word_wrap":"invalid"}),
        json!({"unexpected":true}),
    ] {
        assert!(
            app.run_ui_command("ui.configure", params, &context)
                .is_err()
        );
        assert_eq!(app.language, Language::English);
        assert_eq!(app.font_size, 16.);
        assert!(app.word_wrap);
    }
    let result = app
        .run_ui_command(
            "ui.configure",
            json!({"language":"ru","appearance":"light","font_size":20,"word_wrap":false}),
            &context,
        )
        .unwrap();
    assert_eq!(result["language"], "ru");
    assert_eq!(app.t("save"), "Сохранить");
    assert!(!app.dark);
    assert!(!app.word_wrap);
}

#[test]
fn agent_close_uses_the_same_unsaved_dialog() {
    let context = Context::default();
    let mut app = TextCraftApp::with_context(&context, Document::new());
    app.run_command("edit.setText", json!({"text":"keep"}))
        .unwrap();
    let result = app.run_ui_command("app.quit", json!({}), &context).unwrap();
    assert_eq!(result["confirmation_required"], true);
    assert!(!app.allow_close);
    assert_eq!(app.document.content(), "keep");
    app.cancel_pending(&context);
    assert!(app.pending.is_none());
}

#[test]
fn every_shell_mode_renders_in_both_languages_and_themes() {
    let context = Context::default();
    let mut app = TextCraftApp::with_context(&context, Document::new());
    for language in [Language::English, Language::Russian] {
        app.set_language(language);
        for dark in [true, false] {
            app.dark = dark;
            theme::apply(&context, dark);
            for tab in [RibbonTab::Home, RibbonTab::View] {
                app.tab = tab;
                let mut output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(600., 480.),
                        )),
                        ..Default::default()
                    },
                    |ui| app.render(ui),
                );
                assert!(!output.shapes.is_empty());
                output.textures_delta.clear();
            }
        }
    }
}

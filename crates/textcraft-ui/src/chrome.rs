//! Compact Craft-style shell: ribbon tabs, document strip and status.

use egui::{
    Align, Button, Context, FontId, Frame, Id, Layout, RichText, Stroke, TextEdit, Ui, vec2,
};
use textcraft_i18n::Language;

use crate::{
    app::{Action, RibbonTab, TextCraftApp},
    icons::{self, Icon},
    theme::{self, Tokens},
};

fn action_button(
    app: &mut TextCraftApp,
    ui: &mut Ui,
    icon: Icon,
    key: &'static str,
    action: Action,
    enabled: bool,
    compact: bool,
) {
    if icons::button(ui, icon, app.t(key), enabled, compact).clicked() {
        app.act(action, &ui.ctx().clone());
    }
}

pub(crate) fn top(app: &mut TextCraftApp, ui: &mut Ui) {
    let tokens = Tokens::get(ui.ctx());
    egui::Panel::top("craft-chrome")
        .resizable(false)
        .frame(Frame::NONE.fill(tokens.window).inner_margin(egui::Margin {
            left: 12,
            right: 12,
            top: 4,
            bottom: 0,
        }))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.menu_button(RichText::new(app.t("file")).color(tokens.accent), |ui| {
                    for (key, shortcut, action) in [
                        ("new", "N", Action::New),
                        ("open", "O", Action::Open),
                        ("save", "S", Action::Save),
                        ("save_as", "Shift+S", Action::SaveAs),
                    ] {
                        let modifier = if cfg!(target_os = "macos") {
                            "Cmd"
                        } else {
                            "Ctrl"
                        };
                        if ui
                            .add(
                                Button::new(app.t(key))
                                    .shortcut_text(format!("{modifier}+{shortcut}")),
                            )
                            .clicked()
                        {
                            app.act(action, &ui.ctx().clone());
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button(app.t("quit")).clicked() {
                        app.act(Action::Quit, &ui.ctx().clone());
                        ui.close();
                    }
                });
                for (tab, key) in [
                    (RibbonTab::Home, "home"),
                    (RibbonTab::Edit, "edit"),
                    (RibbonTab::View, "view"),
                ] {
                    let response = ui.selectable_label(app.tab == tab, app.t(key));
                    if response.clicked() {
                        app.tab = tab;
                    }
                    if app.tab == tab {
                        let rect = response.rect;
                        ui.painter().line_segment(
                            [rect.left_bottom(), rect.right_bottom()],
                            Stroke::new(2., tokens.accent),
                        );
                    }
                }
                ui.menu_button(app.t("help"), |ui| {
                    if ui.button(app.t("about")).clicked() {
                        app.show_about = true;
                        ui.close();
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.weak(RichText::new(app.t("plain_text")).size(11.));
                });
            });
            ui.add_space(5.);
            Frame::NONE
                .fill(tokens.ribbon)
                .corner_radius(6)
                .inner_margin(egui::Margin::symmetric(10, 7))
                .stroke(Stroke::new(1., tokens.border))
                .show(ui, |ui| {
                    egui::ScrollArea::horizontal()
                        .id_salt("ribbon-scroll")
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.;
                                match app.tab {
                                    RibbonTab::Home => {
                                        group(ui, app.t("document"), |ui| {
                                            action_button(
                                                app,
                                                ui,
                                                Icon::New,
                                                "new",
                                                Action::New,
                                                true,
                                                false,
                                            );
                                            action_button(
                                                app,
                                                ui,
                                                Icon::Open,
                                                "open",
                                                Action::Open,
                                                true,
                                                false,
                                            );
                                            action_button(
                                                app,
                                                ui,
                                                Icon::Save,
                                                "save",
                                                Action::Save,
                                                true,
                                                false,
                                            );
                                            action_button(
                                                app,
                                                ui,
                                                Icon::SaveAs,
                                                "save_as",
                                                Action::SaveAs,
                                                true,
                                                false,
                                            );
                                        });
                                        ui.separator();
                                        group(ui, app.t("history"), |ui| {
                                            action_button(
                                                app,
                                                ui,
                                                Icon::Undo,
                                                "undo",
                                                Action::Undo,
                                                app.document.history().can_undo(),
                                                true,
                                            );
                                            action_button(
                                                app,
                                                ui,
                                                Icon::Redo,
                                                "redo",
                                                Action::Redo,
                                                app.document.history().can_redo(),
                                                true,
                                            );
                                        });
                                        ui.separator();
                                        group(ui, app.t("editing"), |ui| {
                                            action_button(
                                                app,
                                                ui,
                                                Icon::Search,
                                                "find",
                                                Action::Find,
                                                true,
                                                false,
                                            );
                                            action_button(
                                                app,
                                                ui,
                                                Icon::Replace,
                                                "replace",
                                                Action::Find,
                                                true,
                                                false,
                                            );
                                        });
                                        ui.separator();
                                        group(ui, app.t("display"), |ui| {
                                            font_controls(app, ui);
                                        });
                                    }
                                    RibbonTab::Edit => {
                                        group(ui, app.t("clipboard"), |ui| {
                                            let modifier = if cfg!(target_os = "macos") {
                                                "Cmd"
                                            } else {
                                                "Ctrl"
                                            };
                                            for (icon, key, shortcut, action) in [
                                                (Icon::Copy, "copy", "C", Action::Copy),
                                                (Icon::Paste, "paste", "V", Action::Paste),
                                                (Icon::Cut, "cut", "X", Action::Cut),
                                            ] {
                                                let response = icons::button(
                                                    ui,
                                                    icon,
                                                    app.t(key),
                                                    true,
                                                    false,
                                                )
                                                .on_hover_text(format!("{modifier}+{shortcut}"));
                                                if response.clicked() {
                                                    app.act(action, &ui.ctx().clone());
                                                }
                                            }
                                        });
                                    }
                                    RibbonTab::View => {
                                        group(ui, app.t("font"), |ui| {
                                            font_controls(app, ui);
                                        });
                                        ui.separator();
                                        group(ui, app.t("settings"), |ui| {
                                            ui.menu_button(app.t("language"), |ui| {
                                                language_menu(app, ui);
                                            });
                                            ui.menu_button(app.t("appearance"), |ui| {
                                                for (dark, key) in
                                                    [(true, "dark"), (false, "light")]
                                                {
                                                    if ui
                                                        .selectable_label(
                                                            app.dark == dark,
                                                            app.t(key),
                                                        )
                                                        .clicked()
                                                    {
                                                        app.dark = dark;
                                                        theme::apply(ui.ctx(), dark);
                                                        ui.close();
                                                    }
                                                }
                                            });
                                        });
                                    }
                                }
                            });
                        });
                });
            ui.add_space(8.);
            ui.horizontal(|ui| {
                let width = (app.filename().chars().count() as f32 * 8. + 76.).clamp(160., 300.);
                let (rect, _) = ui.allocate_exact_size(vec2(width, 30.), egui::Sense::hover());
                ui.painter().rect_filled(
                    rect,
                    egui::CornerRadius {
                        nw: 5,
                        ne: 5,
                        sw: 0,
                        se: 0,
                    },
                    tokens.surface,
                );
                ui.painter().line_segment(
                    [rect.left_top(), rect.right_top()],
                    Stroke::new(2., tokens.accent),
                );
                icons::paint(
                    ui.painter(),
                    egui::Rect::from_center_size(
                        rect.left_center() + vec2(17., 0.),
                        vec2(16., 16.),
                    ),
                    Icon::New,
                    tokens.dim,
                    tokens.accent,
                );
                ui.painter().text(
                    rect.left_center() + vec2(33., 0.),
                    egui::Align2::LEFT_CENTER,
                    app.filename(),
                    FontId::proportional(12.),
                    tokens.text,
                );
                if app.document.is_dirty() {
                    ui.painter().circle_filled(
                        rect.right_center() - vec2(13., 0.),
                        3.,
                        tokens.accent,
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icons::button(ui, Icon::Settings, app.t("settings"), true, true).clicked() {
                        app.tab = RibbonTab::View;
                    }
                    ui.weak(if app.document.is_dirty() {
                        app.t("modified")
                    } else {
                        app.t("saved")
                    });
                });
            });
            if app.show_search {
                search(app, ui);
            }
        });
}

fn group(ui: &mut Ui, label: &str, contents: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        let contents = ui.horizontal(contents);
        ui.add_space(1.);
        let (rect, _) = ui.allocate_exact_size(
            vec2(contents.response.rect.width(), 14.),
            egui::Sense::hover(),
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            FontId::proportional(10.),
            Tokens::get(ui.ctx()).dim,
        );
    });
}

fn font_controls(app: &mut TextCraftApp, ui: &mut Ui) {
    if icons::button(ui, Icon::Minus, app.t("zoom_out"), true, true).clicked() {
        app.zoom(-1.);
    }
    ui.label(format!("{}", app.font_size as u32));
    if icons::button(ui, Icon::Plus, app.t("zoom_in"), true, true).clicked() {
        app.zoom(1.);
    }
    let (rect, _) = ui.allocate_exact_size(vec2(20., 20.), egui::Sense::hover());
    let tokens = Tokens::get(ui.ctx());
    icons::paint(ui.painter(), rect, Icon::Font, tokens.text, tokens.accent);
    ui.menu_button(app.t("font"), |ui| {
        for (monospace, key) in [(true, "monospace"), (false, "proportional")] {
            if ui
                .selectable_label(app.monospace == monospace, app.t(key))
                .clicked()
            {
                app.monospace = monospace;
                ui.close();
            }
        }
    });
    let wrap = icons::button(ui, Icon::Wrap, app.t("word_wrap"), true, true);
    if app.word_wrap {
        ui.painter().line_segment(
            [wrap.rect.left_bottom(), wrap.rect.right_bottom()],
            Stroke::new(2., tokens.accent),
        );
    }
    if wrap.clicked() {
        app.word_wrap = !app.word_wrap;
    }
}

fn language_menu(app: &mut TextCraftApp, ui: &mut Ui) {
    for (language, key) in [
        (Language::Auto, "automatic"),
        (Language::English, "english"),
        (Language::Russian, "russian"),
    ] {
        if ui
            .selectable_label(app.language == language, app.t(key))
            .clicked()
        {
            app.set_language(language);
            ui.close();
        }
    }
}

fn search(app: &mut TextCraftApp, ui: &mut Ui) {
    ui.add_space(8.);
    ui.horizontal_wrapped(|ui| {
        let hint = app.t("search_hint");
        let response = ui.add(
            TextEdit::singleline(&mut app.search)
                .desired_width(190.)
                .hint_text(hint),
        );
        if app.focus_search {
            response.request_focus();
            app.focus_search = false;
        }
        if response.changed() {
            app.last_match = None;
        }
        let enter = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        if ui.button(app.t("next")).clicked() || enter {
            app.find_next();
        }
        let replace_hint = app.t("replace");
        ui.add(
            TextEdit::singleline(&mut app.replacement)
                .desired_width(180.)
                .hint_text(replace_hint),
        );
        if ui
            .add_enabled(!app.search.is_empty(), Button::new(app.t("replace_all")))
            .clicked()
        {
            app.replace_all();
        }
        if icons::button(ui, Icon::Close, app.t("close"), true, true).clicked() {
            app.show_search = false;
            app.focus_editor = true;
        }
    });
    ui.add_space(6.);
}

pub(crate) fn status(app: &TextCraftApp, ui: &mut Ui) {
    let tokens = Tokens::get(ui.ctx());
    egui::Panel::bottom("status")
        .resizable(false)
        .frame(
            Frame::NONE
                .fill(tokens.window)
                .inner_margin(egui::Margin::symmetric(14, 6)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let stats = app.document.stats();
                ui.label(
                    RichText::new(format!(
                        "{} {}   {} {}   {} {}",
                        app.t("lines"),
                        stats.lines,
                        app.t("words"),
                        stats.words,
                        app.t("characters"),
                        stats.characters
                    ))
                    .size(11.)
                    .color(tokens.dim),
                );
                ui.separator();
                ui.add(
                    egui::Label::new(RichText::new(&app.status).size(11.).color(if app.is_error {
                        ui.visuals().error_fg_color
                    } else {
                        tokens.dim
                    }))
                    .truncate(),
                )
                .on_hover_text(&app.status);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new("UTF-8").size(11.).color(tokens.dim));
                    ui.separator();
                    ui.label(
                        RichText::new(format!(
                            "{} {}, {} {}",
                            app.t("line"),
                            app.cursor.0,
                            app.t("column"),
                            app.cursor.1
                        ))
                        .size(11.)
                        .color(tokens.dim),
                    );
                });
            });
        });
}

pub(crate) fn about(app: &mut TextCraftApp, context: &Context) {
    if !app.show_about {
        return;
    }
    let response = egui::Modal::new(Id::unique("about-textcraft")).show(context, |ui| {
        ui.set_max_width(380.);
        ui.heading("TextCraft");
        ui.label(app.translated("about_version", &[("version", env!("CARGO_PKG_VERSION"))]));
        ui.add_space(8.);
        ui.label(app.t("about_body"));
        ui.add_space(12.);
        if ui.button(app.t("close")).clicked() {
            app.show_about = false;
        }
    });
    if response.should_close() {
        app.show_about = false;
    }
}

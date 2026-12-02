use egui::{Align, Context, FontFamily, FontId, Id, TextEdit, Ui};
use textcraft_core::EditorCommand;

use crate::app::TextCraftApp;

pub(crate) use crate::chrome::{about, status, top};

pub(crate) fn editor_id() -> Id {
    Id::unique("document-editor")
}

pub(crate) fn editor(app: &mut TextCraftApp, ui: &mut Ui) {
    egui::CentralPanel::default()
        .frame(
            egui::Frame::central_panel(ui.style())
                .fill(ui.visuals().extreme_bg_color)
                .inner_margin(egui::Margin {
                    left: 24,
                    right: 24,
                    top: 20,
                    bottom: 12,
                }),
        )
        .show(ui, |ui| {
            let font = FontId::new(
                app.font_size,
                if app.monospace {
                    FontFamily::Monospace
                } else {
                    FontFamily::Proportional
                },
            );
            if app.document.text().len_bytes() > crate::large_editor::THRESHOLD {
                crate::large_editor::show(app, ui, font);
                return;
            }
            let height = ui.available_height();
            let scroll = if app.word_wrap {
                egui::ScrollArea::vertical()
            } else {
                egui::ScrollArea::both()
            };
            scroll
                .id_salt("document-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let width = ui.available_width();
                    let rows = ((height / (app.font_size * 1.4)).floor() as usize).max(1);
                    let previous_selection = TextEdit::load_state(ui.ctx(), editor_id())
                        .and_then(|state| state.cursor.char_range());
                    let mut output = TextEdit::multiline(&mut app.edit_buffer)
                        .id(editor_id())
                        .font(font)
                        .frame(egui::Frame::NONE)
                        .desired_width(if app.word_wrap { width } else { f32::INFINITY })
                        .desired_rows(rows)
                        .lock_focus(true)
                        .show(ui);
                    // TextEdit collapses its selection when focus moves to the ribbon.
                    if !output.response.has_focus()
                        && let Some(range) = previous_selection
                    {
                        output.state.cursor.set_char_range(Some(range));
                    }
                    if output.response.changed() {
                        app.execute(EditorCommand::SetText {
                            new_text: app.edit_buffer.clone(),
                        });
                    }
                    if app.focus_editor {
                        output.response.request_focus();
                        app.focus_editor = false;
                    }
                    if let Some((start, end)) = app.selection.take() {
                        output
                            .state
                            .cursor
                            .set_char_range(Some(egui::text::CCursorRange::two(
                                egui::text::CCursor::new(start),
                                egui::text::CCursor::new(end),
                            )));
                        let cursor = output
                            .galley
                            .pos_from_cursor(egui::text::CCursor::new(start));
                        ui.scroll_to_rect(
                            cursor.translate(output.galley_pos.to_vec2()),
                            Some(Align::Center),
                        );
                    }
                    if let Some(range) = output.state.cursor.char_range() {
                        app.cursor = app.document.line_column(range.primary.index.0);
                    }
                    // The core is the only undo authority for the document buffer.
                    output.state.clear_undoer();
                    output.state.store(ui.ctx(), editor_id());
                });
        });
}

pub(crate) fn confirm(app: &mut TextCraftApp, context: &Context) {
    if app.pending.is_none() {
        return;
    }
    let response = egui::Modal::new(Id::unique("unsaved-document")).show(context, |ui| {
        ui.set_min_width(350.0);
        ui.heading(app.t("confirm_title"));
        ui.label(app.translated("confirm_body", &[("file", &app.filename())]));
        if app.is_error {
            ui.colored_label(ui.visuals().error_fg_color, &app.status);
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button(app.t("save")).clicked()
                && app.save(false)
                && let Some(action) = app.pending.take()
            {
                app.perform(action, context);
            }
            if ui.button(app.t("discard")).clicked()
                && let Some(action) = app.pending.take()
            {
                app.perform(action, context);
            }
            if ui.button(app.t("cancel")).clicked() {
                app.cancel_pending(context);
            }
        });
    });
    if response.should_close() {
        app.cancel_pending(context);
    }
}

//! Large-document editor. Selection is global; shaping and painting are viewport-bounded.

use crate::{app::TextCraftApp, panels::editor_id, text_layout::LayoutIndex};
use egui::{
    Align2, Event, FontId, Galley, ImeEvent, Key, Modifiers, Pos2, Rect, Sense, Stroke, Ui, vec2,
};
use std::{ops::Range, sync::Arc, time::Duration};
use textcraft_core::{Document, EditorCommand};

pub(crate) const THRESHOLD: usize = 128 * 1024;

#[derive(Default)]
pub(crate) struct LargeEditor {
    layout: LayoutIndex,
    pub(super) anchor: usize,
    pub(super) head: usize,
    identity: u64,
    revision: u64,
    preferred_x: Option<f32>,
    previous_row: bool,
    reveal: bool,
    preedit: String,
    blink_reset: f64,
    #[cfg(test)]
    pub shaped_chars: usize,
}

struct LaidRow {
    start: usize,
    end: usize,
    x: f32,
    galley: Arc<Galley>,
}

pub(crate) fn show(app: &mut TextCraftApp, ui: &mut Ui, font: FontId) {
    let mut editor = std::mem::take(&mut app.large_editor);
    editor.show(app, ui, &font);
    app.large_editor = editor;
}

impl LargeEditor {
    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    fn show(&mut self, app: &mut TextCraftApp, ui: &mut Ui, font: &FontId) {
        if self.identity != app.document.identity() {
            self.anchor = 0;
            self.head = 0;
            self.reveal = true;
            self.preedit.clear();
            self.identity = app.document.identity();
        } else if self.revision != app.document.revision()
            && let Some(delta) = app.document.last_change()
        {
            self.head = (delta.start + delta.inserted).min(app.document.stats().characters);
            self.anchor = self.head;
            self.reveal = true;
        }
        self.revision = app.document.revision();
        if let Some((start, end)) = app.selection.take() {
            self.anchor = start.min(app.document.stats().characters);
            self.head = end.min(app.document.stats().characters);
            self.reveal = true;
        }
        let width = ui.available_width().max(1.);
        let height = ui.available_height();
        let wrap_width = if app.word_wrap {
            width - 2.
        } else {
            f32::INFINITY
        };
        self.layout.ensure(&app.document, ui, font, wrap_width);
        let scroll = if app.word_wrap {
            egui::ScrollArea::vertical()
        } else {
            egui::ScrollArea::both()
        };
        scroll
            .id_salt("large-document-scroll")
            .auto_shrink([false, false])
            .show_viewport(ui, |ui, viewport| {
                let origin = ui.cursor().min;
                let size = vec2(
                    width.max(self.layout.max_width + 4.),
                    height.max(self.layout.rows.len() as f32 * self.layout.row_height + 4.),
                );
                let (_, rect) = ui.allocate_space(size);
                let response = ui
                    .interact(rect, editor_id(), Sense::click_and_drag())
                    .on_hover_cursor(egui::CursorIcon::Text);
                if app.focus_editor && ui.is_enabled() {
                    response.request_focus();
                    app.focus_editor = false;
                }
                if response.has_focus() && ui.is_enabled() {
                    ui.memory_mut(|memory| {
                        memory.set_focus_lock_filter(
                            editor_id(),
                            egui::EventFilter {
                                tab: true,
                                horizontal_arrows: true,
                                vertical_arrows: true,
                                escape: false,
                            },
                        )
                    });
                    let events = ui.input(|input| input.events.clone());
                    for event in events {
                        self.input(app, ui, font, wrap_width, &event, viewport.height());
                    }
                }
                let pointer = response.interact_pointer_pos();
                let pressed = response.is_pointer_button_down_on()
                    && ui.input(|input| input.pointer.primary_pressed());
                if let Some(pointer) = pointer
                    && (pressed
                        || response.clicked()
                        || response.dragged()
                        || response.double_clicked()
                        || response.triple_clicked())
                {
                    response.request_focus();
                    let row = (((pointer.y - origin.y) / self.layout.row_height)
                        .floor()
                        .max(0.) as usize)
                        .min(self.layout.rows.len().saturating_sub(1));
                    let position = self.position_at(
                        &app.document,
                        ui,
                        font,
                        row,
                        (pointer.x - origin.x).max(0.),
                    );
                    if response.triple_clicked() {
                        let line = app.document.text().char_to_line(position);
                        self.anchor = app.document.text().line_to_char(line);
                        self.head = app.document.text().line_to_char(line + 1);
                    } else if response.double_clicked() {
                        let range = word_extent(&app.document, position);
                        self.anchor = range.start;
                        self.head = range.end;
                    } else {
                        if !response.dragged() && !ui.input(|input| input.modifiers.shift) {
                            self.anchor = position;
                        }
                        self.head = position;
                    }
                    self.previous_row = self
                        .layout
                        .rows
                        .get(row)
                        .is_some_and(|row| position == row.end);
                    self.preferred_x = None;
                    self.blink_reset = ui.input(|input| input.time);
                    self.reveal = response.dragged();
                    if response.dragged() {
                        ui.ctx().request_repaint();
                    }
                }
                #[cfg(test)]
                {
                    self.shaped_chars = 0;
                }
                let first = (viewport.top() / self.layout.row_height).floor().max(0.) as usize;
                let last = ((viewport.bottom() / self.layout.row_height).ceil() as usize + 1)
                    .min(self.layout.rows.len());
                let selected = self.selection();
                let color = ui.visuals().text_color();
                for index in first.saturating_sub(1)..last {
                    let laid = self.laid_row(
                        &app.document,
                        ui,
                        font,
                        index,
                        viewport.left(),
                        viewport.right(),
                    );
                    #[cfg(test)]
                    {
                        self.shaped_chars += laid.end - laid.start;
                    }
                    let Some(row) = self.layout.rows.get(index) else {
                        continue;
                    };
                    let row_origin = origin + vec2(laid.x, index as f32 * self.layout.row_height);
                    let start = selected.start.max(laid.start).min(laid.end);
                    let end = selected.end.min(laid.end).max(start);
                    if start < end
                        || (selected.start <= row.end
                            && selected.end > row.end
                            && row.next > row.end)
                    {
                        let left = laid
                            .galley
                            .pos_from_cursor(egui::text::CCursor::new(start - laid.start))
                            .left();
                        let mut right = laid
                            .galley
                            .pos_from_cursor(egui::text::CCursor::new(end - laid.start))
                            .left();
                        if selected.end > row.end {
                            right += font.size * 0.6;
                        }
                        ui.painter().rect_filled(
                            Rect::from_min_max(
                                row_origin + vec2(left, 0.),
                                row_origin + vec2(right, self.layout.row_height),
                            ),
                            0.,
                            ui.visuals().selection.bg_fill,
                        );
                    }
                    ui.painter().galley(row_origin, laid.galley, color);
                }
                let caret = self.caret_rect(&app.document, ui, font, origin);
                if response.has_focus() && ui.is_enabled() {
                    let elapsed = ui.input(|input| input.time) - self.blink_reset;
                    if elapsed.rem_euclid(1.) < 0.55 {
                        ui.painter().line_segment(
                            [caret.left_top(), caret.left_bottom()],
                            Stroke::new(1.5, color),
                        );
                    }
                    if !self.preedit.is_empty() {
                        ui.painter().text(
                            caret.left_top(),
                            Align2::LEFT_TOP,
                            &self.preedit,
                            font.clone(),
                            color,
                        );
                        ui.painter().line_segment(
                            [
                                caret.left_bottom(),
                                caret.left_bottom()
                                    + vec2(
                                        self.preedit.chars().count() as f32 * font.size * 0.6,
                                        0.,
                                    ),
                            ],
                            Stroke::new(1., color),
                        );
                    }
                    ui.output_mut(|output| {
                        output.ime = Some(egui::output::IMEOutput {
                            purpose: egui::IMEPurpose::Normal,
                            rect: ui.clip_rect(),
                            cursor_rect: caret,
                            should_interrupt_composition: false,
                        })
                    });
                    ui.ctx().request_repaint_after(Duration::from_millis(500));
                }
                if self.reveal {
                    ui.scroll_to_rect(caret.expand(2.), None);
                    self.reveal = false;
                }
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::TextInput,
                        ui.is_enabled(),
                        app.t("document"),
                    )
                });
                if response.hovered() {
                    ui.output_mut(|output| output.mutable_text_under_cursor = true);
                }
                app.cursor = app.document.line_column(self.head);
            });
    }

    fn input(
        &mut self,
        app: &mut TextCraftApp,
        ui: &Ui,
        font: &FontId,
        width: f32,
        event: &Event,
        height: f32,
    ) {
        match event {
            Event::Text(text) if self.preedit.is_empty() => self.replace(app, text),
            Event::Paste(text) => self.replace(app, text),
            Event::Copy | Event::Cut => {
                let range = self.selection();
                if !range.is_empty() {
                    ui.ctx()
                        .copy_text(app.document.text().slice(range).to_string());
                    if matches!(event, Event::Cut) {
                        self.replace(app, "");
                    }
                }
            }
            Event::Ime(ImeEvent::Preedit { text, .. }) => self.preedit = text.clone(),
            Event::Ime(ImeEvent::Commit(text)) => {
                self.preedit.clear();
                self.replace(app, text);
            }
            Event::Ime(ImeEvent::DeleteSurrounding {
                before_chars,
                after_chars,
            }) => {
                let range = self.selection();
                self.anchor = range.start.saturating_sub(*before_chars);
                self.head = (range.end + after_chars).min(app.document.stats().characters);
                self.replace(app, "");
            }
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } if self.preedit.is_empty() => self.key(app, ui, font, *key, *modifiers, height),
            _ => {}
        }
        if self.revision != app.document.revision() {
            self.layout.ensure(&app.document, ui, font, width);
            self.revision = app.document.revision();
        }
    }

    fn replace(&mut self, app: &mut TextCraftApp, text: &str) {
        let range = self.selection();
        app.execute(EditorCommand::ReplaceRange {
            start: range.start,
            end: range.end,
            text: text.into(),
        });
        self.head = (range.start + text.chars().count()).min(app.document.stats().characters);
        self.anchor = self.head;
        self.previous_row = false;
        self.preferred_x = None;
        self.reveal = true;
    }

    fn key(
        &mut self,
        app: &mut TextCraftApp,
        ui: &Ui,
        font: &FontId,
        key: Key,
        modifiers: Modifiers,
        height: f32,
    ) {
        let length = app.document.stats().characters;
        let word = if cfg!(target_os = "macos") {
            modifiers.alt
        } else {
            modifiers.ctrl
        };
        let row = self.caret_row();
        let target;
        let mut previous = false;
        match key {
            Key::A if modifiers.command => {
                self.anchor = 0;
                self.head = length;
                self.reveal = true;
                return;
            }
            Key::Enter => {
                self.replace(app, "\n");
                return;
            }
            Key::Tab => {
                self.replace(app, "\t");
                return;
            }
            Key::Backspace | Key::Delete => {
                if self.selection().is_empty() {
                    if key == Key::Backspace {
                        self.anchor = if word {
                            word_boundary(&app.document, self.head, false)
                        } else {
                            self.head.saturating_sub(1)
                        };
                    } else {
                        self.anchor = if word {
                            word_boundary(&app.document, self.head, true)
                        } else {
                            (self.head + 1).min(length)
                        };
                    }
                }
                self.replace(app, "");
                return;
            }
            Key::ArrowLeft => {
                target = if !modifiers.shift && !self.selection().is_empty() {
                    self.selection().start
                } else if word {
                    word_boundary(&app.document, self.head, false)
                } else {
                    self.head.saturating_sub(1)
                };
            }
            Key::ArrowRight => {
                target = if !modifiers.shift && !self.selection().is_empty() {
                    self.selection().end
                } else if word {
                    word_boundary(&app.document, self.head, true)
                } else {
                    (self.head + 1).min(length)
                };
            }
            Key::Home => {
                target = if modifiers.command {
                    0
                } else {
                    self.layout.rows.get(row).map_or(0, |row| row.start)
                };
            }
            Key::End => {
                target = if modifiers.command {
                    length
                } else {
                    self.layout.rows.get(row).map_or(length, |row| row.end)
                };
                previous = true;
            }
            Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown => {
                let x = self
                    .preferred_x
                    .unwrap_or_else(|| self.caret_x(&app.document, ui, font));
                self.preferred_x = Some(x);
                let steps = if matches!(key, Key::PageUp | Key::PageDown) {
                    (height / self.layout.row_height).floor().max(1.) as usize
                } else {
                    1
                };
                let destination = if matches!(key, Key::ArrowUp | Key::PageUp) {
                    row.saturating_sub(steps)
                } else {
                    (row + steps).min(self.layout.rows.len().saturating_sub(1))
                };
                target = self.position_at(&app.document, ui, font, destination, x);
                previous = self
                    .layout
                    .rows
                    .get(destination)
                    .is_some_and(|row| target == row.end);
            }
            _ => return,
        }
        self.head = target;
        if !modifiers.shift {
            self.anchor = target;
        }
        if !matches!(
            key,
            Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown
        ) {
            self.preferred_x = None;
        }
        self.previous_row = previous;
        self.reveal = true;
        self.blink_reset = ui.input(|input| input.time);
    }

    fn caret_row(&self) -> usize {
        let row = self.layout.row_at(self.head);
        if self.previous_row
            && row > 0
            && self
                .layout
                .rows
                .get(row - 1)
                .is_some_and(|previous| previous.end == self.head)
        {
            row - 1
        } else {
            row
        }
    }

    fn laid_row(
        &self,
        document: &Document,
        ui: &Ui,
        font: &FontId,
        index: usize,
        left: f32,
        right: f32,
    ) -> LaidRow {
        let (range, x) = self
            .layout
            .rows
            .get(index)
            .map_or((0..0, 0.), |row| row.visible_range(left, right));
        let text = document.text().slice(range.clone()).to_string();
        let galley = ui
            .painter()
            .layout_no_wrap(text, font.clone(), ui.visuals().text_color());
        LaidRow {
            start: range.start,
            end: range.end,
            x,
            galley,
        }
    }

    fn position_at(
        &self,
        document: &Document,
        ui: &Ui,
        font: &FontId,
        index: usize,
        x: f32,
    ) -> usize {
        let laid = self.laid_row(document, ui, font, index, x, x);
        let cursor = laid.galley.cursor_from_pos(vec2(x - laid.x, 0.));
        (laid.start + cursor.index.0).min(laid.end)
    }

    fn caret_x(&self, document: &Document, ui: &Ui, font: &FontId) -> f32 {
        let row = self.caret_row();
        let x = self
            .layout
            .rows
            .get(row)
            .and_then(|row| row.tiles.as_ref())
            .and_then(|tiles| {
                let index = tiles
                    .partition_point(|tile| tile.start <= self.head)
                    .saturating_sub(1);
                tiles.get(index).map(|tile| tile.x)
            })
            .unwrap_or(0.);
        let laid = self.laid_row(document, ui, font, row, x, x + 1.);
        laid.x
            + laid
                .galley
                .pos_from_cursor(egui::text::CCursor::new(
                    self.head
                        .saturating_sub(laid.start)
                        .min(laid.end - laid.start),
                ))
                .left()
    }

    fn caret_rect(&self, document: &Document, ui: &Ui, font: &FontId, origin: Pos2) -> Rect {
        Rect::from_min_size(
            origin
                + vec2(
                    self.caret_x(document, ui, font),
                    self.caret_row() as f32 * self.layout.row_height,
                ),
            vec2(1., self.layout.row_height),
        )
    }
}

fn word_extent(document: &Document, position: usize) -> Range<usize> {
    let text = document.text();
    let position = position.min(text.len_chars());
    let category = |character: char| {
        if character.is_whitespace() {
            0
        } else if character.is_alphanumeric() || character == '_' {
            1
        } else {
            2
        }
    };
    let Some(character) = text.get_char(position) else {
        return position..position;
    };
    let kind = category(character);
    let mut start = position;
    let mut end = position;
    while start > 0
        && text
            .get_char(start - 1)
            .is_some_and(|c| category(c) == kind)
    {
        start -= 1;
    }
    while text.get_char(end).is_some_and(|c| category(c) == kind) {
        end += 1;
    }
    start..end
}

fn word_boundary(document: &Document, position: usize, forward: bool) -> usize {
    let text = document.text();
    let mut position = position.min(text.len_chars());
    let word = |character: char| character.is_alphanumeric() || character == '_';
    if forward {
        while text.get_char(position).is_some_and(word) {
            position += 1;
        }
        while text.get_char(position).is_some_and(|c| !word(c)) {
            position += 1;
        }
    } else {
        while position > 0 && text.get_char(position - 1).is_some_and(|c| !word(c)) {
            position -= 1;
        }
        while position > 0 && text.get_char(position - 1).is_some_and(word) {
            position -= 1;
        }
    }
    position
}

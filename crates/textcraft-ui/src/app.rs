use std::{ops::Range, path::PathBuf};

use egui::{Context, Key, Modifiers, ViewportCommand};
use serde_json::{Value, json};
use textcraft_control::ControlServer;
use textcraft_core::{Document, EditorCommand};
use textcraft_i18n::Language;

use crate::{panels, theme};

#[cfg(test)]
#[path = "app_control_tests.rs"]
mod control_tests;

#[cfg(test)]
#[path = "large_file_tests.rs"]
mod large_file_tests;

#[cfg(test)]
#[path = "clipboard_tests.rs"]
mod clipboard_tests;

#[derive(Clone, Copy)]
pub(crate) enum Action {
    New,
    Open,
    Save,
    SaveAs,
    Copy,
    Paste,
    Cut,
    Undo,
    Redo,
    Find,
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RibbonTab {
    Home,
    Edit,
    View,
}

pub(crate) enum PendingAction {
    New,
    Open(PathBuf),
    Close,
}

pub struct TextCraftApp {
    pub(crate) large_editor: crate::large_editor::LargeEditor,
    pub(crate) language: Language,
    locale: Language,
    pub(crate) dark: bool,
    pub(crate) tab: RibbonTab,
    pub(crate) show_about: bool,
    pub(crate) cursor: (usize, usize),
    pub(crate) control: Option<ControlServer>,
    pub(crate) document: Document,
    pub(crate) edit_buffer: String,
    pub(crate) status: String,
    pub(crate) is_error: bool,
    pub(crate) font_size: f32,
    pub(crate) monospace: bool,
    pub(crate) word_wrap: bool,
    pub(crate) show_search: bool,
    pub(crate) search: String,
    pub(crate) replacement: String,
    pub(crate) last_match: Option<Range<usize>>,
    pub(crate) selection: Option<(usize, usize)>,
    pub(crate) focus_editor: bool,
    pub(crate) focus_search: bool,
    clipboard_request: Option<ViewportCommand>,
    pub(crate) pending: Option<PendingAction>,
    allow_close: bool,
    window_title: String,
}

impl TextCraftApp {
    pub fn new(context: &eframe::CreationContext<'_>, document: Document) -> Self {
        Self::with_context(&context.egui_ctx, document)
    }

    fn with_context(context: &Context, document: Document) -> Self {
        let warning = theme::configure(context);
        let locale = Language::Auto.resolve();
        Self {
            large_editor: crate::large_editor::LargeEditor::default(),
            language: Language::Auto,
            locale,
            dark: true,
            tab: RibbonTab::Home,
            show_about: false,
            cursor: (1, 1),
            control: None,
            edit_buffer: if document.text().len_bytes() <= crate::large_editor::THRESHOLD {
                document.content().to_owned()
            } else {
                String::new()
            },
            document,
            status: textcraft_i18n::text(
                locale,
                if warning.is_some() {
                    "font_warning"
                } else {
                    "ready"
                },
            )
            .into(),
            is_error: warning.is_some(),
            font_size: 16.0,
            monospace: true,
            word_wrap: true,
            show_search: false,
            search: String::new(),
            replacement: String::new(),
            last_match: None,
            selection: None,
            focus_editor: true,
            focus_search: false,
            clipboard_request: None,
            pending: None,
            allow_close: false,
            window_title: String::new(),
        }
    }

    pub(crate) fn t(&self, key: &'static str) -> &'static str {
        textcraft_i18n::text(self.locale, key)
    }

    pub(crate) fn translated(&self, key: &str, values: &[(&str, &str)]) -> String {
        textcraft_i18n::format(self.locale, key, values)
    }

    pub fn set_language(&mut self, language: Language) {
        self.language = language;
        self.locale = language.resolve();
        self.message(self.t("ready"));
    }

    pub fn enable_control(&mut self, context: &Context, port: u16) -> std::io::Result<()> {
        let wake = context.clone();
        self.control = Some(ControlServer::bind(port, move || wake.request_repaint())?);
        Ok(())
    }

    pub(crate) fn run_command(&mut self, command: &str, params: Value) -> Result<Value, String> {
        let value = textcraft_core::engine::execute(&mut self.document, command, params)?;
        if value.get("changed").and_then(Value::as_bool) == Some(true) {
            self.synchronize();
        }
        Ok(value)
    }

    fn local_command(&mut self, command: &str, params: Value) -> Result<bool, String> {
        let changed = textcraft_core::engine::execute_change(&mut self.document, command, params)?;
        if changed {
            self.synchronize();
        }
        Ok(changed)
    }

    fn process_control(&mut self, context: &Context) {
        while let Some(pending) = self
            .control
            .as_ref()
            .and_then(|control| control.requests.try_recv().ok())
        {
            let command = pending.request.command.as_str();
            let result = if self.pending.is_some()
                && !matches!(command, "ui.inspect" | "document.inspect")
            {
                Err(self.t("control_busy").into())
            } else if matches!(command, "ui.inspect" | "ui.configure" | "app.quit") {
                self.run_ui_command(command, pending.request.params, context)
            } else {
                self.run_command(&pending.request.command, pending.request.params)
            };
            let _ = pending.reply.send(result);
        }
    }

    fn run_ui_command(
        &mut self,
        command: &str,
        params: Value,
        context: &Context,
    ) -> Result<Value, String> {
        let spec = textcraft_core::engine::commands()
            .into_iter()
            .find(|spec| spec.id == command)
            .ok_or("Unknown UI command")?;
        textcraft_core::engine::validate_arguments(&spec, &params)?;
        if command == "app.quit" {
            self.request(PendingAction::Close, context);
            return Ok(
                json!({"closing":self.allow_close,"confirmation_required":self.pending.is_some()}),
            );
        }
        if command == "ui.configure" {
            if let Some(language) = params
                .get("language")
                .and_then(Value::as_str)
                .and_then(Language::from_code)
            {
                self.set_language(language);
            }
            if let Some(appearance) = params.get("appearance").and_then(Value::as_str) {
                self.dark = appearance == "dark";
                theme::apply(context, self.dark);
            }
            if let Some(size) = params.get("font_size").and_then(Value::as_f64) {
                self.font_size = size as f32;
            }
            if let Some(monospace) = params.get("monospace").and_then(Value::as_bool) {
                self.monospace = monospace;
            }
            if let Some(wrap) = params.get("word_wrap").and_then(Value::as_bool) {
                self.word_wrap = wrap;
            }
            if let Some(search) = params.get("search").and_then(Value::as_str) {
                self.search = search.into();
                self.show_search = true;
                self.last_match = None;
            }
        }
        context.request_repaint();
        Ok(
            json!({"application":"TextCraft","language":self.locale.code(),"language_preference":self.language.code(),
            "appearance":if self.dark {"dark"} else {"light"},"font_size":self.font_size,"monospace":self.monospace,"word_wrap":self.word_wrap,
            "confirmation_required":self.pending.is_some(),"document":textcraft_core::engine::inspect(&self.document)}),
        )
    }

    pub(crate) fn filename(&self) -> String {
        self.document
            .file_path()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.t("untitled").into())
    }

    pub(crate) fn message(&mut self, message: impl Into<String>) {
        self.status = message.into();
        self.is_error = false;
    }

    pub(crate) fn error(&mut self, error: impl std::fmt::Display) {
        self.status = self.translated("operation_failed", &[("error", &error.to_string())]);
        self.is_error = true;
    }

    pub(crate) fn execute(&mut self, command: EditorCommand) {
        let (id, params) = match command {
            EditorCommand::SetText { new_text } => ("edit.setText", json!({"text":new_text})),
            EditorCommand::InsertText { position, text } => {
                ("edit.insertText", json!({"position":position,"text":text}))
            }
            EditorCommand::ReplaceRange { start, end, text } => (
                "edit.replaceRange",
                json!({"start":start,"end":end,"text":text}),
            ),
            EditorCommand::ReplaceAll { find, replace } => {
                ("edit.replaceAll", json!({"find":find,"replace":replace}))
            }
            EditorCommand::Clear => ("edit.clear", json!({})),
        };
        if let Err(error) = self.local_command(id, params) {
            self.error(error);
        }
    }

    fn synchronize(&mut self) {
        self.edit_buffer.clear();
        if self.document.text().len_bytes() <= crate::large_editor::THRESHOLD {
            self.edit_buffer.push_str(self.document.content());
        }
        self.last_match = None;
        self.selection = None;
    }

    pub(crate) fn act(&mut self, action: Action, context: &Context) {
        match action {
            Action::New => self.request(PendingAction::New, context),
            Action::Open => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title(self.t("open_title"))
                    .pick_file()
                {
                    self.request(PendingAction::Open(path), context);
                }
            }
            Action::Save => {
                self.save(false);
            }
            Action::SaveAs => {
                self.save(true);
            }
            Action::Copy => self.request_clipboard(context, ViewportCommand::RequestCopy),
            Action::Paste => self.request_clipboard(context, ViewportCommand::RequestPaste),
            Action::Cut => self.request_clipboard(context, ViewportCommand::RequestCut),
            Action::Undo => {
                if let Err(error) = self.local_command("edit.undo", json!({})) {
                    self.error(error);
                } else {
                    self.message(self.t("undone"));
                }
            }
            Action::Redo => {
                if let Err(error) = self.local_command("edit.redo", json!({})) {
                    self.error(error);
                } else {
                    self.message(self.t("redone"));
                }
            }
            Action::Find => {
                self.show_search = true;
                self.focus_search = true;
            }
            Action::Quit => self.request(PendingAction::Close, context),
        }
    }

    fn request_clipboard(&mut self, context: &Context, command: ViewportCommand) {
        // Restore focus after the ribbon click has finished changing widget focus.
        self.clipboard_request = Some(command);
        context.request_repaint();
    }

    fn request(&mut self, action: PendingAction, context: &Context) {
        if self.document.is_dirty() {
            self.pending = Some(action);
        } else {
            self.perform(action, context);
        }
    }

    pub(crate) fn cancel_pending(&mut self, context: &Context) {
        self.pending = None;
        self.focus_editor = true;
        context.request_repaint();
    }

    pub(crate) fn perform(&mut self, action: PendingAction, context: &Context) {
        match action {
            PendingAction::New => {
                if let Err(error) = self.local_command("file.new", json!({"discard":true})) {
                    self.error(error);
                    return;
                }
                self.focus_editor = true;
                self.message(self.t("new_document"));
            }
            PendingAction::Open(path) => {
                match self.local_command("file.open", json!({"path":path,"discard":true})) {
                    Ok(_) => {
                        self.focus_editor = true;
                        self.message(self.t("file_opened"));
                    }
                    Err(error) => self.error(error),
                }
            }
            PendingAction::Close => {
                self.allow_close = true;
                context.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    /// A cancelled dialog or failed write must never authorize a pending action.
    pub(crate) fn save(&mut self, save_as: bool) -> bool {
        let result = if save_as || self.document.file_path().is_none() {
            let mut dialog = rfd::FileDialog::new()
                .set_title(self.t("save_title"))
                .set_file_name(self.filename());
            if let Some(parent) = self.document.file_path().and_then(|path| path.parent()) {
                dialog = dialog.set_directory(parent);
            }
            let Some(path) = dialog.save_file() else {
                return false;
            };
            self.local_command("file.save", json!({"path":path}))
        } else {
            self.local_command("file.save", json!({}))
        };
        match result {
            Ok(_) => {
                self.message(self.t("file_saved"));
                true
            }
            Err(error) => {
                self.error(error);
                false
            }
        }
    }

    pub(crate) fn find_next(&mut self) {
        if self.search.is_empty() {
            self.message(self.t("search_prompt"));
            return;
        }
        let content = self.document.content();
        let start = self
            .last_match
            .as_ref()
            .map_or(0, |range| range.end.min(content.len()));
        let found = content[start..]
            .find(&self.search)
            .map(|offset| start + offset)
            .or_else(|| content[..start].find(&self.search));
        if let Some(start) = found {
            let end = start + self.search.len();
            self.selection = Some((
                self.document.text().byte_to_char(start),
                self.document.text().byte_to_char(end),
            ));
            self.last_match = Some(start..end);
            self.focus_editor = true;
            self.message(self.t("match_found"));
        } else {
            self.last_match = None;
            self.message(self.t("no_matches"));
        }
    }

    pub(crate) fn replace_all(&mut self) {
        if self.search.is_empty() {
            self.message(self.t("search_prompt"));
            return;
        }
        let count = self.document.content().matches(&self.search).count();
        self.execute(EditorCommand::ReplaceAll {
            find: self.search.clone(),
            replace: self.replacement.clone(),
        });
        self.message(self.translated("replaced", &[("count", &count.to_string())]));
    }

    pub(crate) fn zoom(&mut self, delta: f32) {
        self.font_size = (self.font_size + delta).clamp(10.0, 40.0);
    }

    fn shortcuts(&mut self, context: &Context) {
        let editor_focused = context.memory(|memory| memory.focused() == Some(panels::editor_id()));
        let action = context.input_mut(|input| {
            // Consume combinations with Shift before their unshifted counterparts.
            for (modifiers, key, action) in [
                (
                    Modifiers::COMMAND | Modifiers::SHIFT,
                    Key::S,
                    Action::SaveAs,
                ),
                (Modifiers::COMMAND, Key::S, Action::Save),
                (Modifiers::COMMAND, Key::N, Action::New),
                (Modifiers::COMMAND, Key::O, Action::Open),
                (Modifiers::COMMAND, Key::F, Action::Find),
                (Modifiers::COMMAND, Key::H, Action::Find),
                (Modifiers::COMMAND, Key::Q, Action::Quit),
            ] {
                if input.consume_key(modifiers, key) {
                    return Some(action);
                }
            }
            if editor_focused {
                for (modifiers, key, action) in [
                    (Modifiers::COMMAND | Modifiers::SHIFT, Key::Z, Action::Redo),
                    (Modifiers::COMMAND, Key::Y, Action::Redo),
                    (Modifiers::COMMAND, Key::Z, Action::Undo),
                ] {
                    if input.consume_key(modifiers, key) {
                        return Some(action);
                    }
                }
            }
            None
        });
        if let Some(action) = action {
            self.act(action, context);
        }
        let zoom = context.input_mut(|input| {
            if input.consume_key(Modifiers::COMMAND, Key::Plus)
                || input.consume_key(Modifiers::COMMAND, Key::Equals)
            {
                1.0
            } else if input.consume_key(Modifiers::COMMAND, Key::Minus) {
                -1.0
            } else {
                0.0
            }
        });
        if zoom != 0.0 {
            self.zoom(zoom);
        }
        if context.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            self.show_search = false;
            self.focus_editor = true;
        }
    }

    fn render(&mut self, ui: &mut egui::Ui) {
        let context = ui.ctx().clone();
        if self.pending.is_none() {
            self.shortcuts(&context);
            if let Some(command) = self.clipboard_request.take() {
                context.memory_mut(|memory| memory.request_focus(panels::editor_id()));
                self.focus_editor = true;
                context.send_viewport_cmd(command);
                context.request_repaint();
            }
        }
        ui.add_enabled_ui(self.pending.is_none(), |ui| {
            panels::top(self, ui);
            panels::status(self, ui);
            panels::editor(self, ui);
        });
        panels::confirm(self, &context);
        panels::about(self, &context);
        let title = format!(
            "{}{} — TextCraft",
            self.filename(),
            if self.document.is_dirty() { " *" } else { "" }
        );
        if self.window_title != title {
            context.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }
}

impl eframe::App for TextCraftApp {
    fn logic(&mut self, context: &Context, _frame: &mut eframe::Frame) {
        self.process_control(context);
        if context.input(|input| input.viewport().close_requested())
            && !self.allow_close
            && self.document.is_dirty()
        {
            context.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.pending.is_none() {
                self.pending = Some(PendingAction::Close);
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.render(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render_frame(app: &mut TextCraftApp, context: &Context, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100.0, 760.0),
            )),
            events,
            ..Default::default()
        };
        let mut output = context.run_ui(input, |ui| app.render(ui));
        assert!(!output.shapes.is_empty());
        output.textures_delta.clear();
    }

    fn shortcut(key: Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn text_widget_routes_unicode_input_and_shortcuts_through_core() {
        let context = Context::default();
        let mut app = TextCraftApp::with_context(&context, Document::new());
        render_frame(&mut app, &context, vec![]);
        render_frame(&mut app, &context, vec![egui::Event::Text("Привет".into())]);
        assert_eq!(app.document.content(), "Привет");
        assert!(app.document.is_dirty());
        render_frame(
            &mut app,
            &context,
            vec![shortcut(Key::Z, Modifiers::COMMAND)],
        );
        assert_eq!(app.document.content(), "");
        assert!(!app.document.is_dirty());
        render_frame(
            &mut app,
            &context,
            vec![shortcut(Key::Y, Modifiers::COMMAND)],
        );
        assert_eq!(app.document.content(), "Привет");
        assert_eq!(app.document.history().undo_len(), 1);
        app.search = "Привет".into();
        app.find_next();
        app.show_search = true;
        render_frame(&mut app, &context, vec![]);
        app.word_wrap = false;
        render_frame(&mut app, &context, vec![]);
        app.act(Action::Quit, &context);
        render_frame(&mut app, &context, vec![]);
        assert!(matches!(app.pending, Some(PendingAction::Close)));
        render_frame(
            &mut app,
            &context,
            vec![shortcut(Key::Escape, Modifiers::NONE)],
        );
        assert!(app.pending.is_none());
        assert_eq!(app.document.content(), "Привет");
        render_frame(&mut app, &context, vec![]);
        render_frame(
            &mut app,
            &context,
            vec![shortcut(Key::Z, Modifiers::COMMAND)],
        );
        assert_eq!(app.document.content(), "");
        assert!(!app.document.is_dirty());
    }

    #[test]
    fn dirty_navigation_requires_confirmation() {
        let context = Context::default();
        let mut app = TextCraftApp::with_context(&context, Document::new());
        app.execute(EditorCommand::SetText {
            new_text: "Несохранённый текст".into(),
        });
        app.act(Action::New, &context);
        assert!(matches!(app.pending, Some(PendingAction::New)));
        assert_eq!(app.document.content(), "Несохранённый текст");
        app.pending = None;
        assert!(app.document.undo());
        app.act(Action::New, &context);
        assert!(app.pending.is_none());
        assert_eq!(app.document.content(), "");
    }

    #[test]
    fn unicode_search_wraps_and_replace_uses_core_history() {
        let context = Context::default();
        let mut app = TextCraftApp::with_context(&context, Document::new());
        app.execute(EditorCommand::SetText {
            new_text: "я мир мир".into(),
        });
        app.search = "мир".into();
        app.find_next();
        assert_eq!(app.selection, Some((2, 5)));
        app.find_next();
        assert_eq!(app.selection, Some((6, 9)));
        app.find_next();
        assert_eq!(app.selection, Some((2, 5)));
        app.replacement = "🦀".into();
        app.replace_all();
        assert_eq!(app.document.content(), "я 🦀 🦀");
        app.act(Action::Undo, &context);
        assert_eq!(app.edit_buffer, "я мир мир");
    }
}

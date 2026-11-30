//! Native user interface for TextCraft.

pub mod app;
mod chrome;
mod icons;
mod large_editor;
mod panels;
mod text_layout;
pub mod theme;

pub use app::TextCraftApp;

#[derive(Default)]
pub struct RunOptions {
    pub language: textcraft_i18n::Language,
    pub control: Option<u16>,
}

pub fn run(document: textcraft_core::Document) -> eframe::Result {
    run_with_options(document, RunOptions::default())
}

pub fn run_with_options(document: textcraft_core::Document, options: RunOptions) -> eframe::Result {
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icons/textcraft.png"))
            .map_err(|error| eframe::Error::AppCreation(Box::new(error)))?;
    eframe::run_native(
        "TextCraft",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_icon(icon)
                .with_app_id("textcraft")
                .with_inner_size([1100.0, 760.0])
                .with_min_inner_size([600.0, 380.0]),
            ..Default::default()
        },
        Box::new(move |context| {
            let mut app = TextCraftApp::new(context, document);
            app.set_language(options.language);
            if let Some(port) = options.control {
                app.enable_control(&context.egui_ctx, port)?;
            }
            Ok(Box::new(app))
        }),
    )
}

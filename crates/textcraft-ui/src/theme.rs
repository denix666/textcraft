use std::{
    fs,
    path::{Path, PathBuf},
};

use egui::{Color32, Context, FontData, FontDefinitions, FontFamily, Stroke, Visuals};

#[derive(Clone, Copy)]
pub(crate) struct Tokens {
    pub window: Color32,
    pub ribbon: Color32,
    pub surface: Color32,
    pub border: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub hover: Color32,
}

impl Tokens {
    pub fn get(context: &Context) -> Self {
        Self::new(context.theme() == egui::Theme::Dark)
    }

    fn new(dark: bool) -> Self {
        let color = |rgb: u32| Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
        if dark {
            Self {
                window: color(0x18181b),
                ribbon: color(0x29292d),
                surface: color(0x202023),
                border: color(0x39393f),
                text: color(0xeeeef2),
                dim: color(0xa5a5af),
                accent: color(0x68a8ff),
                hover: color(0x37373e),
            }
        } else {
            Self {
                window: color(0xf2f3f6),
                ribbon: Color32::WHITE,
                surface: Color32::WHITE,
                border: color(0xdcdfe6),
                text: color(0x242632),
                dim: color(0x646b7c),
                accent: color(0x246ac5),
                hover: color(0xe7edf8),
            }
        }
    }
}

pub(crate) fn apply(context: &Context, dark: bool) {
    let tokens = Tokens::new(dark);
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.panel_fill = tokens.window;
    visuals.window_fill = tokens.ribbon;
    visuals.extreme_bg_color = tokens.surface;
    visuals.faint_bg_color = tokens.hover;
    visuals.selection.bg_fill = tokens.accent.gamma_multiply(0.3);
    visuals.override_text_color = Some(tokens.text);
    visuals.widgets.active.bg_fill = tokens.hover;
    visuals.widgets.hovered.bg_fill = tokens.hover;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, tokens.border);
    context.set_theme(if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    context.set_visuals(visuals);
    context.style_mut_of(
        if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        },
        |style| {
            style.spacing.item_spacing = egui::vec2(8.0, 6.0);
            style.spacing.button_padding = egui::vec2(10.0, 6.0);
            style.visuals.widgets.inactive.corner_radius = 4.into();
        },
    );
}

/// Applies the palette and returns a warning key if system fonts are unavailable.
pub fn configure(context: &Context) -> Option<String> {
    apply(context, true);
    load_system_fonts(context)
}

fn load_system_fonts(context: &Context) -> Option<String> {
    let mut paths = Vec::new();
    for root in font_roots() {
        collect_fonts(&root, 6, &mut paths);
    }
    paths.sort();
    let proportional_names: &[&str] = if cfg!(target_os = "windows") {
        &["segoeui.ttf", "Arial.ttf"]
    } else if cfg!(target_os = "macos") {
        &["SFNS.ttf", "Helvetica.ttc", "Arial.ttf"]
    } else {
        &[
            "DejaVuSans.ttf",
            "Ubuntu-R.ttf",
            "UbuntuSans-Regular.ttf",
            "NotoSans-Regular.ttf",
            "LiberationSans-Regular.ttf",
            "Arial.ttf",
        ]
    };
    let monospace_names: &[&str] = if cfg!(target_os = "windows") {
        &["consola.ttf", "cour.ttf"]
    } else if cfg!(target_os = "macos") {
        &["Menlo.ttc", "SFNSMono.ttf", "Courier New.ttf"]
    } else {
        &[
            "DejaVuSansMono.ttf",
            "UbuntuMono-R.ttf",
            "LiberationMono-Regular.ttf",
            "NotoSansMono-Regular.ttf",
        ]
    };
    let proportional = pick_font(&paths, proportional_names);
    let monospace = pick_font(&paths, monospace_names);
    let mut fonts = FontDefinitions::default();
    let mut loaded = [false; 2];
    for (index, (name, family, path)) in [
        (
            "system-proportional",
            FontFamily::Proportional,
            proportional,
        ),
        (
            "system-monospace",
            FontFamily::Monospace,
            monospace.or(proportional),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        if let Some(bytes) = path.and_then(|path| fs::read(path).ok()) {
            fonts
                .font_data
                .insert(name.into(), FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, name.into());
            loaded[index] = true;
        }
    }
    context.set_fonts(fonts);
    if loaded.iter().all(|loaded| *loaded) {
        None
    } else {
        Some("font_warning".into())
    }
}

fn font_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if cfg!(target_os = "windows") {
        roots.push(
            PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()))
                .join("Fonts"),
        );
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            roots.push(PathBuf::from(local).join("Microsoft/Windows/Fonts"));
        }
    } else if cfg!(target_os = "macos") {
        roots.extend([
            PathBuf::from("/System/Library/Fonts"),
            PathBuf::from("/Library/Fonts"),
        ]);
        if let Some(home) = std::env::var_os("HOME") {
            roots.push(PathBuf::from(home).join("Library/Fonts"));
        }
    } else {
        roots.extend([
            PathBuf::from("/usr/share/fonts"),
            PathBuf::from("/usr/local/share/fonts"),
        ]);
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            roots.extend([home.join(".fonts"), home.join(".local/share/fonts")]);
        }
        if let Some(data) = std::env::var_os("XDG_DATA_HOME") {
            roots.push(PathBuf::from(data).join("fonts"));
        }
    }
    roots
}

fn collect_fonts(root: &Path, depth: usize, paths: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_fonts(&path, depth - 1, paths);
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                ["ttf", "ttc", "otf"]
                    .iter()
                    .any(|candidate| ext.eq_ignore_ascii_case(candidate))
            })
        {
            paths.push(path);
        }
    }
}

fn pick_font<'a>(paths: &'a [PathBuf], names: &[&str]) -> Option<&'a Path> {
    names.iter().find_map(|name| {
        paths
            .iter()
            .find(|path| {
                path.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|filename| filename.eq_ignore_ascii_case(name))
            })
            .map(PathBuf::as_path)
    })
}

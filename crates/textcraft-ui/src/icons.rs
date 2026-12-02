//! Original vector icons; no font glyphs or external icon set required.

use egui::{
    Align2, Color32, FontId, Painter, Rect, Response, Sense, Shape, Stroke, Ui, pos2, vec2,
};

#[derive(Clone, Copy)]
pub(crate) enum Icon {
    New,
    Open,
    Save,
    SaveAs,
    Copy,
    Paste,
    Cut,
    Undo,
    Redo,
    Search,
    Replace,
    Font,
    Wrap,
    Minus,
    Plus,
    Close,
    Settings,
}

pub(crate) fn paint(painter: &Painter, rect: Rect, icon: Icon, ink: Color32, accent: Color32) {
    let point = |x: f32, y: f32| {
        pos2(
            rect.left() + x * rect.width() / 24.0,
            rect.top() + y * rect.height() / 24.0,
        )
    };
    let stroke = Stroke::new((rect.width() / 15.0).clamp(1.0, 2.0), ink);
    let line = |coordinates: &[(f32, f32)], color: Color32| {
        painter.add(Shape::line(
            coordinates.iter().map(|&(x, y)| point(x, y)).collect(),
            Stroke { color, ..stroke },
        ));
    };
    let box_at = |x: f32, y: f32, width: f32, height: f32| {
        Rect::from_min_max(point(x, y), point(x + width, y + height))
    };
    match icon {
        Icon::New => {
            line(
                &[
                    (14., 3.),
                    (5., 3.),
                    (5., 21.),
                    (19., 21.),
                    (19., 8.),
                    (14., 3.),
                    (14., 8.),
                    (19., 8.),
                ],
                ink,
            );
            line(&[(9., 14.), (15., 14.)], accent);
            line(&[(12., 11.), (12., 17.)], accent);
        }
        Icon::Open => {
            line(&[(3., 8.), (3., 5.), (9., 5.), (11., 8.), (21., 8.)], ink);
            line(&[(3., 8.), (21., 8.), (18., 19.), (3., 19.), (3., 8.)], ink);
            line(&[(7., 12.), (17., 12.)], accent);
        }
        Icon::Save | Icon::SaveAs => {
            line(
                &[
                    (4., 3.),
                    (17., 3.),
                    (21., 7.),
                    (21., 21.),
                    (4., 21.),
                    (4., 3.),
                ],
                ink,
            );
            line(&[(8., 3.), (8., 10.), (16., 10.), (16., 3.)], accent);
            line(&[(8., 21.), (8., 14.), (17., 14.), (17., 21.)], ink);
            if matches!(icon, Icon::SaveAs) {
                painter.circle_filled(point(19., 18.), rect.width() * 0.14, accent);
            }
        }
        Icon::Copy => {
            line(
                &[(8., 7.), (8., 3.), (20., 3.), (20., 17.), (16., 17.)],
                accent,
            );
            line(&[(4., 7.), (16., 7.), (16., 21.), (4., 21.), (4., 7.)], ink);
        }
        Icon::Paste => {
            line(
                &[
                    (8., 5.),
                    (4., 5.),
                    (4., 21.),
                    (20., 21.),
                    (20., 5.),
                    (16., 5.),
                ],
                ink,
            );
            line(
                &[(8., 3.), (16., 3.), (16., 7.), (8., 7.), (8., 3.)],
                accent,
            );
            line(&[(8., 12.), (16., 12.)], ink);
            line(&[(8., 16.), (14., 16.)], ink);
        }
        Icon::Cut => {
            painter.circle_stroke(point(6., 17.), rect.width() * 0.13, stroke);
            painter.circle_stroke(point(18., 17.), rect.width() * 0.13, stroke);
            line(&[(8., 15.), (19., 3.)], accent);
            line(&[(16., 15.), (5., 3.)], ink);
        }
        Icon::Undo | Icon::Redo => {
            let flip = |x: f32| {
                if matches!(icon, Icon::Redo) {
                    24. - x
                } else {
                    x
                }
            };
            let coordinates: Vec<_> = [
                (4., 10.),
                (9., 6.),
                (15., 6.),
                (19., 9.),
                (20., 14.),
                (17., 18.),
                (12., 19.),
            ]
            .into_iter()
            .map(|(x, y)| (flip(x), y))
            .collect();
            line(&coordinates, ink);
            line(&[(flip(4.), 4.), (flip(4.), 10.), (flip(10.), 10.)], accent);
        }
        Icon::Search | Icon::Replace => {
            painter.circle_stroke(point(10., 10.), rect.width() * 0.26, stroke);
            line(&[(15., 15.), (21., 21.)], accent);
            if matches!(icon, Icon::Replace) {
                line(&[(6., 10.), (14., 10.)], accent);
            }
        }
        Icon::Font => {
            line(&[(4., 20.), (11., 4.), (14., 4.), (21., 20.)], ink);
            line(&[(7., 14.), (18., 14.)], accent);
        }
        Icon::Wrap => {
            line(&[(3., 5.), (21., 5.)], ink);
            line(
                &[
                    (3., 11.),
                    (17., 11.),
                    (21., 13.),
                    (21., 16.),
                    (18., 18.),
                    (11., 18.),
                ],
                ink,
            );
            line(&[(14., 15.), (11., 18.), (14., 21.)], accent);
            line(&[(3., 18.), (6., 18.)], ink);
        }
        Icon::Minus | Icon::Plus => {
            line(&[(5., 12.), (19., 12.)], ink);
            if matches!(icon, Icon::Plus) {
                line(&[(12., 5.), (12., 19.)], ink);
            }
        }
        Icon::Close => {
            line(&[(6., 6.), (18., 18.)], ink);
            line(&[(18., 6.), (6., 18.)], ink);
        }
        Icon::Settings => {
            for y in [6., 12., 18.] {
                line(&[(3., y), (21., y)], ink);
            }
            for (x, y) in [(8., 6.), (16., 12.), (10., 18.)] {
                painter.rect_filled(box_at(x - 1.5, y - 2., 3., 4.), 1., accent);
            }
        }
    }
}

pub(crate) fn button(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    enabled: bool,
    compact: bool,
) -> Response {
    ui.add_enabled_ui(enabled, |ui| {
        let font = FontId::proportional(13.0);
        let label_width = if compact {
            0.
        } else {
            ui.painter()
                .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE)
                .size()
                .x
                + 8.
        };
        let (rect, response) = ui.allocate_exact_size(vec2(32. + label_width, 32.), Sense::click());
        let visuals = ui.style().interact(&response);
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, 4., visuals.bg_fill);
        }
        let ink = ui.visuals().text_color();
        let accent = if ui.is_enabled() {
            super::theme::Tokens::get(ui.ctx()).accent
        } else {
            ui.visuals().weak_text_color()
        };
        paint(
            ui.painter(),
            Rect::from_center_size(pos2(rect.left() + 16., rect.center().y), vec2(20., 20.)),
            icon,
            ink,
            accent,
        );
        if !compact {
            ui.painter().text(
                pos2(rect.left() + 32., rect.center().y),
                Align2::LEFT_CENTER,
                label,
                font,
                ink,
            );
        }
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
        response.on_hover_text(label)
    })
    .inner
}

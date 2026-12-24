//! Player names with the color codes the players gave them.

use alloc::sync::Arc;
use alloc::vec::Vec;

use eframe::egui;

use crate::console::colors;

/// How a name is laid out: the color of the parts without a code, and how much of the color is kept.
#[derive(Debug, Clone, Copy)]
pub(super) struct NameStyle {
    pub(super) font: f32,
    pub(super) ordinary: egui::Color32,
    pub(super) strength: f32,
}

/// The name in its colors, followed by `suffix` in the color of ordinary text.
pub(super) fn layout(
    painter: &egui::Painter,
    (colored, suffix): (&str, &str),
    style: NameStyle,
) -> Arc<egui::Galley> {
    let mut parts: Vec<_> = colors::quake(colored)
        .into_iter()
        .map(|(color, text)| {
            (
                color.map(|color| color.gamma_multiply(style.strength)),
                text,
            )
        })
        .collect();
    parts.push((None, suffix));
    let font = egui::FontId::proportional(style.font);
    let ordinary = style.ordinary.gamma_multiply(style.strength);
    painter.layout_job(colors::job(&parts, &font, ordinary, egui::Theme::Dark))
}

/// Paints the galley so that `align` of its box lies on `anchor`, with a shadow of `offset` if wanted.
pub(super) fn paint(
    painter: &egui::Painter,
    (anchor, align): (egui::Pos2, egui::Align2),
    galley: Arc<egui::Galley>,
    shadow: Option<egui::Vec2>,
) {
    let at = align.anchor_size(anchor, galley.size()).min;
    if let Some(offset) = shadow {
        let black = egui::Color32::BLACK;
        let shape = egui::epaint::TextShape::new(at + offset, galley.clone(), black)
            .with_override_text_color(black);
        painter.add(shape);
    }
    painter.galley(at, galley, egui::Color32::WHITE);
}

#[cfg(test)]
mod names_tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_codes_color_the_parts_and_do_not_show() {
        let context = egui::Context::default();
        let mut galley = None;
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            galley = Some(layout(ui.painter(), ("^1Re^4d^7 Al", " [T]"), style()));
        });
        output.textures_delta.clear();
        let galley = galley.expect("laid out");
        assert_eq!(galley.text(), "Red Al [T]");
        let colors: Vec<_> = galley
            .job
            .sections
            .iter()
            .map(|part| part.format.color)
            .collect();
        assert_eq!(
            colors,
            [
                egui::Color32::RED,
                egui::Color32::from_rgb(0x50, 0x80, 0xFF),
                egui::Color32::WHITE,
            ]
        );
    }

    fn style() -> NameStyle {
        NameStyle {
            font: 14.0,
            ordinary: egui::Color32::WHITE,
            strength: 1.0,
        }
    }
}

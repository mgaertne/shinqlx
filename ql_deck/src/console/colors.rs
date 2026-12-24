//! Turns the colors of Quake and of ANSI escape sequences into colored text.

use alloc::vec::Vec;

use eframe::egui::text::LayoutJob;
use eframe::egui::{Color32, FontId, TextFormat, Theme};
use ql_zmq::quake_colors;

/// The parts of a line with their color, `None` for the color of ordinary text.
pub(crate) type Parts<'a> = Vec<(Option<Color32>, &'a str)>;

/// Parts of a line with Quake color codes. White stays the color of ordinary text, so that it can be read in
/// a light theme as well.
pub(crate) fn quake(line: &str) -> Parts<'_> {
    quake_colors::split_ql_colors(line)
        .into_iter()
        .map(|(code, text)| {
            let color = match code {
                "reset" | "^7" => None,
                _ => Some(
                    quake_colors::ql_rgb(code).map_or(Color32::GRAY, |(red, green, blue)| {
                        readable(Color32::from_rgb(red, green, blue))
                    }),
                ),
            };
            (color, text)
        })
        .collect()
}

/// Parts of a line with ANSI color sequences, as the stats summaries have them.
pub(crate) fn ansi(line: &str) -> Parts<'_> {
    let mut pieces = line.split("\x1b[");
    let plain = pieces.next().map(|text| (None, text));
    let colored = pieces.map(|piece| match piece.split_once('m') {
        Some((code, text)) => (ansi_color(code), text),
        None => (None, piece),
    });
    plain
        .into_iter()
        .chain(colored)
        .filter(|(_, text)| !text.is_empty())
        .collect()
}

fn ansi_color(code: &str) -> Option<Color32> {
    let color = match code {
        "30" => Color32::GRAY,
        "31" => Color32::from_rgb(0xE0, 0x50, 0x50),
        "32" => Color32::from_rgb(0x50, 0xB0, 0x50),
        "33" => Color32::from_rgb(0xC8, 0xA0, 0x20),
        "34" => Color32::from_rgb(0x60, 0x90, 0xE0),
        "35" => Color32::from_rgb(0xC0, 0x70, 0xC0),
        "36" => Color32::from_rgb(0x30, 0xA8, 0xB0),
        _ => {
            let mut channels = code.strip_prefix("38;2;")?.split(';').map(str::parse);
            let mut channel = || channels.next()?.ok();
            readable(Color32::from_rgb(channel()?, channel()?, channel()?))
        }
    };
    Some(color)
}

/// Pure blue is hard to read on a dark background.
fn readable(color: Color32) -> Color32 {
    if color == Color32::BLUE {
        Color32::from_rgb(0x50, 0x80, 0xFF)
    } else {
        color
    }
}

/// Darkens a color so that it can be read on a light background.
pub(crate) fn on_light(color: Color32) -> Color32 {
    let darker = |channel: u8| channel / 3 * 2;
    Color32::from_rgb(darker(color.r()), darker(color.g()), darker(color.b()))
}

/// One line of text in a fixed width font, without wrapping.
#[must_use]
pub(crate) fn job(parts: &Parts<'_>, font: &FontId, ordinary: Color32, theme: Theme) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    for (color, text) in parts {
        let color = color.map(|color| match theme {
            Theme::Dark => color,
            Theme::Light => on_light(color),
        });
        let format = TextFormat::simple(font.clone(), color.unwrap_or(ordinary));
        job.append(text, 0.0, format);
    }
    job
}

#[cfg(test)]
mod colors_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::plain("map", Vec::from([(None, "map")]))]
    #[case::colored("^1red^7 white", Vec::from([(Some(Color32::RED), "red"), (None, " white")]))]
    fn quake_codes_become_colors(#[case] line: &str, #[case] parts: Parts<'_>) {
        assert_eq!(quake(line), parts);
    }

    #[rstest]
    #[case::plain("map", Vec::from([(None, "map")]))]
    #[case::summary(
        "\x1b[38;2;255;0;0mAlice\x1b[0m connected",
        Vec::from([(Some(Color32::RED), "Alice"), (None, " connected")]),
    )]
    #[case::unknown("\x1b[99mx", Vec::from([(None, "x")]))]
    #[case::unfinished("a\x1b[3", Vec::from([(None, "a"), (None, "3")]))]
    fn ansi_sequences_become_colors(#[case] line: &str, #[case] parts: Parts<'_>) {
        assert_eq!(ansi(line), parts);
    }
}

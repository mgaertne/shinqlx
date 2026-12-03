//! The colors of the window, chosen so that text keeps a contrast of at least 4.5 to its background.

use eframe::egui::{self, Color32, Theme};
use ql_sqx::Team;

/// Makes ordinary and weak text stand out more than egui does by itself.
pub(crate) fn apply(context: &egui::Context) {
    for (theme, ordinary, weak) in [(Theme::Dark, 200, 170), (Theme::Light, 40, 80)] {
        context.style_mut_of(theme, |style| {
            style.visuals.widgets.noninteractive.fg_stroke.color = Color32::from_gray(ordinary);
            style.visuals.weak_text_color = Some(Color32::from_gray(weak));
            if theme == Theme::Dark {
                // Weak text has to stand out on a marked line as well.
                style.visuals.selection.bg_fill = Color32::from_rgb(0, 66, 94);
                style.visuals.error_fg_color = Color32::from_rgb(255, 105, 95);
            } else {
                style.visuals.error_fg_color = Color32::from_rgb(180, 20, 10);
            }
        });
    }
}

/// The background of the marked entry of a list whose entries have colors of their own.
#[must_use]
pub(crate) fn marked_fill(theme: Theme) -> Color32 {
    Color32::from_gray(match theme {
        Theme::Dark => 52,
        Theme::Light => 218,
    })
}

/// The color of a name in a list; those who are out are muted.
#[must_use]
pub(crate) fn name_color(team: Team, alive: bool, theme: Theme) -> Color32 {
    let [red, green, blue] = match (team, alive, theme) {
        (Team::Red, true, Theme::Dark) => [255, 130, 120],
        (Team::Blue, true, Theme::Dark) => [130, 175, 255],
        (Team::Red, false, Theme::Dark) => [200, 145, 140],
        (Team::Blue, false, Theme::Dark) => [140, 160, 200],
        (Team::Red, true, Theme::Light) => [170, 25, 15],
        (Team::Blue, true, Theme::Light) => [20, 65, 175],
        (Team::Red, false, Theme::Light) => [130, 80, 75],
        (Team::Blue, false, Theme::Light) => [75, 90, 130],
        (Team::Free | Team::Spectator, true, Theme::Dark) => [225, 225, 225],
        (Team::Free | Team::Spectator, false, Theme::Dark) => [165, 165, 165],
        (Team::Free | Team::Spectator, true, Theme::Light) => [30, 30, 30],
        (Team::Free | Team::Spectator, false, Theme::Light) => [90, 90, 90],
    };
    Color32::from_rgb(red, green, blue)
}

#[cfg(test)]
mod theme_tests {
    use rstest::rstest;

    use super::*;

    fn luminance(color: Color32) -> f32 {
        let linear = |channel: u8| {
            let channel = f32::from(channel) / 255.0;
            if channel <= 0.04045 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
    }

    fn contrast(one: Color32, other: Color32) -> f32 {
        let (one, other) = (luminance(one), luminance(other));
        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    }

    #[rstest]
    fn names_and_weak_text_can_be_read(#[values(Theme::Dark, Theme::Light)] theme: Theme) {
        let context = egui::Context::default();
        apply(&context);
        let visuals = context.style_of(theme).visuals.clone();
        let panel = visuals.panel_fill;
        for background in [panel, visuals.selection.bg_fill] {
            assert!(contrast(visuals.weak_text_color(), background) >= 4.5);
        }
        assert!(contrast(visuals.error_fg_color, panel) >= 4.5);
        for team in [Team::Red, Team::Blue, Team::Free] {
            for alive in [true, false] {
                let name = name_color(team, alive, theme);
                for background in [panel, marked_fill(theme)] {
                    let found = contrast(name, background);
                    assert!(found >= 4.5, "{team:?} {alive} on {background:?}: {found}");
                }
            }
        }
    }
}

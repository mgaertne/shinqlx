//! The score and the clock at the top of the picture.

use alloc::format;
use alloc::string::String;

use eframe::egui;
use ql_sqx::Team;
use ql_sqx::scene::{MatchClock, Standing};

use super::portrait;

const MARGIN: f32 = 6.0;
const HIGH: f32 = 22.0;
const CLOCK_WIDE: f32 = 70.0;
const WARNING: egui::Color32 = egui::Color32::from_rgb(255, 90, 70);

fn clock(clock: MatchClock) -> String {
    let minutes = |seconds: u64| format!("{}:{:02}", seconds / 60, seconds % 60);
    match clock {
        MatchClock::Warmup => "Warmup".into(),
        MatchClock::Running(passed) => minutes(passed.as_secs()),
        MatchClock::Overtime(passed) => format!("+{}", minutes(passed.as_secs())),
    }
}

/// What stands on either side of the clock, `None` for a place nobody holds.
fn sides(standing: &Standing, teams: bool) -> [Option<String>; 2] {
    core::array::from_fn(|place| {
        let score = standing.scores[place]?;
        let leader = standing.leaders[place].as_str();
        Some(match (teams, leader) {
            (true, _) | (false, "") => format!("{score}"),
            (false, _) if place == 0 => format!("{leader}  {score}"),
            (false, _) => format!("{score}  {leader}"),
        })
    })
}

/// Draws how the match stands, which in team games tells the teams by their colors.
pub(super) fn draw(painter: &egui::Painter, area: egui::Rect, standing: &Standing, teams: bool) {
    let unit = (area.height() / 480.0).min(area.width() / 640.0);
    let font = egui::FontId::proportional(15.0 * unit);
    let top = area.top() + MARGIN * unit;
    let text = |at: egui::Pos2, words: &str, color| {
        let shadow = at + egui::vec2(1.0, 1.0) * unit;
        let align = egui::Align2::CENTER_CENTER;
        painter.text(shadow, align, words, font.clone(), egui::Color32::BLACK);
        painter.text(at, align, words, font.clone(), color);
    };
    let middle = egui::Rect::from_center_size(
        egui::pos2(area.center().x, top + HIGH * unit / 2.0),
        egui::vec2(CLOCK_WIDE, HIGH) * unit,
    );
    painter.rect_filled(middle, 3.0, egui::Color32::from_black_alpha(130));
    text(
        middle.center(),
        &clock(standing.clock),
        egui::Color32::WHITE,
    );

    for (place, words) in sides(standing, teams).into_iter().enumerate() {
        let Some(words) = words else {
            continue;
        };
        let galley = painter.layout_no_wrap(words.clone(), font.clone(), egui::Color32::WHITE);
        let size = egui::vec2(
            (galley.size().x + 14.0 * unit).max(34.0 * unit),
            HIGH * unit,
        );
        let gap = 3.0 * unit;
        let left = if place == 0 {
            middle.left() - gap - size.x
        } else {
            middle.right() + gap
        };
        let side = egui::Rect::from_min_size(egui::pos2(left, top), size);
        let behind = match (teams, place) {
            (true, 0) => portrait::color(Team::Red).gamma_multiply(0.55),
            (true, _) => portrait::color(Team::Blue).gamma_multiply(0.55),
            (false, _) => egui::Color32::from_black_alpha(100),
        };
        painter.rect_filled(side, 3.0, behind);
        text(side.center(), &words, egui::Color32::WHITE);
    }

    if let Some(left) = standing.round_left {
        let below = egui::pos2(area.center().x, middle.bottom() + 12.0 * unit);
        text(below, &left.as_secs().to_string(), WARNING);
    }
}

#[cfg(test)]
mod scoreboard_tests {
    use core::time::Duration;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::warmup(MatchClock::Warmup, "Warmup")]
    #[case::running(MatchClock::Running(Duration::from_millis(65_900)), "1:05")]
    #[case::overtime(MatchClock::Overtime(Duration::from_secs(5)), "+0:05")]
    fn the_clock_tells_minutes_and_seconds(#[case] time: MatchClock, #[case] expected: &str) {
        assert_eq!(clock(time), expected);
    }

    #[rstest]
    #[case::teams(true, [Some("3"), None])]
    #[case::alone(false, [Some("Sarge  3"), None])]
    fn without_teams_the_leaders_are_named(
        #[case] teams: bool,
        #[case] expected: [Option<&str>; 2],
    ) {
        let standing = Standing {
            scores: [Some(3), None],
            leaders: ["Sarge".into(), "Keel".into()],
            clock: MatchClock::Warmup,
            round_left: None,
        };

        assert_eq!(
            sides(&standing, teams).each_ref().map(Option::as_deref),
            expected
        );
    }
}

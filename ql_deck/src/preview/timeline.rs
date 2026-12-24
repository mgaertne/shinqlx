//! The bar that shows the time of a recording, with its rounds and what happened marked on it.

use alloc::format;
use alloc::string::String;
use core::time::Duration;

use eframe::egui;
use ql_sqx::scene::Pause;

use super::moments::{Kind, Moment, Round};

const HEIGHT: f32 = 22.0;
/// How near the pointer has to be to a mark to tell what it stands for.
const NEAR: f32 = 4.0;

/// Minutes and seconds.
#[must_use]
pub(super) fn clock(time: Duration) -> String {
    let seconds = time.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// What the bar shows.
pub(super) struct Bar<'a> {
    pub(super) time: Duration,
    pub(super) length: Duration,
    pub(super) rounds: &'a [Round],
    pub(super) pauses: &'a [Pause],
    pub(super) moments: &'a [Moment<'a>],
    pub(super) section: Option<(Duration, Duration)>,
}

impl Bar<'_> {
    /// What the pointer rests on: the nearest mark within `near`, else the pause or round.
    fn tell(&self, time: Duration, near: Duration) -> String {
        let marked = self
            .moments
            .iter()
            .map(|moment| (moment.at.abs_diff(time), moment))
            .filter(|(distance, _)| *distance <= near)
            .min_by_key(|(distance, _)| *distance);
        if let Some((_, moment)) = marked {
            return format!("{}  {}", clock(moment.at), moment.text());
        }
        let paused = |pause: &Pause| (pause.from..=pause.to).contains(&time);
        if self.pauses.iter().any(paused) {
            return format!("{}  Pause", clock(time));
        }
        let round = self
            .rounds
            .iter()
            .find(|round| (round.from..=round.to).contains(&time));
        match round {
            Some(round) => format!("{}  Round {}", clock(time), round.number),
            None => clock(time),
        }
    }

    /// Draws the bar; returns the time the user points at while pressing.
    pub(super) fn show(&self, ui: &mut egui::Ui) -> Option<Duration> {
        let size = egui::vec2(ui.available_width(), HEIGHT);
        let (area, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        response.widget_info(|| {
            egui::WidgetInfo::slider(true, self.time.as_secs_f64(), "Time of the recording")
        });
        let whole = self.length.as_secs_f32().max(f32::EPSILON);
        let across =
            |time: Duration| area.left() + area.width() * (time.as_secs_f32() / whole).min(1.0);
        let between = |from: Duration, to: Duration| {
            egui::Rect::from_x_y_ranges(across(from)..=across(to), area.y_range())
        };
        let painter = ui.painter_at(area);
        let visuals = ui.visuals();
        painter.rect_filled(area, 3.0, visuals.extreme_bg_color);
        for (position, round) in self.rounds.iter().enumerate() {
            let strength = if position % 2 == 0 { 0.16 } else { 0.08 };
            let shade = visuals.strong_text_color().gamma_multiply(strength);
            painter.rect_filled(between(round.from, round.to), 0.0, shade);
        }
        for pause in self.pauses {
            let shade = visuals.warn_fg_color.gamma_multiply(0.35);
            painter.rect_filled(between(pause.from, pause.to), 0.0, shade);
        }
        let passed = between(Duration::ZERO, self.time);
        painter.rect_filled(passed, 3.0, visuals.selection.bg_fill.gamma_multiply(0.6));
        if let Some((from, to)) = self.section {
            let marked = between(from, to);
            let edge = egui::Stroke::new(2.0, visuals.warn_fg_color);
            painter.rect_filled(marked, 0.0, visuals.warn_fg_color.gamma_multiply(0.2));
            painter.vline(marked.left(), area.y_range(), edge);
            painter.vline(marked.right(), area.y_range(), edge);
        }
        for moment in self.moments {
            let x = across(moment.at);
            let top = area.top() + area.height() * moment.kind.indent();
            let color = mark_color(visuals, moment.kind);
            painter.vline(x, top..=area.bottom(), egui::Stroke::new(1.5, color));
        }
        painter.vline(
            across(self.time),
            area.y_range(),
            egui::Stroke::new(2.0, visuals.strong_text_color()),
        );
        let at = |position: egui::Pos2| {
            let part = ((position.x - area.left()) / area.width()).clamp(0.0, 1.0);
            self.length.mul_f32(part)
        };
        let chosen = response
            .interact_pointer_pos()
            .filter(|_| response.clicked() || response.dragged())
            .map(at);
        if let Some(position) = response.hover_pos() {
            let near = self.length.mul_f32((NEAR / area.width()).min(1.0));
            response.on_hover_text_at_pointer(self.tell(at(position), near));
        }
        chosen
    }
}

/// The color of a mark on the bar.
#[must_use]
pub(super) fn mark_color(visuals: &egui::Visuals, kind: Kind) -> egui::Color32 {
    kind.color().unwrap_or_else(|| visuals.weak_text_color())
}

#[cfg(test)]
mod timeline_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;
    use crate::preview::moments::Choice;
    use crate::preview::test_scenes;

    #[rstest]
    #[case(0, "0:00")]
    #[case(65, "1:05")]
    #[case(3600, "60:00")]
    fn times_are_written_in_minutes(#[case] seconds: u64, #[case] expected: &str) {
        assert_eq!(clock(Duration::from_secs(seconds)), expected);
    }

    #[rstest]
    #[case::on_a_mark(21, "0:20  Player 1 fragged Player 0")]
    #[case::in_a_round(40, "0:40  Round 3")]
    #[case::elsewhere(70, "1:10")]
    fn the_pointer_is_told_what_it_rests_on(#[case] seconds: u64, #[case] expected: &str) {
        let markers = [test_scenes::kill(20, 1, 0)];
        let moments = Choice::default().moments(&markers, &[], None);
        let rounds = [Round {
            number: 3,
            from: Duration::from_secs(10),
            to: Duration::from_secs(60),
        }];
        let bar = Bar {
            time: Duration::ZERO,
            length: Duration::from_secs(100),
            rounds: &rounds,
            pauses: &[],
            moments: &moments,
            section: None,
        };

        let told = bar.tell(Duration::from_secs(seconds), Duration::from_secs(2));

        assert_eq!(told, expected);
    }
}

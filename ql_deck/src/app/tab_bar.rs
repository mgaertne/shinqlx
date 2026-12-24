//! The row with the tabs, which can be dragged into another order.

use alloc::format;
use alloc::vec::Vec;

use eframe::egui;

use super::tabs::{Badge, Tabs};

/// What the user did with the tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    Show(usize),
    Close(usize),
    /// Put the tab at `from` before the one at `before`.
    Move {
        from: usize,
        before: usize,
    },
}

/// How the row of tabs is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Options {
    /// The tabs have a button to close them.
    pub(super) closable: bool,
    /// The shown tab has to be scrolled into view.
    pub(super) reveal: bool,
}

/// Draws the tabs.
pub(super) fn draw(ui: &mut egui::Ui, tabs: &Tabs, options: Options) -> Option<Choice> {
    let Options { closable, reveal } = options;
    let mut choice = None;
    let mut places = Vec::with_capacity(tabs.len());
    let mut dragged = None;
    for (position, (serial, title)) in tabs.titles().into_iter().enumerate() {
        if position > 0 {
            ui.separator();
        }
        ui.push_id(serial, |ui| {
            let shown = tabs.shown() == position;
            let badge = tabs.badge(position);
            if let Some(Badge { status, .. }) = badge {
                status.dot(ui);
            }
            let unread = !shown && badge.is_some_and(|badge| badge.unread);
            let text = egui::RichText::new(&title);
            let text = if unread {
                text.strong().underline()
            } else {
                text
            };
            let label = egui::Button::selectable(shown, text).sense(egui::Sense::click_and_drag());
            let label = ui.add(label);
            let label = if unread {
                label.on_hover_text("New messages")
            } else {
                label
            };
            if label.clicked() {
                choice = Some(Choice::Show(position));
            }
            if label.dragged() || label.drag_stopped() {
                dragged = Some((position, label.drag_stopped()));
            }
            let mut place = label.rect;
            if closable {
                let button = egui::Button::new("×").small().frame(false);
                let close = ui.add(button).on_hover_text(format!("Close {title}"));
                if close.clicked() {
                    choice = Some(Choice::Close(position));
                }
                place = place.union(close.rect);
            }
            if shown && reveal {
                ui.scroll_to_rect(place, None);
            }
            places.push(place);
        });
    }
    if let Some((from, dropped)) = dragged
        && let Some(pointer) = ui.ctx().pointer_interact_pos()
    {
        let before = places
            .iter()
            .filter(|place| place.center().x < pointer.x)
            .count();
        if dropped {
            choice = Some(Choice::Move { from, before });
        } else {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            mark(ui, &places, before);
        }
    }
    choice
}

/// Draws a line where the dragged tab would go.
fn mark(ui: &egui::Ui, places: &[egui::Rect], before: usize) {
    let gap = ui.spacing().item_spacing.x / 2.0;
    let line = places
        .get(before)
        .map(|place| (place.left() - gap, place.y_range()))
        .or_else(|| {
            places
                .last()
                .map(|place| (place.right() + gap, place.y_range()))
        });
    if let Some((x, height)) = line {
        let stroke = egui::Stroke::new(2.0, ui.visuals().selection.stroke.color);
        ui.painter().vline(x, height, stroke);
    }
}

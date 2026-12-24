//! The messages of the server inside the picture of a video, placed about where the game shows them.

use core::time::Duration;

use eframe::egui;
use ql_sqx::scene::{Message, MessageKind};

use super::portrait::Taken;
use super::talk::Talk;
use crate::console::colors;

const MARGIN: f32 = 8.0;

/// Where messages of some kinds appear, how long and how many of their lines.
#[derive(Debug, Clone, Copy)]
struct Place {
    kinds: &'static [MessageKind],
    linger: Duration,
    most: usize,
    align: egui::Align2,
}

const CONSOLE: Place = Place {
    kinds: &[MessageKind::Console],
    linger: Duration::from_secs(4),
    most: 5,
    align: egui::Align2::LEFT_TOP,
};
const CHAT: Place = Place {
    kinds: &[MessageKind::Chat, MessageKind::TeamChat, MessageKind::Tell],
    linger: Duration::from_secs(8),
    most: 6,
    align: egui::Align2::LEFT_BOTTOM,
};
const CENTER: Place = Place {
    kinds: &[MessageKind::Center],
    linger: Duration::from_secs(3),
    most: 4,
    align: egui::Align2::CENTER_TOP,
};

/// Draws what the choice of messages lets through at `time`, clear of what is `taken` already.
pub(super) fn draw(
    painter: &egui::Painter,
    (area, taken): (egui::Rect, Taken),
    (messages, talk): (&[Message], Talk),
    (time, followed): (Duration, Option<u8>),
) {
    for place in [CONSOLE, CHAT, CENTER] {
        let lines = talk.recent(
            messages,
            (time, place.linger),
            followed,
            (place.kinds, place.most),
        );
        let size = if place.align == egui::Align2::CENTER_TOP {
            18.0
        } else {
            14.0
        };
        let font = egui::FontId::proportional(size);
        let height = size + 4.0;
        let top = match place.align {
            egui::Align2::LEFT_BOTTOM => {
                area.bottom() - taken.bottom - MARGIN - height * lines.len() as f32
            }
            egui::Align2::CENTER_TOP => area.top() + area.height() * 0.2,
            _ => taken.top + MARGIN,
        };
        for (number, line) in lines.iter().enumerate() {
            let parts = colors::quake(line);
            let job = colors::job(&parts, &font, egui::Color32::WHITE, egui::Theme::Dark);
            let galley = painter.layout_job(job);
            let left = match place.align {
                egui::Align2::CENTER_TOP => area.center().x - galley.size().x / 2.0,
                egui::Align2::LEFT_BOTTOM => area.left() + taken.left + MARGIN,
                _ => area.left() + MARGIN,
            };
            let position = egui::pos2(left, top + height * number as f32);
            let behind = egui::Rect::from_min_size(position, galley.size()).expand(2.0);
            painter.rect_filled(behind, 2.0, egui::Color32::from_black_alpha(110));
            painter.galley(position, galley, egui::Color32::WHITE);
        }
    }
}

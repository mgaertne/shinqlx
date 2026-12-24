//! What the server told the players, up to the time shown.

use alloc::format;
use alloc::vec::Vec;
use core::time::Duration;

use eframe::egui;
use ql_sqx::scene::{Message, MessageKind};

use super::timeline;
use crate::console::colors;

/// Which messages are shown. Team chat and tells are private, so they are only shown on request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Talk {
    pub(super) chat: bool,
    pub(super) team_chat: bool,
    pub(super) tells: bool,
    pub(super) console: bool,
    pub(super) center: bool,
    /// Only what the followed player got.
    pub(super) own: bool,
}

impl Default for Talk {
    fn default() -> Self {
        Self {
            chat: true,
            team_chat: false,
            tells: false,
            console: true,
            center: true,
            own: true,
        }
    }
}

fn label(kind: MessageKind) -> &'static str {
    match kind {
        MessageKind::Chat => "chat",
        MessageKind::TeamChat => "team",
        MessageKind::Tell => "tell",
        MessageKind::Console => "console",
        MessageKind::Center => "center",
    }
}

impl Talk {
    fn allows(self, message: &Message, followed: Option<u8>) -> bool {
        let wanted = match message.kind {
            MessageKind::Chat => self.chat,
            MessageKind::TeamChat => self.team_chat,
            MessageKind::Tell => self.tells,
            MessageKind::Console => self.console,
            MessageKind::Center => self.center,
        };
        wanted
            && followed
                .filter(|_| self.own)
                .is_none_or(|client| message.reached(client))
    }

    /// The lines of the shown messages up to `time`.
    fn lines(
        self,
        messages: &[Message],
        time: Duration,
        followed: Option<u8>,
    ) -> Vec<(&Message, &str)> {
        let reached = messages.partition_point(|message| message.at <= time);
        messages[..reached]
            .iter()
            .filter(|message| self.allows(message, followed))
            .flat_map(|message| message.text.lines().map(move |line| (message, line)))
            .collect()
    }

    /// The last `most` lines of messages of these kinds that are not older than `linger` at `time`.
    pub(super) fn recent<'a>(
        self,
        messages: &'a [Message],
        (time, linger): (Duration, Duration),
        followed: Option<u8>,
        (kinds, most): (&[MessageKind], usize),
    ) -> Vec<&'a str> {
        let oldest = time.saturating_sub(linger);
        let old = messages.partition_point(|message| message.at < oldest);
        let lines: Vec<&str> = self
            .lines(&messages[old..], time, followed)
            .into_iter()
            .filter(|(message, _)| kinds.contains(&message.kind))
            .map(|(_, line)| line)
            .collect();
        lines[lines.len().saturating_sub(most)..].to_vec()
    }

    fn choices(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.strong("Messages");
            ui.checkbox(&mut self.chat, "Chat");
            ui.checkbox(&mut self.team_chat, "Team chat");
            ui.checkbox(&mut self.tells, "Tells");
            ui.checkbox(&mut self.console, "Console");
            ui.checkbox(&mut self.center, "Center prints");
            ui.separator();
            ui.checkbox(&mut self.own, "Only the followed player's")
                .on_hover_text("With the free camera every message is shown");
        });
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        messages: &[Message],
        time: Duration,
        followed: Option<u8>,
    ) {
        self.choices(ui);
        let lines = self.lines(messages, time, followed);
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        let height = ui.text_style_height(&egui::TextStyle::Monospace);
        egui::ScrollArea::both()
            .id_salt("talk")
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show_rows(ui, height, lines.len(), |ui, shown| {
                for &(message, line) in lines.get(shown).unwrap_or_default() {
                    let visuals = ui.visuals();
                    let start = format!(
                        "{:>6} {:<8}",
                        timeline::clock(message.at),
                        label(message.kind)
                    );
                    let mut parts = colors::quake(line);
                    parts.insert(0, (Some(visuals.weak_text_color()), &start));
                    let job = colors::job(
                        &parts,
                        &font,
                        visuals.text_color(),
                        egui::Theme::from_dark_mode(visuals.dark_mode),
                    );
                    ui.add(egui::Label::new(job).extend());
                }
            });
    }
}

#[cfg(test)]
mod talk_tests {
    use alloc::string::String;
    use alloc::vec::Vec;

    use pretty_assertions::assert_eq;
    use ql_sqx::scene::Recipients;

    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn message(second: u32, kind: MessageKind, to: Option<u8>, text: &str) -> Message {
        Message {
            at: SECOND * second,
            kind,
            recipients: to.map_or(Recipients::All, |client| {
                Recipients::Clients(Vec::from([client]))
            }),
            text: text.into(),
        }
    }

    fn messages() -> [Message; 5] {
        [
            message(1, MessageKind::Chat, None, "hello"),
            message(2, MessageKind::TeamChat, Some(0), "team"),
            message(3, MessageKind::Tell, Some(0), "tell"),
            message(4, MessageKind::Console, Some(1), "two\nlines"),
            message(9, MessageKind::Chat, None, "later"),
        ]
    }

    fn texts(talk: Talk, followed: Option<u8>) -> Vec<String> {
        talk.lines(&messages(), SECOND * 5, followed)
            .into_iter()
            .map(|(_, line)| line.into())
            .collect()
    }

    #[test]
    fn team_chat_and_tells_are_hidden_at_first() {
        assert_eq!(texts(Talk::default(), None), ["hello", "two", "lines"]);
    }

    #[test]
    fn a_video_shows_only_the_latest_lines_of_the_wanted_kinds() {
        let kinds = [MessageKind::Chat, MessageKind::Console];
        let messages = messages();
        let recent = |linger, most| {
            Talk::default().recent(
                &messages,
                (SECOND * 5, SECOND * linger),
                None,
                (&kinds, most),
            )
        };

        assert_eq!(recent(10, 5), ["hello", "two", "lines"]);
        assert_eq!(recent(10, 1), ["lines"]);
        assert_eq!(recent(3, 5), ["two", "lines"]);
    }

    #[test]
    fn the_followed_player_only_sees_what_reached_them() {
        let all = Talk {
            team_chat: true,
            tells: true,
            ..Talk::default()
        };

        assert_eq!(texts(all, Some(0)), ["hello", "team", "tell"]);
        assert_eq!(texts(all, Some(1)), ["hello", "two", "lines"]);
        assert_eq!(
            texts(Talk { own: false, ..all }, Some(1)),
            ["hello", "team", "tell", "two", "lines"]
        );
    }
}

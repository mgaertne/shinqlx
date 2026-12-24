//! What the server told the players.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::time::Duration;

/// What kind of message the server sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageKind {
    /// Chat that everyone can read.
    Chat,
    /// Chat of a team.
    TeamChat,
    /// A message from one player to another.
    Tell,
    /// A line of the console.
    Console,
    /// Text in the middle of the screen.
    Center,
}

/// Who got a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recipients {
    /// Every client.
    All,
    /// These client numbers.
    Clients(Vec<u8>),
}

/// A message of the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// The time since the begin of the recording.
    pub at: Duration,
    /// The kind of message.
    pub kind: MessageKind,
    /// Who got it.
    pub recipients: Recipients,
    /// The text with its color codes, without the line break at the end.
    pub text: String,
}

impl Message {
    /// Whether the client got this message.
    #[must_use]
    pub fn reached(&self, client: u8) -> bool {
        match &self.recipients {
            Recipients::All => true,
            Recipients::Clients(clients) => clients.contains(&client),
        }
    }
}

/// The text of a command like `print "…"`, `None` for commands that say nothing to anyone.
fn parse(command: &[u8]) -> Option<(MessageKind, String)> {
    let space = command.iter().position(|&byte| byte == b' ')?;
    let (name, argument) = command.split_at(space);
    let kind = match name {
        b"chat" if crate::is_tell(command) => MessageKind::Tell,
        b"chat" => MessageKind::Chat,
        b"tchat" => MessageKind::TeamChat,
        b"print" => MessageKind::Console,
        b"cp" => MessageKind::Center,
        _ => return None,
    };
    let argument = String::from_utf8_lossy(&argument[1..]);
    let argument = argument.trim_end();
    let argument = argument.strip_prefix('"').map_or(argument, |quoted| {
        quoted.strip_suffix('"').unwrap_or(quoted)
    });
    let argument = match kind {
        MessageKind::Chat | MessageKind::TeamChat | MessageKind::Tell => without_number(argument),
        MessageKind::Console | MessageKind::Center => argument,
    };
    let text: String = argument
        .chars()
        .filter(|&character| character == '\n' || !character.is_control())
        .collect();
    let text = text.trim_end();
    (!text.is_empty()).then(|| (kind, text.into()))
}

/// Chat starts with the client number of the speaker in two digits.
fn without_number(chat: &str) -> &str {
    match chat.split_once(' ') {
        Some((number, text)) if number.len() == 2 && number.bytes().all(|b| b.is_ascii_digit()) => {
            text
        }
        _ => chat,
    }
}

/// Collects the messages; the server sends one command to each of its recipients.
#[derive(Debug, Default)]
pub(crate) struct Messages {
    pub(crate) list: Vec<Message>,
    last_command: Vec<u8>,
}

impl Messages {
    pub(crate) fn take(&mut self, at: Duration, recipient: Option<u8>, command: Vec<u8>) {
        let Some((kind, text)) = parse(&command) else {
            return;
        };
        if let Some(client) = recipient
            && command == self.last_command
            && let Some(Message {
                at: last_at,
                recipients: Recipients::Clients(clients),
                ..
            }) = self.list.last_mut()
            && *last_at == at
            && !clients.contains(&client)
        {
            clients.push(client);
            return;
        }
        self.list.push(Message {
            at,
            kind,
            recipients: recipient
                .map_or(Recipients::All, |client| Recipients::Clients(vec![client])),
            text,
        });
        self.last_command = command;
    }
}

#[cfg(test)]
mod message_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::chat("chat \"06 Razor^7: ^2hi\"", MessageKind::Chat, "Razor^7: ^2hi")]
    #[case::team(
        "tchat \"00 \u{19}(Al^7\u{19})\u{19}: ^5go\"",
        MessageKind::TeamChat,
        "(Al^7): ^5go"
    )]
    #[case::tell(
        "chat \"00 \u{19}[Al^7\u{19}]\u{19}: ^6psst\"",
        MessageKind::Tell,
        "[Al^7]: ^6psst"
    )]
    #[case::console("print \"Al^7 connected\n\"", MessageKind::Console, "Al^7 connected")]
    #[case::center("cp \"Fight!\nNow\"", MessageKind::Center, "Fight!\nNow")]
    fn what_is_said_is_taken_out_of_the_command(
        #[case] command: &str,
        #[case] kind: MessageKind,
        #[case] text: &str,
    ) {
        assert_eq!(parse(command.as_bytes()), Some((kind, text.into())));
    }

    #[rstest]
    #[case::scores("scores 1 2 3")]
    #[case::empty("print \"\n\"")]
    #[case::alone("map_restart")]
    fn other_commands_say_nothing(#[case] command: &str) {
        assert_eq!(parse(command.as_bytes()), None);
    }

    #[test]
    fn one_message_to_several_clients_is_told_once() {
        let mut messages = Messages::default();
        let hi = || b"chat \"hi\"".to_vec();
        for recipient in [0, 1, 1] {
            messages.take(Duration::ZERO, Some(recipient), hi());
        }
        messages.take(Duration::from_secs(1), Some(2), hi());
        messages.take(Duration::from_secs(1), None, hi());

        let recipients: Vec<_> = messages
            .list
            .iter()
            .map(|message| message.recipients.clone())
            .collect();

        assert_eq!(
            recipients,
            [
                Recipients::Clients(vec![0, 1]),
                Recipients::Clients(vec![1]),
                Recipients::Clients(vec![2]),
                Recipients::All,
            ]
        );
        assert!(messages.list[0].reached(1) && !messages.list[0].reached(2));
        assert!(messages.list[3].reached(60));
    }
}

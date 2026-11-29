//! The layouts of `client_t`, `msg_t` and `netchan_buffer_t` are taken from the instructions of the engine that use their fields.
//!
//! After an update of the dedicated server, compare the structures with the new binary:
//!
//! ```text
//! QL_ENGINE=/path/to/qzeroded.x64 cargo test --lib engine_layout -- --include-ignored
//! ```
//!
//! A field that has moved is reported with its old and new offset. An instruction sequence that is no longer found
//! was compiled differently: search the disassembly (`objdump -d -M intel`) for its new form.

use core::mem::offset_of;

use super::prelude::*;

/// A sequence of instructions that occurs once in the engine.
struct Anchor {
    site: &'static str,
    /// Bytes in hexadecimal; `??` is any byte, `<4>` and `<1>` are numbers of that many bytes to compare.
    code: &'static str,
    /// What the numbers have to be, in their order.
    numbers: &'static [(&'static str, usize)],
}

#[derive(Clone, Copy)]
enum Token {
    Byte(u8),
    Any,
    Number(usize),
}

fn tokens(code: &str) -> Vec<Token> {
    code.split_whitespace()
        .map(|word| match word {
            "??" => Token::Any,
            "<4>" => Token::Number(4),
            "<1>" => Token::Number(1),
            byte => Token::Byte(u8::from_str_radix(byte, 16).expect("a hexadecimal byte")),
        })
        .collect()
}

fn width(token: &Token) -> usize {
    match token {
        Token::Number(width) => *width,
        Token::Byte(_) | Token::Any => 1,
    }
}

/// The numbers of the sequence, if it starts at the beginning of `code`.
fn numbers_at(code: &[u8], pattern: &[Token]) -> Option<Vec<usize>> {
    let mut rest = code;
    let mut numbers = Vec::new();
    for token in pattern {
        let (here, behind) = rest.split_at_checked(width(token))?;
        match token {
            Token::Byte(byte) if here != [*byte] => return None,
            Token::Byte(_) | Token::Any => {}
            Token::Number(_) => numbers.push(
                here.iter()
                    .rev()
                    .fold(0, |number, &byte| (number << 8) | usize::from(byte)),
            ),
        }
        rest = behind;
    }
    Some(numbers)
}

fn differences(engine: &[u8], anchor: &Anchor) -> Vec<String> {
    let pattern = tokens(anchor.code);
    let mut found: Vec<Vec<usize>> = (0..engine.len())
        .filter_map(|start| numbers_at(&engine[start..], &pattern))
        .collect();
    found.dedup();
    match found.as_slice() {
        [] => vec![format!("{}: not found", anchor.site)],
        [numbers] => anchor
            .numbers
            .iter()
            .zip(numbers)
            .filter(|((_, expected), number)| expected != *number)
            .map(|((name, expected), number)| {
                format!(
                    "{}: {name} is {expected:#x} here and {number:#x} in the engine",
                    anchor.site
                )
            })
            .collect(),
        _ => vec![format!("{}: found with different numbers", anchor.site)],
    }
}

macro_rules! client {
    ($($field:tt)+) => {
        (stringify!($($field)+), offset_of!(client_t, $($field)+))
    };
}

macro_rules! frame {
    ($field:ident) => {
        (
            stringify!(frames.$field),
            offset_of!(client_t, frames) + offset_of!(clientSnapshot_t, $field),
        )
    };
}

macro_rules! message {
    ($field:ident) => {
        (stringify!(msg.$field), offset_of!(msg_t, $field))
    };
}

macro_rules! buffer {
    ($($field:tt)+) => {
        (stringify!($($field)+), offset_of!(netchan_buffer_t, $($field)+))
    };
}

const ANCHORS: &[Anchor] = &[
    Anchor {
        site: "a client is primed",
        code: "48 8d b3 <4> 31 c0 bf ?? ?? ?? ?? e8 ?? ?? ?? ?? c7 03 02 00 00 00 8b 05 ?? ?? ?? ?? \
               c7 83 <4> ff ff ff ff 89 83 <4> 89 83 <4> 89 83 <4>",
        numbers: &[
            client!(name),
            client!(gamestateMessageNum),
            client!(nextSnapshotTime),
            client!(lastPacketTime),
            client!(lastConnectTime),
        ],
    },
    Anchor {
        site: "a client connects",
        code: "48 89 b3 <4> e8 ?? ?? ?? ?? 48 8d 7c 24 40 48 89 c2 be ?? ?? ?? ?? e8 ?? ?? ?? ?? \
               48 8d 83 <4> 48 8d 7b <1> 48 8d 74 24 40 ba <4> 48 89 83 <4>",
        numbers: &[
            client!(steam_id),
            client!(netchan_start_queue),
            client!(userinfo),
            ("MAX_INFO_STRING", MAX_INFO_STRING as usize),
            client!(netchan_end_queue),
        ],
    },
    Anchor {
        site: "a client command arrives",
        code: "8b 83 <4> 8d 50 c0 39 d1 0f 8c ?? ?? ?? ?? 8b 05 ?? ?? ?? ?? 44 39 e0 0f 84 ?? ?? ?? ?? \
               80 bb <4> 00 0f 84 ?? ?? ?? ?? 4c 8d ab <4> 4c 8d b3 <4>",
        numbers: &[
            client!(reliableSequence),
            client!(downloadName),
            client!(name),
            client!(lastClientCommandString),
        ],
    },
    Anchor {
        site: "the number of a client command is compared",
        code: "44 3b a3 <4> 49 89 c7",
        numbers: &[client!(lastClientCommand)],
    },
    Anchor {
        site: "an acknowledge out of range is reset",
        code: "89 83 <4> 48 83 c4 08 5b 5d 41 5c 41 5d 41 5e",
        numbers: &[client!(reliableAcknowledge)],
    },
    Anchor {
        site: "client commands are checked for flooding",
        code: "f3 0f 58 83 <4> 89 d1 2b 8b <4> 89 93 <4>",
        numbers: &[
            client!(floodCount),
            client!(floodCheckTime),
            client!(floodCheckTime),
        ],
    },
    Anchor {
        site: "the frame of a snapshot is chosen",
        code: "8b 87 <4> 83 e0 1f 85 f6 48 8d 04 c0 48 8d 04 c0 48 8d 84 c7 <4>",
        numbers: &[client!(netchan.outgoingSequence), client!(frames)],
    },
    Anchor {
        site: "the pings are calculated",
        code: "c7 83 <4> e7 03 00 00 41 83 c4 01 49 81 c5 <4>",
        numbers: &[client!(ping), ("size of client_t", size_of::<client_t>())],
    },
    Anchor {
        site: "the entity of a client is looked at",
        code: "83 3b 04 75 ?? 48 8b 93 <4> 48 85 d2",
        numbers: &[client!(gentity)],
    },
    Anchor {
        site: "the round trips of the frames are added",
        code: "8b b4 0b <4> 85 f6 7e ?? 2b b4 0b <4> 41 83 c0 01 01 f0 48 81 c1 <4> 48 81 f9 <4>",
        numbers: &[
            frame!(messageAcked),
            frame!(messageSent),
            ("size of clientSnapshot_t", size_of::<clientSnapshot_t>()),
            (
                "size of frames",
                size_of::<clientSnapshot_t>() * PACKET_BACKUP as usize,
            ),
        ],
    },
    Anchor {
        site: "a snapshot is sent",
        code: "8b 86 <4> 8b 57 14 83 e0 1f 48 8d 04 c0 48 8d 04 c0 4c 8d 24 c6 41 89 94 24 <4>",
        numbers: &[client!(netchan.outgoingSequence), frame!(messageSize)],
    },
    Anchor {
        site: "the loopback client is exempt from the rate",
        code: "83 bb <4> 02 0f 84 ?? ?? ?? ?? 48 8b 05",
        numbers: &[client!(netchan.remoteAddress.type_)],
    },
    Anchor {
        site: "the next snapshot is scheduled",
        code: "f3 0f 2a 83 <4> 8b 55 14 b8 dc 05 00 00 f3 0f 10 51 48 81 fa dc 05 00 00 f3 0f 59 c2 \
               0f 4e c2 83 c0 30 69 c0 e8 03 00 00 f3 0f 2c f0 f3 0f 2a 83 <4> f3 0f 59 c2 99 f7 fe \
               f3 0f 2a c8 0f 2f c1 77 ?? c7 83 <4>",
        numbers: &[client!(rate), client!(snapshotMsec), client!(rateDelayed)],
    },
    Anchor {
        site: "silent clients are counted",
        code: "8b 83 <4> 83 c0 01 83 f8 05 89 83 <4>",
        numbers: &[client!(timeoutCount), client!(timeoutCount)],
    },
    Anchor {
        site: "silent clients are found",
        code: "44 8b 93 <4> 45 85 d2 45 0f 45 e6 44 3b bb <4>",
        numbers: &[
            client!(netchan.remoteAddress.type_),
            client!(lastPacketTime),
        ],
    },
    Anchor {
        site: "fragments are sent",
        code: "8b 83 <4> 85 c0 74 ?? 48 8b 15 ?? ?? ?? ?? f3 0f 2a 83 <4> 8b 83 <4> 2b 83 <4>",
        numbers: &[
            client!(netchan.unsentFragments),
            client!(rate),
            client!(netchan.unsentLength),
            client!(netchan.unsentFragmentStart),
        ],
    },
    Anchor {
        site: "the pure state is set",
        code: "c7 83 <4> 01 00 00 00 c7 83 <4> 00 00 00 00 c7 83 <4> ff ff ff ff",
        numbers: &[
            client!(gotCP),
            client!(pureAuthentic),
            client!(nextSnapshotTime),
        ],
    },
    Anchor {
        site: "a client enters the world",
        code: "c7 83 <4> ff ff ff ff 48 2b 3d ?? ?? ?? ?? 89 83 <4> 49 8b 04 24 48 c1 ff 03 48 89 83 <4>",
        numbers: &[
            client!(deltaMessage),
            client!(nextSnapshotTime),
            client!(lastUsercmd),
        ],
    },
    Anchor {
        site: "a client moves",
        code: "8b 87 <4> 89 87 <4> 4c 89 f7",
        numbers: &[client!(messageAcknowledge), client!(deltaMessage)],
    },
    Anchor {
        site: "a client reconnects",
        code: "44 39 ab <4> 74 ?? 66 39 ab <4>",
        numbers: &[client!(netchan.qport), client!(netchan.remoteAddress.port)],
    },
    Anchor {
        site: "a message is copied",
        code: "ba <4> e8 ?? ?? ?? ?? 49 89 6c 24 <1> 48 63 53 <1> 48 89 ef 48 8b 73 <1>",
        numbers: &[
            ("size of msg_t", size_of::<msg_t>()),
            message!(data),
            message!(cursize),
            message!(data),
        ],
    },
    Anchor {
        site: "a message is cleared",
        code: "c7 47 <1> 00 00 00 00 c7 07 00 00 00 00 c7 47 <1> 00 00 00 00 c3",
        numbers: &[message!(cursize), message!(bit)],
    },
    Anchor {
        site: "a message is read without compression",
        code: "c7 47 <1> 00 00 00 00 c7 47 <1> 00 00 00 00 c7 47 <1> 01 00 00 00 c3",
        numbers: &[message!(readcount), message!(bit), message!(oob)],
    },
    Anchor {
        site: "the room in a message is checked",
        code: "8b 47 <1> 2b 47 <1> 01 15 ?? ?? ?? ?? 83 f8 03",
        numbers: &[message!(maxsize), message!(cursize)],
    },
    Anchor {
        site: "a message is queued for later",
        code: "bf <4> e8 ?? ?? ?? ?? 48 8d 70 <1> 49 89 c4 48 89 c7 48 89 d9 ba <4> e8 ?? ?? ?? ?? \
               49 c7 84 24 <4>",
        numbers: &[
            ("size of netchan_buffer_t", size_of::<netchan_buffer_t>()),
            buffer!(msgBuffer),
            ("NETCHAN_MSGLEN", NETCHAN_MSGLEN as usize),
            buffer!(next),
        ],
    },
    Anchor {
        site: "a queued message is sent",
        code: "48 8b 55 <1> 4c 89 e7 e8 ?? ?? ?? ?? 48 8b 85 <4>",
        numbers: &[buffer!(msg.data), buffer!(next)],
    },
];

#[test]
fn the_client_structure_keeps_the_measured_layout() {
    let offsets = [
        offset_of!(client_t, gentity),
        offset_of!(client_t, name),
        offset_of!(client_t, downloadName),
        offset_of!(client_t, lastPacketTime),
        offset_of!(client_t, frames),
        offset_of!(client_t, rate),
        offset_of!(client_t, netchan),
        offset_of!(client_t, netchan.remoteAddress.type_),
        offset_of!(client_t, steam_id),
        size_of::<client_t>(),
    ];

    assert_eq!(
        offsets,
        [
            0x10840, 0x10848, 0x10870, 0x118c0, 0x118d4, 0x169d8, 0x169e8, 0x169f0, 0x26a70,
            0x26a78
        ]
    );
}

#[test]
fn the_message_structures_keep_the_measured_layout() {
    let offsets = [
        offset_of!(msg_t, overflowed),
        offset_of!(msg_t, data),
        offset_of!(msg_t, maxsize),
        offset_of!(msg_t, cursize),
        size_of::<msg_t>(),
        offset_of!(netchan_buffer_t, next),
        size_of::<netchan_buffer_t>(),
    ];

    assert_eq!(offsets, [0, 0x8, 0x10, 0x14, 0x20, 0x8020, 0x8028]);
}

#[test]
fn moved_and_missing_sequences_are_reported() {
    let anchor = Anchor {
        site: "here",
        code: "aa <4> ?? <1>",
        numbers: &[("far", 0x0102), ("near", 7)],
    };

    assert!(differences(&[0, 0xaa, 2, 1, 0, 0, 9, 7], &anchor).is_empty());
    assert_eq!(
        differences(&[0xaa, 3, 1, 0, 0, 9, 7], &anchor),
        ["here: far is 0x102 here and 0x103 in the engine"]
    );
    assert_eq!(differences(&[0xaa, 2, 1], &anchor), ["here: not found"]);
}

#[test]
fn every_number_of_an_anchor_has_an_expectation() {
    for anchor in ANCHORS {
        let numbers = tokens(anchor.code)
            .iter()
            .filter(|token| matches!(token, Token::Number(_)))
            .count();

        assert_eq!(numbers, anchor.numbers.len(), "{}", anchor.site);
    }
}

#[test]
#[ignore = "reads the engine binary named by QL_ENGINE"]
fn the_structures_match_the_engine() {
    let path = std::env::var_os("QL_ENGINE").expect("QL_ENGINE names the engine binary");
    let engine = std::fs::read(path).expect("the engine binary can be read");

    let differences: Vec<String> = ANCHORS
        .iter()
        .flat_map(|anchor| differences(&engine, anchor))
        .collect();

    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

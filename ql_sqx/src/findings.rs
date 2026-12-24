//! Findings in a recording for the admins who review it: moments worth a look, with what was
//! measured. They are hints for a human, never a verdict.

mod afk;
mod connection;
mod game;
mod rail;
mod team_damage;
#[cfg(test)]
mod test_recording;
mod tracking;

use alloc::vec::Vec;
use core::fmt;
use core::time::Duration;
use std::io::Read;

use crate::{ArchiveError, ArchiveReader, Event, Record, Stay};

/// From when on something is reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thresholds {
    /// How long a player stays without any input while alive in a running round.
    pub afk: Duration,
    /// The damage a player does to team mates, telefrags aside.
    pub team_damage: u32,
    /// The pause between two commands of a playing player that counts as a gap.
    pub gap: Duration,
    /// The number of gaps of one player.
    pub gaps: u32,
    /// The number of railgun hits fired in the first command that aimed at the target.
    pub rail_first_command_hits: u32,
    /// The share of these hits among all railgun hits of the player, in percent.
    pub rail_first_command_percent: u32,
    /// The number of firing frames with a hitscan weapon a player needs to be compared with the others.
    pub tracking_frames: u32,
    /// The share of these frames with the view on an enemy, in percent.
    pub tracking_percent: u32,
    /// How many times the average share of the other players the share has to be.
    pub tracking_factor: u32,
}

impl Default for Thresholds {
    /// Values that a corpus of 81 matches of human players never or very rarely reaches.
    fn default() -> Self {
        Self {
            afk: Duration::from_secs(15),
            team_damage: 100,
            gap: Duration::from_millis(100),
            gaps: 5,
            rail_first_command_hits: 6,
            rail_first_command_percent: 25,
            tracking_frames: 300,
            tracking_percent: 15,
            tracking_factor: 3,
        }
    }
}

/// Which parts of a recording are looked at.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Scope {
    /// Only the running match.
    #[default]
    Match,
    /// The running match and the warmup.
    MatchAndWarmup,
}

/// What was found about a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum FindingKind {
    /// The player made no input at all for a while, alive in a running round.
    Afk {
        /// The longest of these times.
        longest: Duration,
    },
    /// The player hurt team mates.
    TeamDamage {
        /// The health and armor team mates lost, overkill included.
        damage: u32,
    },
    /// The commands of the player paused again and again.
    Connection {
        /// How often.
        gaps: u32,
        /// The longest pause.
        longest: Duration,
    },
    /// The player fired railgun hits in the very first command that aimed at the target.
    RailFirstCommand {
        /// The number of such hits.
        first: u32,
        /// All railgun hits whose aim could be followed.
        hits: u32,
    },
    /// The view of the player stayed on an enemy while firing a hitscan weapon far more often than
    /// the one of the other players.
    Tracking {
        /// The firing frames with the view on the nearest enemy.
        on_target: u32,
        /// All firing frames with a hitscan weapon.
        firing: u32,
        /// The average share of the other players, in percent.
        others_percent: u32,
    },
}

impl FindingKind {
    /// A short name, like `afk`.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Afk { .. } => "afk",
            Self::TeamDamage { .. } => "team_damage",
            Self::Connection { .. } => "connection",
            Self::RailFirstCommand { .. } => "rail_first_command",
            Self::Tracking { .. } => "tracking",
        }
    }

    /// Whether this hints at a broken rule, rather than telling what happened.
    #[must_use]
    pub fn is_suspicion(&self) -> bool {
        matches!(self, Self::RailFirstCommand { .. } | Self::Tracking { .. })
    }
}

impl fmt::Display for FindingKind {
    /// What was measured, without the player, like `no input, longest 16 s`.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Afk { longest } => write!(formatter, "no input, longest {} s", longest.as_secs()),
            Self::TeamDamage { damage } => write!(formatter, "hurt team mates by {damage}"),
            Self::Connection { gaps, longest } => write!(
                formatter,
                "{gaps} gaps in the commands, longest {} ms",
                longest.as_millis()
            ),
            Self::RailFirstCommand { first, hits } => write!(
                formatter,
                "{first} of {hits} railgun hits in the first command on the target"
            ),
            Self::Tracking {
                on_target,
                firing,
                others_percent,
            } => write!(
                formatter,
                "view on an enemy in {on_target} of {firing} firing frames ({} %), the others {others_percent} %",
                u64::from(*on_target) * 100 / u64::from((*firing).max(1))
            ),
        }
    }
}

/// Something found about one stay of a player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Whom it is about.
    pub stay: Stay,
    /// What was found.
    pub kind: FindingKind,
    /// The moments to look at, as the time since the begin of the recording, in order.
    pub moments: Vec<Duration>,
}

/// Reads a whole recording and tells what reaches the thresholds, in the order of the first moments.
pub fn find<R: Read>(
    mut recording: ArchiveReader<R>,
    thresholds: &Thresholds,
    scope: Scope,
) -> Result<Vec<Finding>, ArchiveError> {
    let mut game = game::Game::new(scope);
    let mut afk = afk::Afk::default();
    let mut connection = connection::Connection::default();
    let mut team_damage = team_damage::TeamDamage::default();
    let mut rail = rail::Rail::default();
    let mut tracking = tracking::Tracking::default();
    while let Some(record) = recording.next_record()? {
        if let Record::Event(Event::PlayerLeft { client }) = record {
            afk.left(&game, client);
            connection.left(client);
            rail.left(client);
        }
        game.record(&record);
        match &record {
            Record::Event(Event::Frame(frame)) => {
                rail.frame(&game);
                tracking.frame(&game, frame);
            }
            Record::Event(Event::Inputs(inputs)) => {
                for input in inputs {
                    afk.command(&game, input);
                    connection.command(&game, input, thresholds.gap);
                    rail.command(input);
                }
            }
            Record::Event(Event::Shot(shot)) => rail.shot(&game, shot),
            Record::Event(Event::Damage(damage)) => {
                team_damage.damage(&game, damage);
                rail.damage(damage);
            }
            _ => {}
        }
    }
    afk.finish(&game);
    let mut findings: Vec<Finding> = afk
        .findings(&game, thresholds.afk)
        .chain(connection.findings(&game, thresholds.gaps))
        .chain(team_damage.findings(&game, thresholds.team_damage))
        .chain(rail.findings(
            &game,
            thresholds.rail_first_command_hits,
            thresholds.rail_first_command_percent,
        ))
        .chain(tracking.findings(
            &game,
            thresholds.tracking_frames,
            thresholds.tracking_percent,
            thresholds.tracking_factor,
        ))
        .collect();
    findings.sort_by_key(|finding| finding.moments.first().copied());
    Ok(findings)
}

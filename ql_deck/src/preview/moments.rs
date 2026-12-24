//! The moments of a recording worth jumping to, as the time line and the list beside the picture show them.

use alloc::borrow::Cow;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;

use eframe::egui::Color32;
use ql_sqx::MeansOfDeath;
use ql_sqx::scene::{Marker, MarkerKind};

use super::load::{Note, Noted};
use super::viewer::LEAD;

/// Which moments are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Choice {
    pub(super) rounds: bool,
    pub(super) kills: bool,
    pub(super) captures: bool,
    pub(super) requests: bool,
    pub(super) findings: bool,
}

impl Default for Choice {
    fn default() -> Self {
        Self {
            rounds: true,
            kills: true,
            captures: true,
            requests: true,
            findings: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// The countdown to the match, or its start if the recording does not hold the countdown.
    Match,
    /// The countdown to a round, or its start if the recording does not hold the countdown.
    Round,
    RoundEnd,
    /// A flag brought home.
    Capture,
    /// A kill of the followed player.
    OwnKill,
    /// A death of the followed player.
    OwnDeath,
    /// A kill, seen with the free camera.
    Kill,
    Request,
    /// Something the review of the server noted.
    Finding,
    /// Something the review of the server noted that hints at a broken rule.
    Suspicion,
}

impl Kind {
    /// The color of its mark; `None` for the color of ordinary text.
    pub(super) fn color(self) -> Option<Color32> {
        match self {
            Self::Match => Some(Color32::from_rgb(240, 140, 30)),
            Self::Round => Some(Color32::from_rgb(80, 150, 240)),
            Self::RoundEnd => Some(Color32::from_rgb(170, 120, 230)),
            Self::OwnKill => Some(Color32::from_rgb(80, 200, 100)),
            Self::OwnDeath => Some(Color32::from_rgb(235, 90, 80)),
            Self::Kill => None,
            Self::Capture => Some(Color32::from_rgb(170, 220, 60)),
            Self::Request => Some(Color32::from_rgb(250, 210, 40)),
            Self::Finding => Some(Color32::from_rgb(60, 200, 200)),
            Self::Suspicion => Some(Color32::from_rgb(240, 70, 190)),
        }
    }

    /// Where its mark begins, as the part of the height of the time line that stays free above it.
    pub(super) fn indent(self) -> f32 {
        match self {
            Self::Request | Self::Match | Self::Suspicion => 0.0,
            Self::Round | Self::RoundEnd => 0.2,
            Self::Capture => 0.1,
            Self::Finding => 0.35,
            Self::OwnKill | Self::OwnDeath => 0.5,
            Self::Kill => 0.65,
        }
    }
}

impl From<Noted> for Kind {
    fn from(noted: Noted) -> Self {
        match noted {
            Noted::Request => Self::Request,
            Noted::Finding => Self::Finding,
            Noted::Suspicion => Self::Suspicion,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Source<'a> {
    Marker(&'a MarkerKind),
    Note(&'a Note),
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Moment<'a> {
    pub(super) at: Duration,
    pub(super) kind: Kind,
    source: Source<'a>,
}

impl Moment<'_> {
    /// Where a jump to this moment goes.
    pub(super) fn target(&self) -> Duration {
        match self.kind {
            Kind::Match | Kind::Round | Kind::RoundEnd => self.at,
            Kind::Capture
            | Kind::OwnKill
            | Kind::OwnDeath
            | Kind::Kill
            | Kind::Request
            | Kind::Finding
            | Kind::Suspicion => self.at.saturating_sub(LEAD),
        }
    }

    pub(super) fn text(&self) -> Cow<'_, str> {
        match self.source {
            Source::Note(note) => match (note.noted, note.text.as_str()) {
                (Noted::Request, "") => "Request: no reason given".into(),
                (Noted::Request, reason) => format!("Request: {reason}").into(),
                (Noted::Finding, text) => format!("Finding: {text}").into(),
                (Noted::Suspicion, text) => format!("Suspicious: {text}").into(),
            },
            Source::Marker(marker) => describe(marker),
        }
    }
}

fn describe(marker: &MarkerKind) -> Cow<'_, str> {
    match marker {
        MarkerKind::Kill {
            victim,
            killer,
            victim_client,
            killer_client,
            means,
        } => {
            let means = means.map_or_else(String::new, |means| format!(" ({means:?})"));
            match killer {
                Some(killer) if Some(*victim_client) != *killer_client => {
                    format!("{killer} fragged {victim}{means}").into()
                }
                _ => format!("{victim} died{means}").into(),
            }
        }
        MarkerKind::FlagCapture { team, name, .. } => match name {
            Some(name) => format!("{name} captures for {team:?}").into(),
            None => format!("{team:?} captures the flag").into(),
        },
        MarkerKind::MatchCountdown => "Match countdown".into(),
        MarkerKind::MatchStart => "Match starts".into(),
        MarkerKind::RoundCountdown { number } => format!("Round {number} countdown").into(),
        MarkerKind::RoundStart { number } => format!("Round {number} starts").into(),
        MarkerKind::RoundEnd { number } => format!("Round {number} ends").into(),
        _ => "Something happened".into(),
    }
}

/// Whether a marker is a death in the game; changing the team kills as well.
#[must_use]
pub(super) fn is_frag(marker: &MarkerKind) -> bool {
    matches!(
        marker,
        MarkerKind::Kill { means, .. } if *means != Some(MeansOfDeath::SwitchTeams)
    )
}

/// The markers that open the match and its rounds: their countdowns, and the starts without one.
fn openings(markers: &[Marker]) -> impl Iterator<Item = (&Marker, Kind)> {
    let (mut match_announced, mut round_announced) = (false, false);
    markers.iter().filter_map(move |marker| {
        let kind = match marker.kind {
            MarkerKind::MatchCountdown => {
                match_announced = true;
                Kind::Match
            }
            MarkerKind::RoundCountdown { .. } => {
                round_announced = true;
                Kind::Round
            }
            MarkerKind::MatchStart if !core::mem::take(&mut match_announced) => Kind::Match,
            MarkerKind::RoundStart { .. } if !core::mem::take(&mut round_announced) => Kind::Round,
            _ => return None,
        };
        Some((marker, kind))
    })
}

/// Where the countdowns to the match and its rounds begin.
pub(super) fn countdowns(markers: &[Marker]) -> impl Iterator<Item = Duration> {
    openings(markers).map(|(marker, _)| marker.at)
}

/// Where a preview begins: the countdown to the first match, or the begin of the recording.
pub(super) fn opening(markers: &[Marker]) -> Duration {
    let Some(start) = markers
        .iter()
        .position(|marker| marker.kind == MarkerKind::MatchStart)
    else {
        return Duration::ZERO;
    };
    markers[..=start]
        .iter()
        .rev()
        .find(|marker| marker.kind == MarkerKind::MatchCountdown)
        .unwrap_or(&markers[start])
        .at
}

/// A round as the time line shades it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Round {
    pub(super) number: u32,
    pub(super) from: Duration,
    pub(super) to: Duration,
}

/// The rounds from their starts to their ends; one without an end lasts until `length`.
pub(super) fn rounds(markers: &[Marker], length: Duration) -> Vec<Round> {
    let mut rounds: Vec<Round> = Vec::new();
    let mut running: Option<(u32, Duration)> = None;
    for marker in markers {
        let ended = match marker.kind {
            MarkerKind::RoundStart { number } => running.replace((number, marker.at)),
            MarkerKind::RoundEnd { .. }
            | MarkerKind::RoundCountdown { .. }
            | MarkerKind::MatchCountdown => running.take(),
            _ => None,
        };
        rounds.extend(ended.map(|(number, from)| Round {
            number,
            from,
            to: marker.at,
        }));
    }
    rounds.extend(running.map(|(number, from)| Round {
        number,
        from,
        to: length,
    }));
    rounds
}

/// The kind of a kill if it is shown while this player is followed, `None` for the free camera.
fn kill_kind(marker: &MarkerKind, followed: Option<u8>) -> Option<Kind> {
    let MarkerKind::Kill {
        victim_client,
        killer_client,
        ..
    } = marker
    else {
        return None;
    };
    if !is_frag(marker) {
        return None;
    }
    match followed {
        Some(client) if *victim_client == client => Some(Kind::OwnDeath),
        Some(client) if *killer_client == Some(client) => Some(Kind::OwnKill),
        Some(_) => None,
        None => Some(Kind::Kill),
    }
}

impl Choice {
    fn allows(self, kind: Kind) -> bool {
        match kind {
            Kind::Match | Kind::Round | Kind::RoundEnd => self.rounds,
            Kind::OwnKill | Kind::OwnDeath | Kind::Kill => self.kills,
            Kind::Capture => self.captures,
            Kind::Request => self.requests,
            Kind::Finding | Kind::Suspicion => self.findings,
        }
    }

    /// The chosen moments in the order of time.
    pub(super) fn moments<'a>(
        self,
        markers: &'a [Marker],
        notes: &'a [Note],
        followed: Option<u8>,
    ) -> Vec<Moment<'a>> {
        let ends_and_kills = markers.iter().filter_map(|marker| {
            let kind = match marker.kind {
                MarkerKind::RoundEnd { .. } => Kind::RoundEnd,
                MarkerKind::FlagCapture { .. } => Kind::Capture,
                _ => kill_kind(&marker.kind, followed)?,
            };
            Some((marker, kind))
        });
        let marked = openings(markers)
            .chain(ends_and_kills)
            .map(|(marker, kind)| Moment {
                at: marker.at,
                kind,
                source: Source::Marker(&marker.kind),
            });
        let noted = notes.iter().map(|note| Moment {
            at: note.at,
            kind: note.noted.into(),
            source: Source::Note(note),
        });
        let mut moments: Vec<_> = marked
            .chain(noted)
            .filter(|moment| self.allows(moment.kind))
            .collect();
        moments.sort_by_key(|moment| moment.at);
        moments
    }
}

/// The latest moment that was reached at `time` or that a jump to `time` aimed at.
pub(super) fn current(moments: &[Moment<'_>], time: Duration) -> Option<usize> {
    moments.iter().rposition(|moment| moment.target() <= time)
}

#[cfg(test)]
mod moments_tests {
    use alloc::vec;
    use alloc::vec::Vec;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;
    use crate::preview::test_scenes;

    const SECOND: Duration = Duration::from_secs(1);

    fn markers() -> Vec<Marker> {
        vec![
            test_scenes::marker(5, MarkerKind::MatchStart),
            test_scenes::marker(6, MarkerKind::RoundStart { number: 1 }),
            test_scenes::kill(10, 1, 0),
            test_scenes::kill(20, 2, 1),
            test_scenes::kill(30, 0, 2),
            test_scenes::marker(40, MarkerKind::RoundEnd { number: 1 }),
        ]
    }

    fn announced() -> Vec<Marker> {
        vec![
            test_scenes::marker(2, MarkerKind::MatchCountdown),
            test_scenes::marker(12, MarkerKind::MatchStart),
            test_scenes::marker(13, MarkerKind::RoundCountdown { number: 1 }),
            test_scenes::marker(23, MarkerKind::RoundStart { number: 1 }),
            test_scenes::marker(40, MarkerKind::RoundEnd { number: 1 }),
            test_scenes::marker(50, MarkerKind::RoundStart { number: 2 }),
        ]
    }

    fn kinds(moments: &[Moment<'_>]) -> Vec<(u64, Kind)> {
        moments
            .iter()
            .map(|moment| (moment.at.as_secs(), moment.kind))
            .collect()
    }

    #[test]
    fn only_the_kills_of_the_followed_player_are_shown() {
        let markers = markers();
        let requests = [note(15, Noted::Request, "aim")];

        let moments = Choice::default().moments(&markers, &requests, Some(0));

        assert_eq!(
            kinds(&moments),
            [
                (5, Kind::Match),
                (6, Kind::Round),
                (10, Kind::OwnDeath),
                (15, Kind::Request),
                (30, Kind::OwnKill),
                (40, Kind::RoundEnd),
            ]
        );
        assert_eq!(moments[2].text(), "Player 1 fragged Player 0");
        assert_eq!(moments[3].text(), "Request: aim");
    }

    fn note(second: u64, noted: Noted, text: &str) -> Note {
        Note {
            at: Duration::from_secs(second),
            noted,
            text: text.into(),
        }
    }

    #[test]
    fn findings_of_the_review_are_moments_of_their_own() {
        let notes = [
            note(12, Noted::Suspicion, "Red: 7 of 9 railgun hits"),
            note(3, Noted::Finding, "Blue: no input, longest 16 s"),
            note(8, Noted::Request, ""),
        ];

        let moments = Choice::default().moments(&[], &notes, Some(4));
        let hidden = Choice {
            findings: false,
            ..Choice::default()
        }
        .moments(&[], &notes, None);

        assert_eq!(
            kinds(&moments),
            [
                (3, Kind::Finding),
                (8, Kind::Request),
                (12, Kind::Suspicion)
            ]
        );
        let texts: Vec<_> = moments.iter().map(Moment::text).collect();
        assert_eq!(
            texts,
            [
                "Finding: Blue: no input, longest 16 s",
                "Request: no reason given",
                "Suspicious: Red: 7 of 9 railgun hits",
            ]
        );
        assert_eq!(
            moments[0].target(),
            Duration::from_secs(3).saturating_sub(LEAD)
        );
        assert_eq!(kinds(&hidden), [(8, Kind::Request)]);
    }

    #[test]
    fn countdowns_stand_for_the_starts_they_announce() {
        let markers = announced();

        let moments = Choice::default().moments(&markers, &[], None);

        assert_eq!(
            kinds(&moments),
            [
                (2, Kind::Match),
                (13, Kind::Round),
                (40, Kind::RoundEnd),
                (50, Kind::Round),
            ]
        );
        assert_eq!(moments[1].text(), "Round 1 countdown");
        assert_eq!(
            countdowns(&markers).collect::<Vec<_>>(),
            [SECOND * 2, SECOND * 13, SECOND * 50]
        );
    }

    #[rstest]
    #[case::countdown(announced(), 2)]
    #[case::without_countdown(markers(), 5)]
    #[case::no_match(vec![test_scenes::marker(3, MarkerKind::MatchCountdown)], 0)]
    fn a_preview_begins_with_the_countdown_to_the_match(
        #[case] markers: Vec<Marker>,
        #[case] seconds: u64,
    ) {
        assert_eq!(
            opening(&markers),
            SECOND * u32::try_from(seconds).expect("short")
        );
    }

    #[test]
    fn rounds_reach_from_their_start_to_their_end() {
        let round = |number, from, to| Round {
            number,
            from: SECOND * from,
            to: SECOND * to,
        };

        let rounds = rounds(&announced(), SECOND * 60);

        assert_eq!(rounds, [round(1, 23, 40), round(2, 50, 60)]);
    }

    #[test]
    fn changing_the_team_is_no_frag() {
        let mut left = test_scenes::kill(10, 1, 0);
        if let MarkerKind::Kill { means, .. } = &mut left.kind {
            *means = Some(MeansOfDeath::SwitchTeams);
        }

        let moments = [left];

        assert!(Choice::default().moments(&moments, &[], None).is_empty());
    }

    #[test]
    fn kinds_of_moments_can_be_left_out() {
        let markers = markers();
        let choice = Choice {
            rounds: false,
            ..Choice::default()
        };

        let moments = choice.moments(&markers, &[], None);

        assert_eq!(
            kinds(&moments),
            [(10, Kind::Kill), (20, Kind::Kill), (30, Kind::Kill)]
        );
    }

    #[test]
    fn a_jump_makes_its_moment_the_current_one() {
        let markers = markers();
        let moments = Choice::default().moments(&markers, &[], None);

        assert_eq!(current(&moments, SECOND), None);
        assert_eq!(current(&moments, moments[2].target()), Some(2));
        assert_eq!(current(&moments, SECOND * 100), Some(5));
    }
}

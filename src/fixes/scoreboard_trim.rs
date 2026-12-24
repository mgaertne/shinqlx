//! Keeps the scoreboards under the size the game and the engine send.
//!
//! The game module builds a scoreboard from the ranking of all players. If the result does not fit into a server
//! command, it sends the short `smscores` instead. The trim lets the game build the scoreboard again from a
//! shorter ranking, so that a match with many players still shows the best players of each team.

use core::ffi::c_int;
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};

use crate::composition;
use crate::engine::types::team_t;
use crate::prelude::*;

/// The cvar that switches the trim on or off.
const TRIM_CVAR: &str = "qlx_scoreboardTrim";
/// The cvar for the ranks per team that stay even if the scoreboard is still too long.
const MIN_CVAR: &str = "qlx_scoreboardMinPerTeam";

/// The longest command the engine sends.
pub(crate) const LONGEST_COMMAND: usize = 1022;

/// A scoreboard of the game module that can get too long.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scoreboard {
    Ca,
    Ctf,
    Ffa,
    Ft,
    Rr,
    Tdm,
}

impl Scoreboard {
    pub(crate) const ALL: [Self; Self::COUNT] = [
        Self::Ca,
        Self::Ctf,
        Self::Ffa,
        Self::Ft,
        Self::Rr,
        Self::Tdm,
    ];
    pub(crate) const COUNT: usize = 6;
}

/// The players of the match in the order of the scoreboard.
pub(crate) trait Ranking {
    fn ranked_clients(&self) -> Vec<c_int>;

    fn rank_clients(&mut self, clients: &[c_int]);

    fn team_of(&self, client: c_int) -> team_t;
}

impl Ranking for CurrentLevel {
    fn ranked_clients(&self) -> Vec<c_int> {
        self.get_ranked_clients()
    }

    fn rank_clients(&mut self, clients: &[c_int]) {
        self.set_ranked_clients(clients);
    }

    fn team_of(&self, client: c_int) -> team_t {
        self.get_team_of(client)
    }
}

/// The values of the cvars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TrimSettings {
    pub(crate) enabled: bool,
    pub(crate) min_per_team: usize,
}

impl TrimSettings {
    pub(crate) const DEFAULT: Self = Self {
        enabled: true,
        min_per_team: 4,
    };

    /// Takes the cvar values and keeps them in a sensible range.
    pub(crate) fn from_values(enabled: i32, min_per_team: i32) -> Self {
        Self {
            enabled: enabled != 0,
            min_per_team: min_per_team.clamp(1, 16) as usize,
        }
    }
}

/// The clients that may leave the scoreboard, the first one to leave in front.
///
/// Spectators leave first, then the lowest rank of the largest team, down to the minimum per team. The client who
/// gets the scoreboard always stays.
fn leaving_order(ranked: &[(c_int, team_t)], own: c_int, min_per_team: usize) -> Vec<c_int> {
    let members = |team: team_t| {
        ranked
            .iter()
            .filter(|(_, member_of)| *member_of == team)
            .map(|(client, _)| *client)
            .collect::<Vec<_>>()
    };
    let mut leaving: Vec<c_int> = members(team_t::TEAM_SPECTATOR)
        .into_iter()
        .rev()
        .filter(|&client| client != own)
        .collect();
    let mut teams = [team_t::TEAM_FREE, team_t::TEAM_RED, team_t::TEAM_BLUE].map(members);
    while let Some((team, index)) = teams
        .iter_mut()
        .filter(|team| team.len() > min_per_team)
        .filter_map(|team| {
            let index = team.iter().rposition(|&client| client != own)?;
            Some((team, index))
        })
        .max_by_key(|(team, _)| team.len())
    {
        leaving.push(team.remove(index));
    }
    leaving
}

/// The counters of the trim.
#[derive(Debug, Default)]
pub(crate) struct TrimCounters {
    cut_back: AtomicU64,
    most_left_out: AtomicU64,
    too_long: AtomicU64,
}

impl TrimCounters {
    pub(crate) const fn new() -> Self {
        Self {
            cut_back: AtomicU64::new(0),
            most_left_out: AtomicU64::new(0),
            too_long: AtomicU64::new(0),
        }
    }

    /// The scoreboards cut back, the most players left out of one, and the ones that stayed too long.
    pub(crate) fn snapshot(&self) -> [u64; 3] {
        [&self.cut_back, &self.most_left_out, &self.too_long]
            .map(|counter| counter.load(Ordering::Relaxed))
    }

    pub(crate) fn reset(&self) {
        for counter in [&self.cut_back, &self.most_left_out, &self.too_long] {
            counter.store(0, Ordering::Relaxed);
        }
    }
}

/// The counters of the running server.
pub(crate) static TRIM_COUNTERS: TrimCounters = TrimCounters::new();

static ENABLED: AtomicBool = AtomicBool::new(TrimSettings::DEFAULT.enabled);
static MIN: AtomicI32 = AtomicI32::new(TrimSettings::DEFAULT.min_per_team as i32);

/// The settings as the cvars had them at the last [`refresh_settings`].
pub(crate) fn current_settings() -> TrimSettings {
    TrimSettings::from_values(
        i32::from(ENABLED.load(Ordering::Relaxed)),
        MIN.load(Ordering::Relaxed),
    )
}

/// Reads the cvars of the trim.
pub(crate) fn refresh_settings() {
    let cvars = composition::cvars();
    let value_of =
        |name: &str, default: i32| cvars.get_integer(name).ok().flatten().unwrap_or(default);
    let settings = TrimSettings::from_values(
        value_of(TRIM_CVAR, 1),
        value_of(MIN_CVAR, TrimSettings::DEFAULT.min_per_team as i32),
    );
    ENABLED.store(settings.enabled, Ordering::Relaxed);
    MIN.store(settings.min_per_team as i32, Ordering::Relaxed);
}

/// The settings and counters of the trim for the server console.
pub(crate) fn status_report() -> String {
    let settings = current_settings();
    let [cut_back, most_left_out, too_long] = TRIM_COUNTERS.snapshot();
    format!(
        "Scoreboard trim: {} (minimum {} per team)\n\
        {cut_back} scoreboards cut back, at most {most_left_out} players left out, {too_long} still too long\n",
        if settings.enabled { "on" } else { "off" },
        settings.min_per_team,
    )
}

/// Builds a scoreboard that fits, leaving out as few players as needed.
///
/// `build` runs the scoreboard function of the game for the current ranking, `fits` tells whether its result can be
/// sent. The ranking is as before when the function returns. `None` if no ranking that is allowed fits.
pub(crate) fn fitted<B>(
    ranking: &mut impl Ranking,
    own: c_int,
    settings: TrimSettings,
    mut build: impl FnMut() -> B,
    fits: impl Fn(&B) -> bool,
) -> Option<B> {
    let complete = build();
    if !settings.enabled || fits(&complete) {
        return Some(complete);
    }

    let ranked = ranking.ranked_clients();
    let with_teams: Vec<(c_int, team_t)> = ranked
        .iter()
        .map(|&client| (client, ranking.team_of(client)))
        .collect();
    let leaving = leaving_order(&with_teams, own, settings.min_per_team);

    let mut build_without = |count: usize| {
        let staying: Vec<c_int> = ranked
            .iter()
            .copied()
            .filter(|client| !leaving[..count].contains(client))
            .collect();
        ranking.rank_clients(&staying);
        build()
    };
    let (mut low, mut high) = (1, leaving.len() + 1);
    while low < high {
        let middle = low.midpoint(high);
        if fits(&build_without(middle)) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    // The game reuses the memory of its results, so the one that is sent has to be built last.
    let result = (low <= leaving.len()).then(|| build_without(low));
    ranking.rank_clients(&ranked);

    if result.is_some() {
        TRIM_COUNTERS.cut_back.fetch_add(1, Ordering::Relaxed);
        TRIM_COUNTERS
            .most_left_out
            .fetch_max(low as u64, Ordering::Relaxed);
    } else {
        TRIM_COUNTERS.too_long.fetch_add(1, Ordering::Relaxed);
    }
    result
}

#[cfg(test)]
mod scoreboard_trim_tests {
    use core::cell::RefCell;
    use core::ffi::c_int;

    use pretty_assertions::assert_eq;

    use super::{
        Ranking, TRIM_COUNTERS, TrimSettings, current_settings, fitted, leaving_order,
        refresh_settings,
    };
    use crate::engine::types::team_t;
    use crate::test_prelude::{MemoryCvars, replace_cvars, serial};

    struct Match<'a> {
        ranked: &'a RefCell<Vec<c_int>>,
        teams: Vec<team_t>,
    }

    impl Ranking for Match<'_> {
        fn ranked_clients(&self) -> Vec<c_int> {
            self.ranked.borrow().clone()
        }

        fn rank_clients(&mut self, clients: &[c_int]) {
            *self.ranked.borrow_mut() = clients.to_vec();
        }

        fn team_of(&self, client: c_int) -> team_t {
            self.teams[client as usize]
        }
    }

    fn two_teams_and_spectators(per_team: usize, spectators: usize) -> Vec<team_t> {
        (0..per_team * 2)
            .map(|i| match i % 2 {
                0 => team_t::TEAM_RED,
                _ => team_t::TEAM_BLUE,
            })
            .chain(core::iter::repeat_n(team_t::TEAM_SPECTATOR, spectators))
            .collect()
    }

    fn ranked_with_teams(teams: &[team_t]) -> Vec<(c_int, team_t)> {
        (0..).zip(teams.iter().copied()).collect()
    }

    /// Builds the scoreboard as the list of the ranked clients, and fits it into `rows` rows.
    fn fit_rows(
        teams: Vec<team_t>,
        own: c_int,
        settings: TrimSettings,
        rows: usize,
    ) -> (Option<Vec<c_int>>, Vec<c_int>) {
        let everyone: Vec<c_int> = (0..teams.len() as c_int).collect();
        let ranked = RefCell::new(everyone);
        let mut game = Match {
            ranked: &ranked,
            teams,
        };
        let result = fitted(
            &mut game,
            own,
            settings,
            || ranked.borrow().clone(),
            |scoreboard| scoreboard.len() <= rows,
        );
        (result, ranked.into_inner())
    }

    #[test]
    #[serial]
    fn a_scoreboard_that_fits_is_built_from_everyone() {
        TRIM_COUNTERS.reset();

        let (result, _) = fit_rows(two_teams_and_spectators(4, 0), 0, TrimSettings::DEFAULT, 8);

        assert_eq!(result, Some((0..8).collect()));
        assert_eq!(TRIM_COUNTERS.snapshot(), [0, 0, 0]);
    }

    #[test]
    #[serial]
    fn as_few_players_as_needed_are_left_out_and_the_ranking_is_restored() {
        TRIM_COUNTERS.reset();

        let (result, ranking) = fit_rows(
            two_teams_and_spectators(10, 2),
            0,
            TrimSettings::DEFAULT,
            17,
        );

        let shown = result.expect("the scoreboard should fit");
        assert_eq!(shown.len(), 17);
        assert!(shown.iter().all(|&client| client < 20));
        assert_eq!(ranking, (0..22).collect::<Vec<_>>());
        assert_eq!(TRIM_COUNTERS.snapshot(), [1, 5, 0]);
    }

    #[test]
    #[serial]
    fn a_disabled_trim_builds_from_everyone() {
        let settings = TrimSettings {
            enabled: false,
            ..TrimSettings::DEFAULT
        };

        let (result, _) = fit_rows(two_teams_and_spectators(10, 0), 0, settings, 4);

        assert_eq!(result.map(|shown| shown.len()), Some(20));
    }

    #[test]
    #[serial]
    fn nothing_is_built_if_the_minimum_does_not_fit() {
        TRIM_COUNTERS.reset();

        let (result, ranking) =
            fit_rows(two_teams_and_spectators(10, 0), 0, TrimSettings::DEFAULT, 7);

        assert_eq!(result, None);
        assert_eq!(ranking.len(), 20);
        assert_eq!(TRIM_COUNTERS.snapshot(), [0, 0, 1]);
    }

    #[test]
    #[serial]
    fn nothing_is_built_if_nobody_may_leave() {
        let (result, _) = fit_rows(two_teams_and_spectators(3, 0), 0, TrimSettings::DEFAULT, 4);

        assert_eq!(result, None);
    }

    #[test]
    fn spectators_leave_first_and_from_the_bottom() {
        let teams = two_teams_and_spectators(2, 3);

        let leaving = leaving_order(&ranked_with_teams(&teams), 5, 2);

        assert_eq!(leaving, [6, 4]);
    }

    #[test]
    fn the_larger_team_loses_its_lowest_ranks_first() {
        let mut teams = vec![team_t::TEAM_RED; 5];
        teams.extend([team_t::TEAM_BLUE; 2]);

        let leaving = leaving_order(&ranked_with_teams(&teams), 4, 2);

        assert_eq!(leaving, [3, 2, 1]);
    }

    #[test]
    fn without_teams_everyone_is_one_group() {
        let teams = [team_t::TEAM_FREE; 6];

        let leaving = leaving_order(&ranked_with_teams(&teams), 5, 3);

        assert_eq!(leaving, [4, 3, 2]);
    }

    #[test]
    fn settings_are_clamped() {
        assert_eq!(TrimSettings::from_values(1, 99).min_per_team, 16);
        assert_eq!(TrimSettings::from_values(1, -3).min_per_team, 1);
        assert!(!TrimSettings::from_values(0, 4).enabled);
    }

    #[test]
    #[serial]
    fn refresh_settings_reads_the_cvars() {
        let _cvars = replace_cvars(
            MemoryCvars::default()
                .with("qlx_scoreboardTrim", "0")
                .with("qlx_scoreboardMinPerTeam", "5"),
        );

        refresh_settings();

        let settings = current_settings();
        let _defaults = replace_cvars(MemoryCvars::default());
        refresh_settings();
        assert_eq!(
            settings,
            TrimSettings {
                enabled: false,
                min_per_team: 5
            }
        );
        assert_eq!(current_settings(), TrimSettings::DEFAULT);
    }
}

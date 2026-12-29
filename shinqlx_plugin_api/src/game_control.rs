//! What the admin of a server does to the game and its players, as methods instead of console
//! commands to put together.
//!
//! ```
//! use shinqlx_plugin_api::testing::MemoryHost;
//! use shinqlx_plugin_api::{GameControlExt, Team};
//!
//! let host = MemoryHost::default();
//!
//! assert_eq!(host.lock(Some(Team::Red)), Ok(()));
//! assert_eq!(host.change_map("campgrounds", Some("ca")), Ok(()));
//! assert_eq!(host.executed(), ["lock red", "map campgrounds ca"]);
//! ```

use crate::host::{Host, HostError};
use crate::types::{ClientId, Team};

fn team_word(team: Team) -> &'static str {
    match team {
        Team::Free => "free",
        Team::Red => "red",
        Team::Blue => "blue",
        Team::Spectator => "spectator",
    }
}

/// The text for a console command, where a `;` or a line break would end the command and start
/// the next one.
fn console_text(text: &str) -> String {
    text.chars()
        .map(|character| match character {
            ';' => '；',
            '\n' | '\r' => ' ',
            other => other,
        })
        .collect()
}

/// A word that has to reach the console as it is, such as a map name.
pub(crate) fn console_word(word: &str) -> Result<&str, HostError> {
    if word.contains([';', '"', '\n', '\r']) {
        Err(HostError::InvalidArgument)
    } else {
        Ok(word)
    }
}

fn known(host: &(impl Host + ?Sized), client_id: ClientId) -> Result<(), HostError> {
    host.player(client_id)
        .map(|_| ())
        .ok_or(HostError::NoSuchPlayer)
}

/// The controls of the game and of its players, for every [`Host`].
///
/// Every method answers [`HostError::EngineUnavailable`] if the engine is not there. The ones that
/// take a player answer [`HostError::NoSuchPlayer`] if nobody is in that slot.
pub trait GameControlExt: Host {
    /// Aborts the game and sets it back to the warm-up.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn abort(&self) -> Result<(), HostError> {
        self.execute("map_restart")
    }

    /// Shuffles the teams at the next round.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn shuffle(&self) -> Result<(), HostError> {
        self.execute("forceshuffle")
    }

    /// Pauses the game.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn pause(&self) -> Result<(), HostError> {
        self.execute("pause")
    }

    /// Goes on with a paused game.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn unpause(&self) -> Result<(), HostError> {
        self.execute("unpause")
    }

    /// Calls a timeout.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn timeout(&self) -> Result<(), HostError> {
        self.execute("timeout")
    }

    /// Ends the timeout.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn timein(&self) -> Result<(), HostError> {
        self.execute("timein")
    }

    /// Readies every player.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn allready(&self) -> Result<(), HostError> {
        self.execute("allready")
    }

    /// Locks the team, or both teams without one, so nobody can join.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn lock(&self, team: Option<Team>) -> Result<(), HostError> {
        match team {
            Some(team) => self.execute(&format!("lock {}", team_word(team))),
            None => self.execute("lock"),
        }
    }

    /// Unlocks the team, or both teams without one.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn unlock(&self, team: Option<Team>) -> Result<(), HostError> {
        match team {
            Some(team) => self.execute(&format!("unlock {}", team_word(team))),
            None => self.execute("unlock"),
        }
    }

    /// Sets the time of the match, in milliseconds.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn set_match_time(&self, milliseconds: i32) -> Result<(), HostError> {
        self.execute(&format!("setmatchtime {milliseconds}"))
    }

    /// Adds the score to the team, a negative one takes points away.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn add_team_score(&self, team: Team, score: i32) -> Result<(), HostError> {
        self.execute(&format!("addteamscore {} {score}", team_word(team)))
    }

    /// Adds the score to the player, a negative one takes points away.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn add_score(&self, client_id: ClientId, score: i32) -> Result<(), HostError> {
        known(self, client_id)?;
        self.execute(&format!("addscore {client_id} {score}"))
    }

    /// Says the message in the chat as the server does for an admin, a `;` becomes a wide
    /// semicolon and a line break a blank.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn opsay(&self, message: &str) -> Result<(), HostError> {
        self.execute(&format!("opsay {}", console_text(message)))
    }

    /// Changes the map, with the factory if there is one.
    ///
    /// # Errors
    ///
    /// [`HostError::InvalidArgument`] if the map or the factory holds a `;`, a `"` or a line break.
    /// See the trait for the rest.
    fn change_map(&self, map: &str, factory: Option<&str>) -> Result<(), HostError> {
        let map = console_word(map)?;
        match factory.map(console_word).transpose()? {
            Some(factory) => self.execute(&format!("map {map} {factory}")),
            None => self.execute(&format!("map {map}")),
        }
    }

    /// Puts the player in the team.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn put(&self, client_id: ClientId, team: Team) -> Result<(), HostError> {
        known(self, client_id)?;
        self.execute(&format!("put {client_id} {}", team_word(team)))
    }

    /// Bans the player for good.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn ban(&self, client_id: ClientId) -> Result<(), HostError> {
        known(self, client_id)?;
        self.execute(&format!("ban {client_id}"))
    }

    /// Bans the player until the map changes.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn tempban(&self, client_id: ClientId) -> Result<(), HostError> {
        known(self, client_id)?;
        self.execute(&format!("tempban {client_id}"))
    }

    /// Lifts the ban of the player.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn unban(&self, client_id: ClientId) -> Result<(), HostError> {
        known(self, client_id)?;
        self.execute(&format!("unban {client_id}"))
    }

    /// Mutes the player.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn mute(&self, client_id: ClientId) -> Result<(), HostError> {
        known(self, client_id)?;
        self.execute(&format!("mute {client_id}"))
    }

    /// Lets the player talk again.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn unmute(&self, client_id: ClientId) -> Result<(), HostError> {
        known(self, client_id)?;
        self.execute(&format!("unmute {client_id}"))
    }

    /// Makes the player an admin of the server.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn add_admin(&self, client_id: ClientId) -> Result<(), HostError> {
        known(self, client_id)?;
        self.execute(&format!("addadmin {client_id}"))
    }

    /// Makes the player a moderator of the server.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn add_mod(&self, client_id: ClientId) -> Result<(), HostError> {
        known(self, client_id)?;
        self.execute(&format!("addmod {client_id}"))
    }

    /// Takes the admin or moderator rights of the player away.
    ///
    /// # Errors
    ///
    /// See the trait.
    fn demote(&self, client_id: ClientId) -> Result<(), HostError> {
        known(self, client_id)?;
        self.execute(&format!("demote {client_id}"))
    }
}

impl<H: Host + ?Sized> GameControlExt for H {}

#[cfg(test)]
mod game_control_tests {
    use pretty_assertions::assert_eq;

    use super::GameControlExt;
    use crate::host::HostError;
    use crate::testing::MemoryHost;
    use crate::types::{ClientId, PlayerInfo, Team};

    const BOB: ClientId = ClientId::new(3);

    fn server() -> MemoryHost {
        MemoryHost::default().with_player(PlayerInfo::new(BOB, "bob", 1, Team::Red))
    }

    #[test]
    fn the_commands_without_arguments_are_the_ones_of_the_server() {
        let host = server();

        for run in [
            GameControlExt::abort,
            GameControlExt::shuffle,
            GameControlExt::pause,
            GameControlExt::unpause,
            GameControlExt::timeout,
            GameControlExt::timein,
            GameControlExt::allready,
        ] {
            assert_eq!(run(&host), Ok(()));
        }

        assert_eq!(
            host.executed(),
            [
                "map_restart",
                "forceshuffle",
                "pause",
                "unpause",
                "timeout",
                "timein",
                "allready"
            ]
        );
    }

    #[test]
    fn a_lock_names_the_team_or_none() {
        let host = server();

        assert_eq!(host.lock(None), Ok(()));
        assert_eq!(host.lock(Some(Team::Blue)), Ok(()));
        assert_eq!(host.unlock(None), Ok(()));
        assert_eq!(host.unlock(Some(Team::Red)), Ok(()));

        assert_eq!(
            host.executed(),
            ["lock", "lock blue", "unlock", "unlock red"]
        );
    }

    #[test]
    fn the_scores_and_the_time_are_numbers_in_the_command() {
        let host = server();

        assert_eq!(host.set_match_time(90_000), Ok(()));
        assert_eq!(host.add_team_score(Team::Red, -2), Ok(()));
        assert_eq!(host.add_score(BOB, 5), Ok(()));

        assert_eq!(
            host.executed(),
            ["setmatchtime 90000", "addteamscore red -2", "addscore 3 5"]
        );
    }

    #[test]
    fn an_opsay_cannot_start_a_second_command() {
        let host = server();

        assert_eq!(host.opsay("hello; quit\nnow"), Ok(()));

        assert_eq!(host.executed(), ["opsay hello； quit now"]);
    }

    #[test]
    fn a_map_change_takes_the_factory_and_refuses_what_ends_a_command() {
        let host = server();

        assert_eq!(host.change_map("campgrounds", None), Ok(()));
        assert_eq!(host.change_map("campgrounds", Some("ca")), Ok(()));
        assert_eq!(
            host.change_map("campgrounds; quit", None),
            Err(HostError::InvalidArgument)
        );
        assert_eq!(
            host.change_map("campgrounds", Some("ca\"x")),
            Err(HostError::InvalidArgument)
        );

        assert_eq!(host.executed(), ["map campgrounds", "map campgrounds ca"]);
    }

    #[test]
    fn the_commands_for_a_player_name_the_slot_and_the_team() {
        let host = server();

        assert_eq!(host.put(BOB, Team::Spectator), Ok(()));
        assert_eq!(host.ban(BOB), Ok(()));
        assert_eq!(host.tempban(BOB), Ok(()));
        assert_eq!(host.unban(BOB), Ok(()));
        assert_eq!(host.mute(BOB), Ok(()));
        assert_eq!(host.unmute(BOB), Ok(()));
        assert_eq!(host.add_admin(BOB), Ok(()));
        assert_eq!(host.add_mod(BOB), Ok(()));
        assert_eq!(host.demote(BOB), Ok(()));

        assert_eq!(
            host.executed(),
            [
                "put 3 spectator",
                "ban 3",
                "tempban 3",
                "unban 3",
                "mute 3",
                "unmute 3",
                "addadmin 3",
                "addmod 3",
                "demote 3"
            ]
        );
    }

    #[test]
    fn nothing_runs_for_a_slot_without_a_player() {
        let host = server();
        let nobody = ClientId::new(9);

        assert_eq!(host.ban(nobody), Err(HostError::NoSuchPlayer));
        assert_eq!(host.put(nobody, Team::Red), Err(HostError::NoSuchPlayer));
        assert_eq!(host.add_score(nobody, 1), Err(HostError::NoSuchPlayer));

        assert!(host.executed().is_empty());
    }
}

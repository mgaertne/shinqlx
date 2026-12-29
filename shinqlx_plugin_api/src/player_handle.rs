//! A player that a plugin looked up once, with the things a plugin does to them as methods.
//!
//! ```
//! use shinqlx_plugin_api::testing::MemoryHost;
//! use shinqlx_plugin_api::{ClientId, PlayerHandleExt, PlayerInfo, Team};
//!
//! let host = MemoryHost::default()
//!     .with_players([PlayerInfo::new(ClientId::new(3), "Visor", 7, Team::Red)]);
//!
//! let player = host.handle(ClientId::new(3))?;
//! player.tell("Welcome back!")?;
//! player.play_sound("sound/vo/go.wav")?;
//!
//! assert_eq!(player.info().name, "Visor");
//! assert_eq!(host.tells_to(ClientId::new(3)), ["Welcome back!"]);
//! # Ok::<(), shinqlx_plugin_api::HostError>(())
//! ```

use crate::game_control::{GameControlExt, console_word};
use crate::host::{Host, HostError};
use crate::types::{ClientId, PlayerChange, PlayerInfo, Team};

/// A player of the server and the host that answers for them.
///
/// The handle holds the data of the moment it was made, [`PlayerHandle::info`]. Calls that change
/// something still answer [`HostError::NoSuchPlayer`] if the player has left since.
#[derive(Debug)]
pub struct PlayerHandle<'a, H: Host + ?Sized> {
    host: &'a H,
    info: PlayerInfo,
}

impl<'a, H: Host + ?Sized> PlayerHandle<'a, H> {
    /// The player in the slot, or [`HostError::NoSuchPlayer`] if it is empty.
    ///
    /// # Errors
    ///
    /// [`HostError::NoSuchPlayer`] if nobody is in that slot.
    pub fn new(host: &'a H, client_id: ClientId) -> Result<Self, HostError> {
        host.player(client_id)
            .map(|info| Self { host, info })
            .ok_or(HostError::NoSuchPlayer)
    }

    /// What the server told about the player when the handle was made.
    #[must_use]
    pub fn info(&self) -> &PlayerInfo {
        &self.info
    }

    /// The slot of the player.
    #[must_use]
    pub fn client_id(&self) -> ClientId {
        self.info.client_id
    }

    /// Tells the player something that nobody else sees.
    ///
    /// # Errors
    ///
    /// The error of [`Host::tell`].
    pub fn tell(&self, message: &str) -> Result<(), HostError> {
        self.host.tell(self.client_id(), message)
    }

    /// Shows the player a message in the middle of the screen.
    ///
    /// # Errors
    ///
    /// The error of [`Host::center_print`].
    pub fn center_print(&self, message: &str) -> Result<(), HostError> {
        self.host.center_print(self.client_id(), message)
    }

    /// Removes the player from the server, with the reason that they see.
    ///
    /// # Errors
    ///
    /// The error of [`Host::kick`].
    pub fn kick(&self, reason: &str) -> Result<(), HostError> {
        self.host.kick(self.client_id(), reason)
    }

    /// Puts the player into a team.
    ///
    /// # Errors
    ///
    /// The error of [`GameControlExt::put`].
    pub fn put(&self, team: Team) -> Result<(), HostError> {
        self.host.put(self.client_id(), team)
    }

    /// Changes something about the player in the game.
    ///
    /// # Errors
    ///
    /// The error of [`Host::change_player`].
    pub fn change(&self, change: PlayerChange) -> Result<(), HostError> {
        self.host.change_player(self.client_id(), change)
    }

    fn send(&self, command: &str, path: Option<&str>) -> Result<(), HostError> {
        let command = match path {
            Some(path) => format!("{command} {}", console_word(path)?),
            None => command.to_owned(),
        };
        self.host.send_server_command(self.client_id(), &command)
    }

    /// Plays a sound for this player only.
    ///
    /// # Errors
    ///
    /// [`HostError::InvalidArgument`] for a path that would end the command, or for music.
    pub fn play_sound(&self, path: &str) -> Result<(), HostError> {
        if path.is_empty() || path.contains("music/") {
            return Err(HostError::InvalidArgument);
        }
        self.send("playSound", Some(path))
    }

    /// Plays music for this player only.
    ///
    /// # Errors
    ///
    /// [`HostError::InvalidArgument`] for a path that would end the command, or for a sound.
    pub fn play_music(&self, path: &str) -> Result<(), HostError> {
        if path.is_empty() || path.contains("sound/") {
            return Err(HostError::InvalidArgument);
        }
        self.send("playMusic", Some(path))
    }

    /// Stops the sounds that this player hears.
    ///
    /// # Errors
    ///
    /// The error of [`Host::send_server_command`].
    pub fn stop_sound(&self) -> Result<(), HostError> {
        self.send("clearSounds", None)
    }

    /// Stops the music that this player hears.
    ///
    /// # Errors
    ///
    /// The error of [`Host::send_server_command`].
    pub fn stop_music(&self) -> Result<(), HostError> {
        self.send("stopMusic", None)
    }
}

/// [`PlayerHandle`]s for every [`Host`].
pub trait PlayerHandleExt: Host {
    /// The player in the slot as a handle.
    ///
    /// # Errors
    ///
    /// [`HostError::NoSuchPlayer`] if nobody is in that slot.
    fn handle(&self, client_id: ClientId) -> Result<PlayerHandle<'_, Self>, HostError> {
        PlayerHandle::new(self, client_id)
    }

    /// The players by team, in the order free, red, blue, spectator, with every team there even if
    /// nobody plays in it, as `Plugin.teams()` does in Python.
    ///
    /// ```
    /// use shinqlx_plugin_api::testing::MemoryHost;
    /// use shinqlx_plugin_api::{ClientId, PlayerHandleExt, PlayerInfo, Team};
    ///
    /// let host = MemoryHost::default().with_players([
    ///     PlayerInfo::new(ClientId::new(0), "Anarki", 1, Team::Red),
    ///     PlayerInfo::new(ClientId::new(1), "Visor", 2, Team::Spectator),
    /// ]);
    ///
    /// let teams = host.teams();
    ///
    /// assert_eq!(teams[1].0, Team::Red);
    /// assert_eq!(teams[1].1.len(), 1);
    /// assert!(teams[2].1.is_empty());
    /// ```
    #[must_use]
    fn teams(&self) -> [(Team, Vec<PlayerInfo>); 4] {
        let players = self.players();
        [Team::Free, Team::Red, Team::Blue, Team::Spectator].map(|team| {
            let members = players
                .iter()
                .filter(|player| player.team == team)
                .cloned()
                .collect();
            (team, members)
        })
    }
}

impl<H: Host + ?Sized> PlayerHandleExt for H {}

#[cfg(test)]
mod player_handle_tests {
    use pretty_assertions::assert_eq;

    use super::PlayerHandleExt;
    use crate::host::{Host, HostError};
    use crate::testing::MemoryHost;
    use crate::types::{ClientId, PlayerChange, PlayerInfo, Team};

    const ID: ClientId = ClientId::new(2);

    fn server() -> MemoryHost {
        MemoryHost::default().with_players([PlayerInfo::new(ID, "Visor", 7, Team::Red)])
    }

    #[test]
    fn nobody_in_the_slot_is_no_such_player() {
        assert_eq!(
            server().handle(ClientId::new(9)).err(),
            Some(HostError::NoSuchPlayer)
        );
    }

    #[test]
    fn the_handle_knows_the_player_and_talks_to_them() {
        let host = server();
        let player = host.handle(ID).expect("the player is there");

        assert_eq!(player.client_id(), ID);
        assert_eq!(player.info().name, "Visor");
        assert_eq!(player.tell("hello"), Ok(()));
        assert_eq!(player.center_print("middle"), Ok(()));
        assert_eq!(host.tells_to(ID), ["hello"]);
        assert_eq!(host.center_prints(), [(ID, "middle".to_owned())]);
    }

    #[test]
    fn the_handle_acts_on_the_player() {
        let host = server();
        let player = host.handle(ID).expect("the player is there");

        assert_eq!(player.put(Team::Blue), Ok(()));
        assert_eq!(player.change(PlayerChange::Health(50)), Ok(()));
        assert_eq!(player.kick("bye"), Ok(()));

        assert_eq!(host.executed(), ["put 2 blue"]);
        assert_eq!(host.changes(), [(ID, PlayerChange::Health(50))]);
        assert_eq!(host.kicks(), [(ID, "bye".to_owned())]);
    }

    #[test]
    fn sounds_and_music_go_to_the_player_alone() {
        let host = server();
        let player = host.handle(ID).expect("the player is there");

        assert_eq!(player.play_sound("sound/a.wav"), Ok(()));
        assert_eq!(player.play_music("music/b.ogg"), Ok(()));
        assert_eq!(player.stop_sound(), Ok(()));
        assert_eq!(player.stop_music(), Ok(()));

        let sent = [
            "playSound sound/a.wav",
            "playMusic music/b.ogg",
            "clearSounds",
            "stopMusic",
        ]
        .map(|command| (ID, command.to_owned()));
        assert_eq!(host.server_commands(), sent);
    }

    #[test]
    fn a_path_that_does_not_fit_is_refused_before_it_is_sent() {
        let host = server();
        let player = host.handle(ID).expect("the player is there");

        for refused in [
            player.play_sound(""),
            player.play_sound("music/b.ogg"),
            player.play_sound("a.wav; quit"),
            player.play_music("sound/a.wav"),
            player.play_music("b.ogg\nquit"),
        ] {
            assert_eq!(refused, Err(HostError::InvalidArgument));
        }
        assert_eq!(host.server_commands(), []);
    }

    #[test]
    fn the_teams_hold_their_players_and_every_team_is_there() {
        let host = MemoryHost::default().with_players([
            PlayerInfo::new(ClientId::new(0), "^1Anarki", 1, Team::Red),
            PlayerInfo::new(ClientId::new(1), "Visor", 2, Team::Red),
            PlayerInfo::new(ClientId::new(2), "Sarge", 3, Team::Spectator),
        ]);

        let teams = host.teams();

        assert_eq!(
            teams
                .each_ref()
                .map(|(team, players)| (*team, players.len())),
            [
                (Team::Free, 0),
                (Team::Red, 2),
                (Team::Blue, 0),
                (Team::Spectator, 1)
            ]
        );
        assert_eq!(teams[1].1[0].clean_name(), "Anarki");
    }

    #[test]
    fn a_handle_works_on_a_host_behind_dyn() {
        let host = server();
        let dynamic: &dyn Host = &host;

        let player = dynamic.handle(ID).expect("the player is there");

        assert_eq!(player.tell("x"), Ok(()));
    }
}

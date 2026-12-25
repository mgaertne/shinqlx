//! The events that follow the game more closely than chat and deaths: the lifecycle of a player,
//! items, objectives, cvars and the texts that pass between the server and its clients.

use crate::types::{ClientId, Team};

/// What a plugin decides about something that is about to happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum Verdict {
    /// It goes on.
    #[default]
    Allow,
    /// It is stopped.
    Block,
}

/// What a plugin decides about a text that the server is about to handle.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum TextVerdict {
    /// The text goes on as it is.
    #[default]
    Pass,
    /// The text is dropped.
    Swallow,
    /// This text goes on instead.
    Replace(String),
}

/// An event that only names a player: the client loaded the map, spawned or used a kamikaze.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ClientEvent {
    /// The player.
    pub client_id: ClientId,
}

impl ClientEvent {
    /// The event for a player.
    #[must_use]
    pub fn new(client_id: ClientId) -> Self {
        Self { client_id }
    }
}

/// A kamikaze exploded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct KamikazeExplodeEvent {
    /// The player whose kamikaze it was.
    pub client_id: ClientId,
    /// Whether the player set it off, and it did not go off by itself.
    pub on_demand: bool,
}

impl KamikazeExplodeEvent {
    /// The event for an exploding kamikaze.
    #[must_use]
    pub fn new(client_id: ClientId, on_demand: bool) -> Self {
        Self {
            client_id,
            on_demand,
        }
    }
}

/// A player fired a weapon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct WeaponFiredEvent {
    /// The player.
    pub client_id: ClientId,
    /// The number of the weapon, as the game numbers them (`1` is the gauntlet).
    pub weapon: i32,
}

impl WeaponFiredEvent {
    /// The event for a shot.
    #[must_use]
    pub fn new(client_id: ClientId, weapon: i32) -> Self {
        Self { client_id, weapon }
    }
}

/// A player got closer to an objective of the game mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ObjectiveEvent<'a> {
    /// The player.
    pub client_id: ClientId,
    /// What the player did, in the words of the game, for example a flag capture.
    pub kind: &'a str,
    /// How often the player did it in this game, including now.
    pub count: i32,
}

impl<'a> ObjectiveEvent<'a> {
    /// The event for a step toward an objective.
    #[must_use]
    pub fn new(client_id: ClientId, kind: &'a str, count: i32) -> Self {
        Self {
            client_id,
            kind,
            count,
        }
    }
}

/// A player earned a medal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct MedalEvent<'a> {
    /// The player.
    pub client_id: ClientId,
    /// The medal, in the words of the game, for example `EXCELLENT`.
    pub medal: &'a str,
    /// How many of that medal the player has now.
    pub total: i32,
}

impl<'a> MedalEvent<'a> {
    /// The event for a medal.
    #[must_use]
    pub fn new(client_id: ClientId, medal: &'a str, total: i32) -> Self {
        Self {
            client_id,
            medal,
            total,
        }
    }
}

/// The status of a flag changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct FlagStatusEvent {
    /// The team the flag belongs to.
    pub team: Team,
    /// The status of the flag, as the game numbers it: at its base, carried, dropped.
    pub status: i32,
    /// The player who carries the flag, if somebody does.
    pub carrier: Option<ClientId>,
}

impl FlagStatusEvent {
    /// The event for a flag.
    #[must_use]
    pub fn new(team: Team, status: i32, carrier: Option<ClientId>) -> Self {
        Self {
            team,
            status,
            carrier,
        }
    }
}

/// A cvar changed its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct CvarChangedEvent<'a> {
    /// The name of the cvar.
    pub name: &'a str,
    /// The value it had.
    pub old_value: &'a str,
    /// The value it has now.
    pub new_value: &'a str,
}

impl<'a> CvarChangedEvent<'a> {
    /// The event for a cvar that changed.
    #[must_use]
    pub fn new(name: &'a str, old_value: &'a str, new_value: &'a str) -> Self {
        Self {
            name,
            old_value,
            new_value,
        }
    }
}

/// A player picks an item up or touches one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ItemEvent<'a> {
    /// The player.
    pub client_id: ClientId,
    /// The entity of the item.
    pub entity_id: i32,
    /// The class of the item, for example `item_armor_body`.
    pub classname: &'a str,
}

impl<'a> ItemEvent<'a> {
    /// The event for an item.
    #[must_use]
    pub fn new(client_id: ClientId, entity_id: i32, classname: &'a str) -> Self {
        Self {
            client_id,
            entity_id,
            classname,
        }
    }
}

/// The server is told to change the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct MapChangeEvent<'a> {
    /// The map that is asked for, as it was typed.
    pub map: &'a str,
    /// The factory that comes with it, if the command names one.
    pub factory: Option<&'a str>,
}

impl<'a> MapChangeEvent<'a> {
    /// The event for a change of the map.
    #[must_use]
    pub fn new(map: &'a str, factory: Option<&'a str>) -> Self {
        Self { map, factory }
    }
}

/// A client sent a command to the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ClientCommandEvent<'a> {
    /// The client.
    pub client_id: ClientId,
    /// The command with its arguments, for example `say hello`.
    pub command: &'a str,
}

impl<'a> ClientCommandEvent<'a> {
    /// The event for a command of a client.
    #[must_use]
    pub fn new(client_id: ClientId, command: &'a str) -> Self {
        Self { client_id, command }
    }
}

/// The server is about to send a command to a client, or to everybody.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ServerCommandEvent<'a> {
    /// The client that gets it, `None` if every client does.
    pub client_id: Option<ClientId>,
    /// The command with its arguments.
    pub command: &'a str,
}

impl<'a> ServerCommandEvent<'a> {
    /// The event for a command of the server.
    #[must_use]
    pub fn new(client_id: Option<ClientId>, command: &'a str) -> Self {
        Self { client_id, command }
    }
}

/// The server is about to print a text on its console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConsolePrintEvent<'a> {
    /// The text.
    pub text: &'a str,
}

impl<'a> ConsolePrintEvent<'a> {
    /// The event for a text on the console.
    #[must_use]
    pub fn new(text: &'a str) -> Self {
        Self { text }
    }
}

/// The game is about to change a configstring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConfigstringEvent<'a> {
    /// The index of the configstring.
    pub index: u32,
    /// The value it is about to get.
    pub value: &'a str,
}

impl<'a> ConfigstringEvent<'a> {
    /// The event for a configstring.
    #[must_use]
    pub fn new(index: u32, value: &'a str) -> Self {
        Self { index, value }
    }
}

/// An administrator typed a command in the console of the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct RconEvent<'a> {
    /// The command with its arguments.
    pub command: &'a str,
}

impl<'a> RconEvent<'a> {
    /// The event for a console command.
    #[must_use]
    pub fn new(command: &'a str) -> Self {
        Self { command }
    }
}

#[cfg(test)]
mod events_tests {
    use pretty_assertions::assert_eq;

    use super::{
        ClientCommandEvent, ClientEvent, ConfigstringEvent, ConsolePrintEvent, CvarChangedEvent,
        FlagStatusEvent, ItemEvent, KamikazeExplodeEvent, MapChangeEvent, MedalEvent,
        ObjectiveEvent, RconEvent, ServerCommandEvent, TextVerdict, Verdict, WeaponFiredEvent,
    };
    use crate::types::{ClientId, Team};

    #[test]
    fn the_events_keep_what_they_are_given() {
        let id = ClientId::new(4);

        assert_eq!(ClientEvent::new(id).client_id, id);
        let kamikaze = KamikazeExplodeEvent::new(id, true);
        assert_eq!((kamikaze.client_id, kamikaze.on_demand), (id, true));
        let shot = WeaponFiredEvent::new(id, 7);
        assert_eq!((shot.client_id, shot.weapon), (id, 7));
        let objective = ObjectiveEvent::new(id, "CAPTURE", 3);
        assert_eq!((objective.kind, objective.count), ("CAPTURE", 3));
        let medal = MedalEvent::new(id, "EXCELLENT", 2);
        assert_eq!((medal.medal, medal.total), ("EXCELLENT", 2));
        let flag = FlagStatusEvent::new(Team::Red, 1, Some(id));
        assert_eq!(
            (flag.team, flag.status, flag.carrier),
            (Team::Red, 1, Some(id))
        );
        let cvar = CvarChangedEvent::new("g_gravity", "800", "400");
        assert_eq!(
            (cvar.name, cvar.old_value, cvar.new_value),
            ("g_gravity", "800", "400")
        );
        let item = ItemEvent::new(id, 90, "item_armor_body");
        assert_eq!(
            (item.client_id, item.entity_id, item.classname),
            (id, 90, "item_armor_body")
        );
        let map = MapChangeEvent::new("campgrounds", Some("ca"));
        assert_eq!((map.map, map.factory), ("campgrounds", Some("ca")));
        let client_command = ClientCommandEvent::new(id, "team red");
        assert_eq!(
            (client_command.client_id, client_command.command),
            (id, "team red")
        );
        let server_command = ServerCommandEvent::new(None, "print \"hi\"");
        assert_eq!(
            (server_command.client_id, server_command.command),
            (None, "print \"hi\"")
        );
        assert_eq!(ConsolePrintEvent::new("text").text, "text");
        let configstring = ConfigstringEvent::new(3, "value");
        assert_eq!((configstring.index, configstring.value), (3, "value"));
        assert_eq!(RconEvent::new("status").command, "status");
    }

    #[test]
    fn what_is_not_decided_goes_on() {
        assert_eq!(Verdict::default(), Verdict::Allow);
        assert_eq!(TextVerdict::default(), TextVerdict::Pass);
    }
}

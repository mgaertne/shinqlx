//! The plain values that the events and the host talk about.

use core::fmt;

/// The slot of a client on the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClientId(i32);

impl ClientId {
    /// The client in the slot `id`.
    #[must_use]
    pub const fn new(id: i32) -> Self {
        Self(id)
    }

    /// The number of the slot.
    #[must_use]
    pub const fn get(self) -> i32 {
        self.0
    }
}

impl From<i32> for ClientId {
    fn from(id: i32) -> Self {
        Self::new(id)
    }
}

impl fmt::Display for ClientId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The team a player plays in.
///
/// A team is read from the text that players type, in any case, and shown the same way:
///
/// ```
/// use shinqlx_plugin_api::Team;
///
/// assert_eq!("RED".parse::<Team>(), Ok(Team::Red));
/// assert_eq!("spec".parse::<Team>(), Ok(Team::Spectator));
/// assert!("orange".parse::<Team>().is_err());
/// assert_eq!(Team::Blue.to_string(), "blue");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Team {
    /// Everybody against everybody, as in free for all.
    Free,
    /// The red team.
    Red,
    /// The blue team.
    Blue,
    /// Watching without playing.
    Spectator,
}

/// The text is no name of the thing that was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub struct ParseNameError {
    kind: &'static str,
}

impl fmt::Display for ParseNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "that is no {}", self.kind)
    }
}

impl core::error::Error for ParseNameError {}

fn simplified(text: &str) -> String {
    text.chars()
        .filter(|character| !matches!(character, ' ' | '_' | '-'))
        .flat_map(char::to_lowercase)
        .collect()
}

impl Team {
    /// The name of the team in lower case, as the commands of the server write it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::Red => "red",
            Self::Blue => "blue",
            Self::Spectator => "spectator",
        }
    }
}

impl fmt::Display for Team {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl core::str::FromStr for Team {
    type Err = ParseNameError;

    /// Reads `free`, `red`, `blue`, `spectator` and `spec`, in any case.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match simplified(text).as_str() {
            "free" => Ok(Self::Free),
            "red" => Ok(Self::Red),
            "blue" => Ok(Self::Blue),
            "spectator" | "spec" => Ok(Self::Spectator),
            _ => Err(ParseNameError { kind: "team" }),
        }
    }
}

/// The team a player asks for with the `team` command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TeamChoice {
    /// A team the player named.
    Team(Team),
    /// The player leaves the choice to the server.
    Any,
}

/// Who a chat message is meant for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ChatScope {
    /// Everybody on the server.
    Everybody,
    /// The team of the player.
    Team,
}

/// What hurt or killed a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum MeansOfDeath {
    /// The server does not tell what it was.
    #[default]
    Unknown,
    /// The shotgun.
    Shotgun,
    /// The gauntlet.
    Gauntlet,
    /// The machine gun.
    Machinegun,
    /// A grenade that hit directly.
    Grenade,
    /// The blast of a grenade.
    GrenadeSplash,
    /// A rocket that hit directly.
    Rocket,
    /// The blast of a rocket.
    RocketSplash,
    /// A plasma shot that hit directly.
    Plasma,
    /// The splash of a plasma shot.
    PlasmaSplash,
    /// The railgun.
    Railgun,
    /// The lightning gun.
    Lightning,
    /// A BFG shot that hit directly.
    Bfg,
    /// The blast of a BFG shot.
    BfgSplash,
    /// Drowning.
    Water,
    /// Slime.
    Slime,
    /// Lava.
    Lava,
    /// Being crushed by a door or a platform.
    Crush,
    /// A telefrag.
    Telefrag,
    /// A fall from too high.
    Falling,
    /// The player killed themselves.
    Suicide,
    /// A laser of the map.
    TargetLaser,
    /// A hurt trigger of the map.
    TriggerHurt,
    /// The nail gun.
    Nail,
    /// The chain gun.
    Chaingun,
    /// A proximity mine.
    ProximityMine,
    /// A kamikaze.
    Kamikaze,
    /// The juiced powerup.
    Juiced,
    /// The grappling hook.
    Grapple,
    /// A change of the team.
    SwitchTeams,
    /// Thawing in Freeze Tag.
    Thaw,
    /// A discharge of the lightning gun under water.
    LightningDischarge,
    /// The heavy machine gun.
    Hmg,
    /// A headshot of the railgun.
    RailgunHeadshot,
}

impl MeansOfDeath {
    /// All the causes, in the order of the numbers that the game gives them.
    pub const ALL: [Self; 34] = [
        Self::Unknown,
        Self::Shotgun,
        Self::Gauntlet,
        Self::Machinegun,
        Self::Grenade,
        Self::GrenadeSplash,
        Self::Rocket,
        Self::RocketSplash,
        Self::Plasma,
        Self::PlasmaSplash,
        Self::Railgun,
        Self::Lightning,
        Self::Bfg,
        Self::BfgSplash,
        Self::Water,
        Self::Slime,
        Self::Lava,
        Self::Crush,
        Self::Telefrag,
        Self::Falling,
        Self::Suicide,
        Self::TargetLaser,
        Self::TriggerHurt,
        Self::Nail,
        Self::Chaingun,
        Self::ProximityMine,
        Self::Kamikaze,
        Self::Juiced,
        Self::Grapple,
        Self::SwitchTeams,
        Self::Thaw,
        Self::LightningDischarge,
        Self::Hmg,
        Self::RailgunHeadshot,
    ];
}

/// What the server knows about a player.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PlayerInfo {
    /// The slot of the player.
    pub client_id: ClientId,
    /// The name as the player shows it, with the color codes.
    pub name: String,
    /// The Steam ID of the player.
    pub steam_id: u64,
    /// The team the player plays in.
    pub team: Team,
    /// The IP address the client connected from, without the port; empty if the server does not
    /// know it.
    pub ip: String,
    /// Whether the player is a bot of the server, not somebody on the network.
    pub is_bot: bool,
}

/// What a plugin can change about a player in the game.
///
/// ```
/// use shinqlx_plugin_api::testing::MemoryHost;
/// use shinqlx_plugin_api::{ClientId, Host, PlayerChange, PlayerInfo, Team, Weapon};
///
/// let id = ClientId::new(1);
/// let host = MemoryHost::default().with_player(PlayerInfo::new(id, "Ada", 1, Team::Red));
///
/// host.change_player(id, PlayerChange::Health(200)).expect("the player is there");
/// host.change_player(id, PlayerChange::Weapon(Weapon::Railgun)).expect("the player is there");
///
/// assert_eq!(
///     host.changes(),
///     [
///         (id, PlayerChange::Health(200)),
///         (id, PlayerChange::Weapon(Weapon::Railgun)),
///     ]
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum PlayerChange {
    /// Sets the health.
    Health(i32),
    /// Sets the armor.
    Armor(i32),
    /// Sets the score.
    Score(i32),
    /// Switches noclip on or off.
    Noclip(bool),
    /// Spawns the player again.
    Spawn,
    /// Makes the weapon the one in use.
    Weapon(Weapon),
    /// Sets which weapons the player holds, in the order of [`Weapon::number`].
    Weapons([bool; 15]),
    /// Sets the ammo for each weapon, in the order of [`Weapon::number`].
    Ammos([i32; 15]),
    /// Sets how long the powerups last, in milliseconds.
    Powerups(Powerups),
    /// Gives the player the holdable item.
    Holdable(Holdable),
    /// Takes the holdable item away and drops it, if the player carries one.
    DropHoldable,
    /// Sets the flight.
    Flight(Flight),
    /// Makes the player invulnerable for the milliseconds.
    Invulnerability(i32),
    /// Sets the velocity.
    Velocity([f32; 3]),
    /// Moves the player to the position.
    Position([f32; 3]),
    /// Sets what the server lets the player do.
    Privileges(PrivilegeLevel),
}

/// The permission level of the owner of the server, who may run every command.
pub const OWNER_LEVEL: i32 = 5;

/// The index of the configstring of the first client; the one of client `n` is `CS_PLAYERS + n`.
pub const CS_PLAYERS: u32 = 529;

/// The number of client slots that a server can have at most.
pub const MAX_CLIENTS: u32 = 64;

/// The votes of the vote that is running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct VoteCount {
    /// How many players voted yes.
    pub yes: i32,
    /// How many players voted no.
    pub no: i32,
}

impl VoteCount {
    /// The count of a vote.
    #[must_use]
    pub fn new(yes: i32, no: i32) -> Self {
        Self { yes, no }
    }
}

/// What the game knows about a player in the game: how well the player is and how the player did.
///
/// The fields are public to read and to set when a test builds one with [`PlayerState::new`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub struct PlayerState {
    /// Whether the player is alive.
    pub alive: bool,
    /// Whether the player is frozen, as in Freeze Tag.
    pub frozen: bool,
    /// The health of the player.
    pub health: i32,
    /// The armor of the player.
    pub armor: i32,
    /// The weapon in use, `None` if the player holds none.
    pub weapon: Option<Weapon>,
    /// How far the player is connected.
    pub connection_state: ConnectionState,
    /// What the server lets the player do, apart from the permission levels of the commands.
    pub privilege: PrivilegeLevel,
    /// Where the player is.
    pub position: [f32; 3],
    /// How fast the player moves.
    pub velocity: [f32; 3],
    /// The score of the player.
    pub score: i32,
    /// The kills of the player in this game.
    pub kills: i32,
    /// The deaths of the player in this game.
    pub deaths: i32,
    /// The damage the player dealt in this game.
    pub damage_dealt: i32,
    /// The damage the player took in this game.
    pub damage_taken: i32,
    /// How long the player has been on a team, in milliseconds.
    pub time_on_team: i32,
    /// The ping of the player in milliseconds.
    pub ping: i32,
    /// Which weapons the player holds, in the order of [`Weapon::number`] from the gauntlet on.
    pub weapons: [bool; 15],
    /// The ammo of the player for each weapon, in the order of [`Weapon::number`].
    pub ammo: [i32; 15],
    /// How long the powerups of the player last, in milliseconds.
    pub powerups: Powerups,
    /// The holdable item the player carries, `None` if there is none.
    pub holdable: Option<Holdable>,
    /// The flight of the player.
    pub flight: Flight,
}

/// How long each powerup of a player lasts, in milliseconds, `0` for none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct Powerups {
    /// Quad damage.
    pub quad: i32,
    /// The battle suit.
    pub battlesuit: i32,
    /// Haste.
    pub haste: i32,
    /// Invisibility.
    pub invisibility: i32,
    /// Regeneration.
    pub regeneration: i32,
    /// Invulnerability.
    pub invulnerability: i32,
}

impl Powerups {
    /// The times in the order of the game: quad, battle suit, haste, invisibility, regeneration,
    /// invulnerability.
    #[must_use]
    pub const fn to_array(self) -> [i32; 6] {
        [
            self.quad,
            self.battlesuit,
            self.haste,
            self.invisibility,
            self.regeneration,
            self.invulnerability,
        ]
    }

    /// The powerups from the times in the order of [`to_array`](Self::to_array).
    #[must_use]
    pub const fn from_array(times: [i32; 6]) -> Self {
        Self {
            quad: times[0],
            battlesuit: times[1],
            haste: times[2],
            invisibility: times[3],
            regeneration: times[4],
            invulnerability: times[5],
        }
    }
}

/// The flight of a player who carries the flight holdable item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct Flight {
    /// The fuel that is left.
    pub fuel: i32,
    /// The fuel of a full tank.
    pub max_fuel: i32,
    /// How strong the thrust is.
    pub thrust: i32,
    /// How fast the tank fills up again.
    pub refuel: i32,
}

impl Flight {
    /// The values in the order of the game: fuel, tank, thrust, refuel.
    #[must_use]
    pub const fn to_array(self) -> [i32; 4] {
        [self.fuel, self.max_fuel, self.thrust, self.refuel]
    }

    /// The flight from the values in the order of [`to_array`](Self::to_array).
    #[must_use]
    pub const fn from_array(values: [i32; 4]) -> Self {
        Self {
            fuel: values[0],
            max_fuel: values[1],
            thrust: values[2],
            refuel: values[3],
        }
    }
}

/// The holdable items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Holdable {
    /// The personal teleporter.
    Teleporter,
    /// The medkit.
    MedKit,
    /// Flight.
    Flight,
    /// Kamikaze.
    Kamikaze,
    /// The portal.
    Portal,
    /// Invulnerability.
    Invulnerability,
}

impl Holdable {
    /// The number the game gives the item.
    #[must_use]
    pub const fn number(self) -> i32 {
        match self {
            Self::Teleporter => 27,
            Self::MedKit => 28,
            Self::Flight => 34,
            Self::Kamikaze => 37,
            Self::Portal => 38,
            Self::Invulnerability => 39,
        }
    }

    /// The name of the item in lower case.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Teleporter => "teleporter",
            Self::MedKit => "medkit",
            Self::Flight => "flight",
            Self::Kamikaze => "kamikaze",
            Self::Portal => "portal",
            Self::Invulnerability => "invulnerability",
        }
    }

    /// The item with the number, `None` for none or an unknown one.
    #[must_use]
    pub const fn from_number(number: i32) -> Option<Self> {
        match number {
            27 => Some(Self::Teleporter),
            28 => Some(Self::MedKit),
            34 => Some(Self::Flight),
            37 => Some(Self::Kamikaze),
            38 => Some(Self::Portal),
            39 => Some(Self::Invulnerability),
            _ => None,
        }
    }
}

impl PlayerState {
    /// A player that is alive and in the game, with no health, no score and no ping yet.
    #[must_use]
    pub fn new() -> Self {
        Self {
            alive: true,
            connection_state: ConnectionState::Active,
            ..Self::default()
        }
    }
}

impl fmt::Display for Holdable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl core::str::FromStr for Holdable {
    type Err = ParseNameError;

    /// Reads the name of an item (`medkit`, `med kit`, `Med_Kit`, ...), in any case.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let wanted = simplified(text);
        [27, 28, 34, 37, 38, 39]
            .into_iter()
            .filter_map(Self::from_number)
            .find(|item| item.name() == wanted)
            .ok_or(ParseNameError {
                kind: "holdable item",
            })
    }
}

/// The weapons of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Weapon {
    /// The gauntlet.
    Gauntlet,
    /// The machine gun.
    MachineGun,
    /// The shotgun.
    Shotgun,
    /// The grenade launcher.
    GrenadeLauncher,
    /// The rocket launcher.
    RocketLauncher,
    /// The lightning gun.
    Lightning,
    /// The railgun.
    Railgun,
    /// The plasma gun.
    PlasmaGun,
    /// The BFG.
    Bfg,
    /// The grappling hook.
    GrapplingHook,
    /// The nail gun.
    NailGun,
    /// The proximity mine launcher.
    ProxLauncher,
    /// The chain gun.
    ChainGun,
    /// The heavy machine gun.
    Hmg,
    /// No weapon, the bare hands.
    Hands,
}

impl Weapon {
    /// The number the game gives the weapon.
    #[must_use]
    pub const fn number(self) -> i32 {
        match self {
            Self::Gauntlet => 1,
            Self::MachineGun => 2,
            Self::Shotgun => 3,
            Self::GrenadeLauncher => 4,
            Self::RocketLauncher => 5,
            Self::Lightning => 6,
            Self::Railgun => 7,
            Self::PlasmaGun => 8,
            Self::Bfg => 9,
            Self::GrapplingHook => 10,
            Self::NailGun => 11,
            Self::ProxLauncher => 12,
            Self::ChainGun => 13,
            Self::Hmg => 14,
            Self::Hands => 15,
        }
    }

    /// The name of the weapon in lower case, without spaces.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Gauntlet => "gauntlet",
            Self::MachineGun => "machinegun",
            Self::Shotgun => "shotgun",
            Self::GrenadeLauncher => "grenadelauncher",
            Self::RocketLauncher => "rocketlauncher",
            Self::Lightning => "lightning",
            Self::Railgun => "railgun",
            Self::PlasmaGun => "plasmagun",
            Self::Bfg => "bfg",
            Self::GrapplingHook => "grapplinghook",
            Self::NailGun => "nailgun",
            Self::ProxLauncher => "proxlauncher",
            Self::ChainGun => "chaingun",
            Self::Hmg => "hmg",
            Self::Hands => "hands",
        }
    }

    /// The short name that the Python plugins use: `rg` for the railgun.
    const fn code(self) -> &'static str {
        match self {
            Self::Gauntlet => "g",
            Self::MachineGun => "mg",
            Self::Shotgun => "sg",
            Self::GrenadeLauncher => "gl",
            Self::RocketLauncher => "rl",
            Self::Lightning => "lg",
            Self::Railgun => "rg",
            Self::PlasmaGun => "pg",
            Self::Bfg => "bfg",
            Self::GrapplingHook => "gh",
            Self::NailGun => "ng",
            Self::ProxLauncher => "pl",
            Self::ChainGun => "cg",
            Self::Hmg => "hmg",
            Self::Hands => "hands",
        }
    }

    /// The weapon with the number of the game, `None` for no weapon (`0`) and for a number that is
    /// unknown.
    #[must_use]
    pub const fn from_number(number: i32) -> Option<Self> {
        match number {
            1 => Some(Self::Gauntlet),
            2 => Some(Self::MachineGun),
            3 => Some(Self::Shotgun),
            4 => Some(Self::GrenadeLauncher),
            5 => Some(Self::RocketLauncher),
            6 => Some(Self::Lightning),
            7 => Some(Self::Railgun),
            8 => Some(Self::PlasmaGun),
            9 => Some(Self::Bfg),
            10 => Some(Self::GrapplingHook),
            11 => Some(Self::NailGun),
            12 => Some(Self::ProxLauncher),
            13 => Some(Self::ChainGun),
            14 => Some(Self::Hmg),
            15 => Some(Self::Hands),
            _ => None,
        }
    }
}

impl fmt::Display for Weapon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl core::str::FromStr for Weapon {
    type Err = ParseNameError;

    /// Reads the name of a weapon (`railgun`, `Rocket Launcher`, ...) or its short name (`rg`, `rl`), in
    /// any case.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let wanted = simplified(text);
        (1..=15)
            .filter_map(Self::from_number)
            .find(|weapon| weapon.name() == wanted || weapon.code() == wanted)
            .ok_or(ParseNameError { kind: "weapon" })
    }
}

/// How far a client is connected to the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum ConnectionState {
    /// The slot is not used.
    #[default]
    Free,
    /// The client has gone and the slot is not reused for a moment.
    Zombie,
    /// The client is connecting and has no game state yet.
    Connected,
    /// The game state has been sent, but the client has not played yet.
    Primed,
    /// The client is in the game.
    Active,
}

impl ConnectionState {
    /// The number the server gives the state.
    #[must_use]
    pub const fn number(self) -> i32 {
        match self {
            Self::Free => 0,
            Self::Zombie => 1,
            Self::Connected => 2,
            Self::Primed => 3,
            Self::Active => 4,
        }
    }

    /// The state with the number of the server, `None` for a number that is unknown.
    #[must_use]
    pub const fn from_number(number: i32) -> Option<Self> {
        match number {
            0 => Some(Self::Free),
            1 => Some(Self::Zombie),
            2 => Some(Self::Connected),
            3 => Some(Self::Primed),
            4 => Some(Self::Active),
            _ => None,
        }
    }
}

/// What the server lets a player do, as the game keeps it for the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum PrivilegeLevel {
    /// The player is banned.
    Banned,
    /// The player has no privileges.
    #[default]
    None,
    /// The player is a moderator.
    Moderator,
    /// The player is an admin.
    Admin,
    /// The player is the owner of the server.
    Root,
}

impl PrivilegeLevel {
    /// The number the game gives the level.
    #[must_use]
    pub const fn number(self) -> i32 {
        match self {
            Self::Banned => -1,
            Self::None => 0,
            Self::Moderator => 1,
            Self::Admin => 2,
            Self::Root => 3,
        }
    }

    /// The level with the number of the game, `None` for a number that is unknown.
    #[must_use]
    pub const fn from_number(number: i32) -> Option<Self> {
        match number {
            -1 => Some(Self::Banned),
            0 => Some(Self::None),
            1 => Some(Self::Moderator),
            2 => Some(Self::Admin),
            3 => Some(Self::Root),
            _ => None,
        }
    }
}

/// Where a game is on its way from the warmup to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GameState {
    /// The players are warming up and the game has not started.
    Warmup,
    /// The countdown to the start runs.
    Countdown,
    /// The game is on.
    InProgress,
}

/// Where a round of a round based game is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RoundState {
    /// Before the first round.
    Pregame,
    /// The players get ready for the round.
    RoundWarmup,
    /// The teams are shuffled between the rounds.
    RoundShuffle,
    /// The round is on.
    RoundBegun,
    /// The round has been decided.
    RoundOver,
    /// After the last round.
    Postgame,
}

/// The game that is running: the map, the factory, how far it is, the scores and the limits.
///
/// The fields are public to read and to set when a test builds one with [`GameInfo::new`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct GameInfo {
    /// The short name of the map.
    pub map: String,
    /// The short name of the factory the game runs on.
    pub factory: String,
    /// How far the game is, `None` if the server does not tell.
    pub state: Option<GameState>,
    /// Where the round is, `None` if there is no level or no round.
    pub round_state: Option<RoundState>,
    /// The score of the red team.
    pub red_score: i32,
    /// The score of the blue team.
    pub blue_score: i32,
    /// The time limit in minutes, `0` for none.
    pub timelimit: i32,
    /// The frag limit, `0` for none.
    pub fraglimit: i32,
    /// The number of rounds, `0` for no limit.
    pub roundlimit: i32,
    /// The time limit of a round in seconds, `0` for none.
    pub roundtimelimit: i32,
    /// The score limit, `0` for none.
    pub scorelimit: i32,
    /// The capture limit, `0` for none.
    pub capturelimit: i32,
    /// The size of a team.
    pub teamsize: i32,
    /// The number of slots on the server.
    pub maxclients: i32,
}

impl GameInfo {
    /// A game on the map and the factory, with no state, no scores and no limits.
    #[must_use]
    pub fn new(map: impl Into<String>, factory: impl Into<String>) -> Self {
        Self {
            map: map.into(),
            factory: factory.into(),
            state: None,
            round_state: None,
            red_score: 0,
            blue_score: 0,
            timelimit: 0,
            fraglimit: 0,
            roundlimit: 0,
            roundtimelimit: 0,
            scorelimit: 0,
            capturelimit: 0,
            teamsize: 0,
            maxclients: 0,
        }
    }
}

impl PlayerInfo {
    /// The information about the player in the slot `client_id`.
    #[must_use]
    pub fn new(client_id: ClientId, name: impl Into<String>, steam_id: u64, team: Team) -> Self {
        Self {
            client_id,
            name: name.into(),
            steam_id,
            team,
            ip: String::new(),
            is_bot: false,
        }
    }

    /// The same player, but a bot of the server.
    #[must_use]
    pub const fn with_bot(mut self) -> Self {
        self.is_bot = true;
        self
    }

    /// The name without the color codes, which is what to compare and to sort by.
    #[must_use]
    pub fn clean_name(&self) -> String {
        crate::text::clean_text(&self.name)
    }

    /// The same player, a bot of the server if `is_bot`.
    #[must_use]
    pub const fn with_bot_if(mut self, is_bot: bool) -> Self {
        self.is_bot = is_bot;
        self
    }

    /// The same player, connected from the IP address.
    #[must_use]
    pub fn with_ip(mut self, ip: impl Into<String>) -> Self {
        self.ip = ip.into();
        self
    }
}

/// The flags of a cvar that is created, as the engine knows them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CvarFlags(i32);

impl CvarFlags {
    /// The value is kept in the config file of the server.
    pub const ARCHIVE: Self = Self(1);
    /// The value can be changed with cheats on only.
    pub const CHEAT: Self = Self(512);
    /// The value can be set at the start of the server only.
    pub const INIT: Self = Self(16);
    /// A new value takes effect at the next start of the game.
    pub const LATCH: Self = Self(32);
    /// No flag.
    pub const NONE: Self = Self(0);
    /// The value stays when the game restarts.
    pub const NORESTART: Self = Self(1024);
    /// The value cannot be changed from the console.
    pub const ROM: Self = Self(64);
    /// The value is part of the info that a server query shows.
    pub const SERVERINFO: Self = Self(4);
    /// The value is part of the system info.
    pub const SYSTEMINFO: Self = Self(8);
    /// The cvar does not live longer than the game.
    pub const TEMP: Self = Self(256);
    /// The value is part of the user info of a client.
    pub const USERINFO: Self = Self(2);

    /// The flags as the engine writes them.
    #[must_use]
    pub const fn bits(self) -> i32 {
        self.0
    }

    /// The flags from the number that the engine writes.
    #[must_use]
    pub const fn from_bits(bits: i32) -> Self {
        Self(bits)
    }
}

impl core::ops::BitOr for CvarFlags {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

#[cfg(test)]
mod types_tests {
    use pretty_assertions::assert_eq;

    use super::{
        ClientId, ConnectionState, CvarFlags, Flight, Holdable, ParseNameError, PlayerInfo,
        PlayerState, Powerups, PrivilegeLevel, Team, Weapon,
    };

    #[test]
    fn a_team_is_written_and_read_by_its_name() {
        for team in [Team::Free, Team::Red, Team::Blue, Team::Spectator] {
            assert_eq!(team.to_string().parse::<Team>(), Ok(team));
        }
        assert_eq!("SPEC".parse::<Team>(), Ok(Team::Spectator));
        assert_eq!("Red".parse::<Team>(), Ok(Team::Red));
        assert_eq!(
            "green".parse::<Team>().map_err(|error| error.to_string()),
            Err("that is no team".to_owned())
        );
    }

    #[test]
    fn a_weapon_is_written_and_read_by_its_name_or_its_short_name() {
        for number in 1..=15 {
            let weapon = Weapon::from_number(number).expect("a weapon of the game");
            assert_eq!(weapon.to_string().parse::<Weapon>(), Ok(weapon));
        }
        assert_eq!("rg".parse::<Weapon>(), Ok(Weapon::Railgun));
        assert_eq!(
            "Rocket Launcher".parse::<Weapon>(),
            Ok(Weapon::RocketLauncher)
        );
        assert_eq!("plasma_gun".parse::<Weapon>(), Ok(Weapon::PlasmaGun));
        assert_eq!(
            "sword".parse::<Weapon>(),
            Err(ParseNameError { kind: "weapon" })
        );
    }

    #[test]
    fn a_holdable_item_is_written_and_read_by_its_name() {
        for number in [27, 28, 34, 37, 38, 39] {
            let item = Holdable::from_number(number).expect("a holdable item of the game");
            assert_eq!(item.to_string().parse::<Holdable>(), Ok(item));
        }
        assert_eq!("Med Kit".parse::<Holdable>(), Ok(Holdable::MedKit));
        assert_eq!(
            "boots"
                .parse::<Holdable>()
                .map_err(|error| error.to_string()),
            Err("that is no holdable item".to_owned())
        );
    }

    #[test]
    fn the_powerups_the_flight_and_the_holdable_keep_the_order_of_the_game() {
        let powerups = Powerups::from_array([1, 2, 3, 4, 5, 6]);

        assert_eq!(powerups.haste, 3);
        assert_eq!(powerups.to_array(), [1, 2, 3, 4, 5, 6]);
        assert_eq!(Flight::from_array([9, 8, 7, 6]).max_fuel, 8);
        assert_eq!(Flight::from_array([9, 8, 7, 6]).to_array(), [9, 8, 7, 6]);
        assert_eq!(Holdable::from_number(34), Some(Holdable::Flight));
        assert_eq!(Holdable::from_number(0), None);
        assert_eq!(Holdable::Portal.number(), 38);
    }

    #[test]
    fn cvar_flags_combine_and_keep_the_numbers_of_the_engine() {
        let flags = CvarFlags::ARCHIVE | CvarFlags::LATCH;

        assert_eq!(flags.bits(), 33);
        assert_eq!(CvarFlags::from_bits(33), flags);
        assert_eq!(CvarFlags::default(), CvarFlags::NONE);
        assert_eq!(CvarFlags::NORESTART.bits(), 1024);
    }

    #[test]
    fn every_weapon_has_its_own_number_and_is_found_by_it() {
        let numbers = (1..=15)
            .map(|number| Weapon::from_number(number).map(Weapon::number))
            .collect::<Vec<_>>();

        assert_eq!(numbers, (1..=15).map(Some).collect::<Vec<_>>());
    }

    #[test]
    fn no_weapon_and_unknown_numbers_are_no_weapon() {
        assert_eq!(Weapon::from_number(0), None);
        assert_eq!(Weapon::from_number(16), None);
        assert_eq!(Weapon::from_number(-1), None);
    }

    #[test]
    fn the_connection_states_and_the_privilege_levels_keep_their_numbers() {
        let states = (0..=4)
            .map(ConnectionState::from_number)
            .collect::<Vec<_>>();
        let levels = (-1..=3)
            .map(PrivilegeLevel::from_number)
            .collect::<Vec<_>>();

        assert_eq!(
            states
                .iter()
                .map(|state| state.map(ConnectionState::number))
                .collect::<Vec<_>>(),
            (0..=4).map(Some).collect::<Vec<_>>()
        );
        assert_eq!(
            levels
                .iter()
                .map(|level| level.map(PrivilegeLevel::number))
                .collect::<Vec<_>>(),
            (-1..=3).map(Some).collect::<Vec<_>>()
        );
        assert_eq!(ConnectionState::from_number(5), None);
        assert_eq!(PrivilegeLevel::from_number(4), None);
    }

    #[test]
    fn a_new_player_state_is_alive_and_in_the_game_without_privileges() {
        let state = PlayerState::new();

        assert_eq!(
            (
                state.alive,
                state.connection_state,
                state.privilege,
                state.weapon
            ),
            (true, ConnectionState::Active, PrivilegeLevel::None, None)
        );
    }

    #[test]
    fn a_client_id_is_the_number_of_its_slot() {
        let id = ClientId::from(7);

        assert_eq!(id.get(), 7);
        assert_eq!(id, ClientId::new(7));
        assert_eq!(id.to_string(), "7");
    }

    #[test]
    fn the_client_ids_are_ordered_by_slot() {
        assert!(ClientId::new(2) < ClientId::new(10));
    }

    #[test]
    fn player_info_keeps_what_it_is_given() {
        let player = PlayerInfo::new(ClientId::new(3), "^1bob", 76_561_198_000_000_000, Team::Red);

        assert_eq!(player.client_id, ClientId::new(3));
        assert_eq!(player.name, "^1bob");
        assert_eq!(player.steam_id, 76_561_198_000_000_000);
        assert_eq!(player.team, Team::Red);
        assert_eq!(player.ip, "");
    }

    #[test]
    fn a_player_can_be_given_the_address_it_connected_from() {
        let player = PlayerInfo::new(ClientId::new(3), "^1bob", 1, Team::Red).with_ip("192.0.2.7");

        assert_eq!(player.ip, "192.0.2.7");
    }
}

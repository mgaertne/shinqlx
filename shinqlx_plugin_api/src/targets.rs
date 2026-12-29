//! Finding the player that a command names.
//!
//! [`resolve`] turns the text of a command into a [`Target`]: a client ID, a Steam ID or a part of
//! the name of a player on the server. [`NameSearches`] finds players who are not on the server by
//! the names the database knows them by. It reads a batch of players in each frame, so a large
//! database does not stall the server, and hands the result to a callback; a plugin that uses it
//! passes its [`frame`](crate::Plugin::frame) on to [`NameSearches::frame`].

use alloc::collections::VecDeque;
use alloc::sync::Arc;
use core::error::Error;
use core::fmt;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::command::{CommandContext, CommandOutcome};
use crate::host::{Host, HostError};
use crate::text::clean_text;
use crate::timers::Timers;
use crate::types::{ClientId, PlayerInfo};

const PLAYERS_PER_REQUEST: usize = 500;
const LISTED_CANDIDATES: usize = 10;
const REMEMBERED_DEPARTURES: usize = 20;
const PLAYERS_KEY: &str = "minqlx:players";

/// What a command says when a number is neither a client ID nor a Steam ID.
pub const INVALID_CLIENT_ID: &str = "Invalid client ID. Use either a client ID or a SteamID64.";

/// Who a command names.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Target {
    /// A player on the server.
    Connected(PlayerInfo),
    /// Somebody who is not on the server, given by the Steam ID.
    SteamId(u64),
    /// Somebody who is not on the server, found by name in the database.
    Known {
        /// The Steam ID of the player.
        steam_id: u64,
        /// The name that matched, and the name the player had last if that is another one.
        name: String,
    },
}

impl Target {
    /// The Steam ID of the target.
    #[must_use]
    pub fn steam_id(&self) -> u64 {
        match self {
            Target::Connected(player) => player.steam_id,
            Target::SteamId(steam_id) | Target::Known { steam_id, .. } => *steam_id,
        }
    }

    /// The player on the server, `None` for somebody who is not there.
    #[must_use]
    pub fn player(&self) -> Option<&PlayerInfo> {
        match self {
            Target::Connected(player) => Some(player),
            Target::SteamId(_) | Target::Known { .. } => None,
        }
    }

    /// How a message calls the target.
    #[must_use]
    pub fn display_name(&self) -> String {
        match self {
            Target::Connected(player) => without_color_reset(&player.name).to_owned(),
            Target::SteamId(steam_id) => steam_id.to_string(),
            Target::Known { steam_id, name } => format!("{name}^7 (^6{steam_id}^7)"),
        }
    }
}

/// What [`resolve`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Resolution {
    /// Exactly one target.
    Target(Target),
    /// The number is the slot of a client, but nobody is in that slot.
    UnknownClientId,
    /// The caller was told that the text matched nobody or too many; the command is done.
    Reported,
}

/// The players on the server that a text names.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Lookup {
    /// Exactly one player.
    Found(PlayerInfo),
    /// Nobody.
    NotFound,
    /// More than one player.
    Ambiguous(Vec<PlayerInfo>),
}

fn without_color_reset(name: &str) -> &str {
    name.strip_suffix("^7").unwrap_or(name)
}

fn tell(host: &dyn Host, client_id: ClientId, message: &str) {
    let _ = host.tell(client_id, message);
}

fn client_id_of(text: &str) -> Option<i32> {
    let digits = text
        .strip_prefix("id:")
        .or_else(|| text.strip_prefix("id="))
        .unwrap_or(text);
    if !(1..=2).contains(&digits.len()) || !digits.chars().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|id| (0..64).contains(id))
}

/// The players on the server that a text names: a client ID, also as `id:3` or `id=3`, or a part of
/// a name without the colors, ignoring the case. An empty text names everybody.
#[must_use]
pub fn find_connected(host: &dyn Host, text: &str) -> Lookup {
    let players = host.players();
    if let Some(found) = client_id_of(text).and_then(|id| {
        players
            .iter()
            .find(|player| player.client_id.get() == id)
            .cloned()
    }) {
        return Lookup::Found(found);
    }

    let wanted = clean_text(text).to_lowercase();
    let mut matches: Vec<PlayerInfo> = players
        .into_iter()
        .filter(|player| clean_text(&player.name).to_lowercase().contains(&wanted))
        .collect();
    match matches.len() {
        0 => Lookup::NotFound,
        1 => matches.pop().map_or(Lookup::NotFound, Lookup::Found),
        _ => Lookup::Ambiguous(matches),
    }
}

/// Whether the text is a name that no player on the server has, rather than a number.
#[must_use]
pub fn matches_no_connected_player(host: &dyn Host, text: &str) -> bool {
    text.trim().parse::<i64>().is_err()
        && matches!(find_connected(host, text.trim()), Lookup::NotFound)
}

fn by_number(host: &dyn Host, number: i64) -> Resolution {
    let players = host.players();
    let slot = i32::try_from(number).ok().filter(|id| (0..64).contains(id));
    let found = players.into_iter().find(|player| match slot {
        Some(id) => player.client_id.get() == id || i64::try_from(player.steam_id) == Ok(number),
        None => i64::try_from(player.steam_id) == Ok(number),
    });
    if let Some(player) = found {
        return Resolution::Target(Target::Connected(player));
    }
    if slot.is_some() {
        return Resolution::UnknownClientId;
    }
    u64::try_from(number).map_or(Resolution::UnknownClientId, |steam_id| {
        Resolution::Target(Target::SteamId(steam_id))
    })
}

/// Turns the text of a command into a target. A number is a client ID if it is below 64, otherwise
/// a Steam ID; anything else is a part of the name of a player on the server. When the text names
/// nobody or too many, the caller is told so and the answer is [`Resolution::Reported`].
///
/// ```
/// use shinqlx_plugin_api::testing::MemoryHost;
/// use shinqlx_plugin_api::{ClientId, PlayerInfo, Resolution, Target, Team, resolve};
///
/// let ada = PlayerInfo::new(ClientId::new(2), "Ada", 76_561_198_000_000_001, Team::Red);
/// let bob = PlayerInfo::new(ClientId::new(5), "Bob", 76_561_198_000_000_002, Team::Blue);
/// let caller = bob.client_id;
/// let host = MemoryHost::default().with_player(ada.clone()).with_player(bob);
///
/// assert_eq!(resolve(&host, caller, "2"), Resolution::Target(Target::Connected(ada.clone())));
/// assert_eq!(resolve(&host, caller, "ad"), Resolution::Target(Target::Connected(ada)));
/// assert_eq!(
///     resolve(&host, caller, "76561198000000077"),
///     Resolution::Target(Target::SteamId(76_561_198_000_000_077))
/// );
/// assert_eq!(resolve(&host, caller, "nobody"), Resolution::Reported);
/// assert_eq!(host.tells_to(caller).len(), 1);
/// ```
pub fn resolve(host: &dyn Host, caller: ClientId, text: &str) -> Resolution {
    resolve_reporting(host, text, &|message| tell(host, caller, message))
}

/// [`resolve`] with the report to the caller in the hands of `report`, so that a command can send it
/// where the caller listens, for example to the console of the server.
pub fn resolve_reporting(host: &dyn Host, text: &str, report: &dyn Fn(&str)) -> Resolution {
    let text = text.trim();
    if let Ok(number) = text.parse::<i64>() {
        return by_number(host, number);
    }

    match find_connected(host, text) {
        Lookup::Found(player) => Resolution::Target(Target::Connected(player)),
        Lookup::NotFound => {
            report(&format!(
                "Sorry, but no players matched your tokens: {text}."
            ));
            Resolution::Reported
        }
        Lookup::Ambiguous(players) => {
            report(&format!(
                "A total of ^6{}^7 players matched for {text}:",
                players.len()
            ));
            let listing = players
                .iter()
                .map(|player| format!("  {}^6:^7 {}", player.client_id, player.name))
                .collect::<Vec<_>>()
                .join("\n");
            report(&listing);
            Resolution::Reported
        }
    }
}

/// Someone found by name in the database who may not be on the server.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Candidate {
    /// The Steam ID of the player.
    pub steam_id: u64,
    /// The name that matched, and the name the player had last if that is another one.
    pub name: String,
}

impl Candidate {
    /// The target for the candidate, who may be back on the server by now.
    #[must_use]
    pub fn into_target(self, host: &dyn Host) -> Target {
        host.players()
            .into_iter()
            .find(|player| player.steam_id == self.steam_id)
            .map_or(
                Target::Known {
                    steam_id: self.steam_id,
                    name: self.name,
                },
                Target::Connected,
            )
    }
}

/// Tells the caller who matched a name, at most ten of them.
pub fn tell_candidates(host: &dyn Host, caller: ClientId, text: &str, candidates: &[Candidate]) {
    report_candidates(text, candidates, &|message| tell(host, caller, message));
}

fn report_candidates(text: &str, candidates: &[Candidate], report: &dyn Fn(&str)) {
    report(&format!(
        "A total of ^6{}^7 players matched for {text}:",
        candidates.len()
    ));
    let mut lines = candidates
        .iter()
        .take(LISTED_CANDIDATES)
        .map(|found| format!("  {}^6:^7 {}", found.steam_id, found.name))
        .collect::<Vec<_>>();
    if let Some(more @ 1..) = candidates.len().checked_sub(LISTED_CANDIDATES) {
        lines.push(format!("  and ^6{more}^7 more, please be more precise."));
    }
    report(&lines.join("\n"));
}

/// The players who left lately, so that a command still finds them by name.
#[derive(Debug, Default)]
pub struct RecentDepartures(Mutex<VecDeque<(u64, String)>>);

impl RecentDepartures {
    fn departed(&self) -> MutexGuard<'_, VecDeque<(u64, String)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Remembers a player who left, the twenty latest ones at most.
    pub fn remember(&self, steam_id: u64, name: &str) {
        let mut departed = self.departed();
        departed.retain(|(known, _)| *known != steam_id);
        departed.push_front((steam_id, without_color_reset(name).to_owned()));
        departed.truncate(REMEMBERED_DEPARTURES);
    }

    /// Those whose name contains the text, ignoring case and colors, the latest first.
    #[must_use]
    pub fn matching(&self, text: &str) -> Vec<Candidate> {
        let wanted = clean_text(text).to_lowercase();
        if wanted.is_empty() {
            return Vec::new();
        }
        self.departed()
            .iter()
            .filter(|(_, name)| clean_text(name).to_lowercase().contains(&wanted))
            .map(|(steam_id, name)| Candidate {
                steam_id: *steam_id,
                name: name.clone(),
            })
            .collect()
    }
}

/// Like [`resolve`], but a name that no player on the server has also stands for someone who left
/// lately.
pub fn resolve_with_departures(
    host: &dyn Host,
    caller: ClientId,
    text: &str,
    departures: &RecentDepartures,
) -> Resolution {
    resolve_with_departures_reporting(host, text, departures, &|message| {
        tell(host, caller, message);
    })
}

/// [`resolve_with_departures`] with the report to the caller in the hands of `report`.
pub(crate) fn resolve_with_departures_reporting(
    host: &dyn Host,
    text: &str,
    departures: &RecentDepartures,
    report: &dyn Fn(&str),
) -> Resolution {
    let text = text.trim();
    if !matches_no_connected_player(host, text) {
        return resolve_reporting(host, text, report);
    }

    let mut departed = departures.matching(text);
    if departed.len() > 1 {
        report_candidates(text, &departed, report);
        return Resolution::Reported;
    }
    match departed.pop() {
        Some(found) => Resolution::Target(found.into_target(host)),
        None => resolve_reporting(host, text, report),
    }
}

/// A search for a name is still running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchRunning;

impl fmt::Display for SearchRunning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("another search for a name is still running")
    }
}

impl Error for SearchRunning {}

type Done = Box<dyn FnOnce(&dyn Host, Result<Vec<Candidate>, HostError>) + Send>;

struct Search {
    timers: Arc<Timers>,
    running: Arc<AtomicBool>,
    wanted: String,
    steam_ids: Option<Vec<u64>>,
    next: usize,
    found: Vec<(bool, Candidate)>,
    done: Done,
}

impl Search {
    fn schedule(self) {
        let timers = Arc::clone(&self.timers);
        timers.after(Duration::ZERO, move |host| self.advance(host));
    }

    fn finish(mut self, host: &dyn Host, result: Result<Vec<Candidate>, HostError>) {
        self.running.store(false, Ordering::Release);
        self.found.clear();
        (self.done)(host, result);
    }

    fn advance(mut self, host: &dyn Host) {
        if self.wanted.is_empty() {
            return self.finish(host, Ok(Vec::new()));
        }
        let Some(steam_ids) = self.steam_ids.take() else {
            return match load_players(host) {
                Ok(steam_ids) => {
                    self.steam_ids = Some(steam_ids);
                    self.schedule();
                }
                Err(error) => self.finish(host, Err(error)),
            };
        };

        let end = steam_ids.len().min(self.next + PLAYERS_PER_REQUEST);
        let batch = &steam_ids[self.next..end];
        if let Err(error) = self.read(host, batch) {
            return self.finish(host, Err(error));
        }
        self.next = end;
        if end < steam_ids.len() {
            self.steam_ids = Some(steam_ids);
            return self.schedule();
        }
        self.found
            .sort_by_key(|(exact, candidate)| (!*exact, candidate.steam_id));
        let found = core::mem::take(&mut self.found)
            .into_iter()
            .map(|(_, candidate)| candidate)
            .collect();
        self.finish(host, Ok(found));
    }

    fn read(&mut self, host: &dyn Host, batch: &[u64]) -> Result<(), HostError> {
        let keys: Vec<String> = batch.iter().map(|id| player_key(*id)).collect();
        let key_refs: Vec<&str> = keys.iter().map(String::as_str).collect();
        let names = host.lrange_many(&key_refs, 0, -1)?;
        self.found
            .extend(batch.iter().zip(&names).filter_map(|(&steam_id, names)| {
                best_match(names, &self.wanted)
                    .map(|(exact, matched)| (exact, candidate(steam_id, names, matched)))
            }));
        Ok(())
    }
}

fn player_key(steam_id: u64) -> String {
    format!("{PLAYERS_KEY}:{steam_id}")
}

fn load_players(host: &dyn Host) -> Result<Vec<u64>, HostError> {
    let mut steam_ids: Vec<u64> = host
        .smembers(PLAYERS_KEY)?
        .iter()
        .filter_map(|member| member.parse().ok())
        .collect();
    steam_ids.sort_unstable();
    Ok(steam_ids)
}

fn best_match<'a>(names: &'a [String], wanted: &str) -> Option<(bool, &'a str)> {
    let cleaned = |name: &String| clean_text(name).to_lowercase();
    names
        .iter()
        .find(|name| cleaned(name) == wanted)
        .map(|name| (true, name.as_str()))
        .or_else(|| {
            names
                .iter()
                .find(|name| cleaned(name).contains(wanted))
                .map(|name| (false, name.as_str()))
        })
}

fn candidate(steam_id: u64, names: &[String], matched: &str) -> Candidate {
    let matched = without_color_reset(matched);
    let latest = names
        .first()
        .map(|latest| without_color_reset(latest))
        .filter(|&latest| latest != matched);
    let name = latest.map_or_else(
        || matched.to_owned(),
        |latest| format!("{matched}^7, last known as {latest}"),
    );
    Candidate { steam_id, name }
}

/// Finds players by the names the database knows them by, a batch of players in each frame.
#[derive(Debug, Default)]
pub struct NameSearches {
    timers: Arc<Timers>,
    running: Arc<AtomicBool>,
}

impl NameSearches {
    /// Runs the work of the searches that is due; call it from the frame of the plugin.
    pub fn frame(&self, host: &dyn Host) {
        self.timers.run(host);
    }

    /// Looks for everybody who has had a name that contains the text, ignoring the case and the
    /// colors, and hands the ones with exactly that name first to `done` in a later frame.
    ///
    /// # Errors
    ///
    /// [`SearchRunning`] if another search has not finished yet.
    pub fn find(
        &self,
        text: &str,
        done: impl FnOnce(&dyn Host, Result<Vec<Candidate>, HostError>) + Send + 'static,
    ) -> Result<(), SearchRunning> {
        if self.running.swap(true, Ordering::AcqRel) {
            return Err(SearchRunning);
        }
        Search {
            timers: Arc::clone(&self.timers),
            running: Arc::clone(&self.running),
            wanted: clean_text(text).to_lowercase(),
            steam_ids: None,
            next: 0,
            found: Vec::new(),
            done: Box::new(done),
        }
        .schedule();
        Ok(())
    }
}

const DATABASE_DID_NOT_ANSWER: &str = "The database did not answer.";
const SEARCH_RUNNING: &str = "Another search for a name is still running, please try again.";
const SEARCH_FAILED: &str = "The search for the name failed, see the log of the server.";

fn answer_found<F>(
    host: &dyn Host,
    caller: ClientId,
    plugin: &str,
    text: &str,
    result: Result<Vec<Candidate>, HostError>,
    action: F,
) -> Result<(), HostError>
where
    F: FnOnce(&dyn Host, &Target) -> Result<String, HostError>,
{
    let mut candidates = match result {
        Ok(candidates) => candidates,
        Err(error) => {
            tell(host, caller, SEARCH_FAILED);
            host.print(&format!("{plugin}: {error}\n"))?;
            return Ok(());
        }
    };
    if candidates.len() > 1 {
        tell_candidates(host, caller, text, &candidates);
        return Ok(());
    }
    let Some(candidate) = candidates.pop() else {
        tell(
            host,
            caller,
            &format!("Sorry, but no players matched your tokens: {text}."),
        );
        return Ok(());
    };
    tell(host, caller, &action(host, &candidate.into_target(host))?);
    Ok(())
}

/// Runs `action` on the player that the first word after the command names, and answers with the
/// text that it returns.
///
/// A client ID, a Steam ID or a part of the name of a player on the server is answered at once, to
/// the channel the command came from. A name that no player on the server has is looked up in the
/// database with `searches`, so the answer comes in a later frame as a private message to the
/// caller, and a name that several players had is listed instead. `plugin` names the plugin in the
/// log of the server. Without that word, the command is a [`CommandOutcome::Usage`].
///
/// # Errors
///
/// What `action` returns when the answer comes at once. When it comes later, the caller is told
/// that the database did not answer instead.
pub fn with_known_player<F>(
    plugin: &str,
    searches: &NameSearches,
    context: &CommandContext<'_>,
    action: F,
) -> Result<CommandOutcome, HostError>
where
    F: FnOnce(&dyn Host, &Target) -> Result<String, HostError> + Send + 'static,
{
    let (host, caller) = (context.host(), context.caller());
    let Some(text) = context.words().get(1).map(|text| text.trim().to_owned()) else {
        return Ok(CommandOutcome::Usage);
    };

    if !matches_no_connected_player(host, &text) {
        match resolve(host, caller, &text) {
            Resolution::Target(target) => context.reply(&action(host, &target)?),
            Resolution::UnknownClientId => context.reply(INVALID_CLIENT_ID),
            _ => return Ok(CommandOutcome::StopAll),
        }
        return Ok(CommandOutcome::Done);
    }

    let (asked, plugin) = (text.clone(), plugin.to_owned());
    let started = searches.find(&text, move |host, result| {
        if answer_found(host, caller, &plugin, &asked, result, action).is_err() {
            tell(host, caller, DATABASE_DID_NOT_ANSWER);
        }
    });
    if started == Err(SearchRunning) {
        tell(host, caller, SEARCH_RUNNING);
        return Ok(CommandOutcome::StopAll);
    }
    Ok(CommandOutcome::Done)
}

#[cfg(test)]
mod targets_tests {
    use alloc::sync::Arc;
    use std::sync::Mutex;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{
        Candidate, Lookup, NameSearches, RecentDepartures, Resolution, SearchRunning, Target,
        find_connected, matches_no_connected_player, resolve, resolve_with_departures,
        tell_candidates,
    };
    use crate::host::HostError;
    use crate::testing::MemoryHost;
    use crate::types::{ClientId, PlayerInfo, Team};

    const ADA_ID: u64 = 76_561_198_000_000_001;
    const BOB_ID: u64 = 76_561_198_000_000_002;
    const CALLER: ClientId = ClientId::new(5);

    fn ada() -> PlayerInfo {
        PlayerInfo::new(ClientId::new(2), "^3Ada^7", ADA_ID, Team::Red)
    }

    fn adam() -> PlayerInfo {
        PlayerInfo::new(ClientId::new(7), "Adam", BOB_ID, Team::Blue)
    }

    fn server() -> MemoryHost {
        MemoryHost::default()
            .with_player(ada())
            .with_player(PlayerInfo::new(CALLER, "Caller", 1, Team::Free))
    }

    #[test]
    fn a_client_id_is_found_with_and_without_its_prefix() {
        for text in ["2", "id:2", "id=2"] {
            assert_eq!(
                find_connected(&server(), text),
                Lookup::Found(ada()),
                "{text}"
            );
        }
    }

    #[test]
    fn a_name_matches_without_colors_and_case() {
        assert_eq!(find_connected(&server(), "aDa"), Lookup::Found(ada()));
        assert_eq!(find_connected(&server(), "nobody"), Lookup::NotFound);
    }

    #[test]
    fn a_name_that_two_players_have_is_ambiguous() {
        let host = server().with_player(adam());

        assert_eq!(
            find_connected(&host, "ada"),
            Lookup::Ambiguous(vec![ada(), adam()])
        );
    }

    #[test]
    fn a_name_is_told_apart_from_a_number() {
        assert!(matches_no_connected_player(&server(), "nobody"));
        assert!(!matches_no_connected_player(&server(), "ada"));
        assert!(!matches_no_connected_player(&server(), "99"));
    }

    #[rstest]
    #[case("2", Resolution::Target(Target::Connected(ada())))]
    #[case(" 2 ", Resolution::Target(Target::Connected(ada())))]
    #[case("76561198000000001", Resolution::Target(Target::Connected(ada())))]
    #[case("30", Resolution::UnknownClientId)]
    #[case(
        "76561198000000009",
        Resolution::Target(Target::SteamId(76_561_198_000_000_009))
    )]
    #[case("-3", Resolution::UnknownClientId)]
    #[case("ada", Resolution::Target(Target::Connected(ada())))]
    fn a_text_is_resolved_to_a_target(#[case] text: &str, #[case] expected: Resolution) {
        assert_eq!(resolve(&server(), CALLER, text), expected);
    }

    #[test]
    fn a_name_that_matches_nobody_is_reported_to_the_caller() {
        let host = server();

        assert_eq!(resolve(&host, CALLER, "nobody"), Resolution::Reported);
        assert_eq!(
            host.tells(),
            [(
                CALLER,
                "Sorry, but no players matched your tokens: nobody.".to_owned()
            )]
        );
    }

    #[test]
    fn a_name_that_matches_many_is_listed_for_the_caller() {
        let host = server().with_player(adam());

        assert_eq!(resolve(&host, CALLER, "ada"), Resolution::Reported);
        assert_eq!(
            host.tells(),
            [
                (
                    CALLER,
                    "A total of ^62^7 players matched for ada:".to_owned()
                ),
                (CALLER, "  2^6:^7 ^3Ada^7\n  7^6:^7 Adam".to_owned()),
            ]
        );
    }

    #[test]
    fn a_target_says_who_it_is() {
        let known = Target::Known {
            steam_id: BOB_ID,
            name: "Bob".to_owned(),
        };

        assert_eq!(Target::Connected(ada()).display_name(), "^3Ada");
        assert_eq!(Target::SteamId(7).display_name(), "7");
        assert_eq!(known.display_name(), format!("Bob^7 (^6{BOB_ID}^7)"));
        assert_eq!(known.steam_id(), BOB_ID);
        assert_eq!(known.player(), None);
        assert_eq!(Target::Connected(ada()).player(), Some(&ada()));
    }

    #[test]
    fn a_candidate_who_is_back_becomes_the_player() {
        let host = server();

        assert_eq!(
            Candidate {
                steam_id: ADA_ID,
                name: "Ada".to_owned()
            }
            .into_target(&host),
            Target::Connected(ada())
        );
        assert_eq!(
            Candidate {
                steam_id: BOB_ID,
                name: "Bob".to_owned()
            }
            .into_target(&host),
            Target::Known {
                steam_id: BOB_ID,
                name: "Bob".to_owned()
            }
        );
    }

    #[test]
    fn at_most_ten_candidates_are_listed() {
        let host = server();
        let candidates: Vec<Candidate> = (1..=12)
            .map(|steam_id| Candidate {
                steam_id,
                name: format!("name{steam_id}"),
            })
            .collect();

        tell_candidates(&host, CALLER, "name", &candidates);

        let told = host.tells();
        assert_eq!(told[0].1, "A total of ^612^7 players matched for name:");
        assert_eq!(told[1].1.lines().count(), 11);
        assert!(
            told[1]
                .1
                .ends_with("  and ^62^7 more, please be more precise.")
        );
    }

    fn names(departures: &RecentDepartures, text: &str) -> Vec<(u64, String)> {
        departures
            .matching(text)
            .into_iter()
            .map(|candidate| (candidate.steam_id, candidate.name))
            .collect()
    }

    #[test]
    fn departures_are_matched_without_case_and_colors_and_the_latest_goes_first() {
        let departures = RecentDepartures::default();
        departures.remember(1, "^1Ma^2llory^7");
        departures.remember(2, "Mallet");

        assert_eq!(
            names(&departures, "^3MAL"),
            [(2, "Mallet".to_owned()), (1, "^1Ma^2llory".to_owned())]
        );
        assert_eq!(names(&departures, "llo"), [(1, "^1Ma^2llory".to_owned())]);
        assert_eq!(names(&departures, "nobody"), []);
        assert_eq!(names(&departures, "^1"), []);
    }

    #[test]
    fn a_player_who_left_again_is_remembered_once_under_the_latest_name() {
        let departures = RecentDepartures::default();
        departures.remember(1, "Old");
        departures.remember(2, "Other");
        departures.remember(1, "New");

        assert_eq!(
            names(&departures, "e"),
            [(1, "New".to_owned()), (2, "Other".to_owned())]
        );
        assert_eq!(names(&departures, "old"), []);
    }

    #[test]
    fn only_the_twenty_latest_departures_are_remembered() {
        let departures = RecentDepartures::default();
        (1..=25).for_each(|steam_id| departures.remember(steam_id, &format!("player{steam_id}")));

        assert_eq!(names(&departures, "player").len(), 20);
        assert_eq!(names(&departures, "player5"), []);
        assert_eq!(names(&departures, "player25").len(), 1);
    }

    #[test]
    fn someone_who_left_is_found_by_name_when_nobody_on_the_server_matches() {
        let host = server();
        let departures = RecentDepartures::default();
        departures.remember(BOB_ID, "Bob^7");

        assert_eq!(
            resolve_with_departures(&host, CALLER, "bob", &departures),
            Resolution::Target(Target::Known {
                steam_id: BOB_ID,
                name: "Bob".to_owned()
            })
        );
        assert_eq!(
            resolve_with_departures(&host, CALLER, "ada", &departures),
            Resolution::Target(Target::Connected(ada()))
        );
        assert_eq!(
            resolve_with_departures(&host, CALLER, "2", &departures),
            Resolution::Target(Target::Connected(ada()))
        );
        assert_eq!(host.tells(), []);
    }

    #[test]
    fn someone_who_left_and_is_back_is_the_player() {
        let host = server();
        let departures = RecentDepartures::default();
        departures.remember(ADA_ID, "Ada");

        assert_eq!(
            resolve_with_departures(&host, CALLER, "ada", &departures),
            Resolution::Target(Target::Connected(ada()))
        );
    }

    #[test]
    fn several_who_left_are_listed_and_none_is_chosen() {
        let host = server();
        let departures = RecentDepartures::default();
        departures.remember(10, "Zed");
        departures.remember(11, "Zeta");

        assert_eq!(
            resolve_with_departures(&host, CALLER, "ze", &departures),
            Resolution::Reported
        );
        assert_eq!(
            host.tells()[0].1,
            "A total of ^62^7 players matched for ze:"
        );
    }

    #[test]
    fn a_name_that_nobody_has_is_reported_even_with_departures() {
        let host = server();

        assert_eq!(
            resolve_with_departures(&host, CALLER, "nobody", &RecentDepartures::default()),
            Resolution::Reported
        );
        assert_eq!(
            host.tells()[0].1,
            "Sorry, but no players matched your tokens: nobody."
        );
    }

    type Outcome = Arc<Mutex<Option<Result<Vec<Candidate>, HostError>>>>;

    fn searching(searches: &NameSearches, text: &str) -> Outcome {
        let outcome: Outcome = Arc::default();
        let sink = Arc::clone(&outcome);
        searches
            .find(text, move |_, result| {
                *sink.lock().expect("lock") = Some(result);
            })
            .expect("the search should start");
        outcome
    }

    fn run_until_done(searches: &NameSearches, host: &MemoryHost, outcome: &Outcome) -> usize {
        let mut frames = 0;
        while outcome.lock().expect("lock").is_none() {
            searches.frame(host);
            frames += 1;
            assert!(frames < 50, "the search did not end");
        }
        frames
    }

    fn known_players() -> MemoryHost {
        MemoryHost::default()
            .with_member("minqlx:players", "30")
            .with_member("minqlx:players", "20")
            .with_member("minqlx:players", "10")
            .with_member("minqlx:players", "not-a-number")
            .with_item("minqlx:players:10", "Zed^7")
            .with_item("minqlx:players:10", "^2Old Adam")
            .with_item("minqlx:players:20", "ADA")
            .with_item("minqlx:players:30", "Bob")
    }

    #[test]
    fn the_search_finds_exact_names_first_and_says_what_the_player_is_called_now() {
        let host = known_players();
        let searches = NameSearches::default();

        let outcome = searching(&searches, "^3ada");
        run_until_done(&searches, &host, &outcome);

        assert_eq!(
            outcome.lock().expect("lock").take(),
            Some(Ok(vec![
                Candidate {
                    steam_id: 20,
                    name: "ADA".to_owned()
                },
                Candidate {
                    steam_id: 10,
                    name: "^2Old Adam^7, last known as Zed".to_owned()
                },
            ]))
        );
    }

    #[test]
    fn the_search_finds_nobody_for_a_name_that_nobody_had() {
        let host = known_players();
        let searches = NameSearches::default();

        let outcome = searching(&searches, "nobody");
        run_until_done(&searches, &host, &outcome);

        assert_eq!(outcome.lock().expect("lock").take(), Some(Ok(vec![])));
    }

    #[test]
    fn a_text_of_colors_only_finds_nobody() {
        let host = known_players();
        let searches = NameSearches::default();

        let outcome = searching(&searches, "^1");
        run_until_done(&searches, &host, &outcome);

        assert_eq!(outcome.lock().expect("lock").take(), Some(Ok(vec![])));
    }

    #[test]
    fn a_large_database_is_read_in_batches_over_several_frames() {
        let host = (1..=1_200_u64).fold(MemoryHost::default(), |host, steam_id| {
            host.with_member("minqlx:players", &steam_id.to_string())
                .with_item(
                    &format!("minqlx:players:{steam_id}"),
                    &format!("player{steam_id}"),
                )
        });
        let searches = NameSearches::default();

        let outcome = searching(&searches, "player1199");
        let frames = run_until_done(&searches, &host, &outcome);

        assert_eq!(frames, 4);
        assert_eq!(
            outcome.lock().expect("lock").take(),
            Some(Ok(vec![Candidate {
                steam_id: 1_199,
                name: "player1199".to_owned()
            }]))
        );
    }

    #[test]
    fn only_one_search_runs_at_a_time() {
        let host = known_players();
        let searches = NameSearches::default();

        let outcome = searching(&searches, "ada");
        assert_eq!(searches.find("bob", |_, _| {}), Err(SearchRunning));
        run_until_done(&searches, &host, &outcome);

        assert_eq!(searches.find("bob", |_, _| {}), Ok(()));
    }

    #[test]
    fn a_database_that_does_not_answer_ends_the_search_with_the_error() {
        let host = known_players().with_database_down();
        let searches = NameSearches::default();

        let outcome = searching(&searches, "ada");
        run_until_done(&searches, &host, &outcome);

        assert_eq!(
            outcome.lock().expect("lock").take(),
            Some(Err(HostError::Database))
        );
        assert_eq!(searches.find("ada", |_, _| {}), Ok(()));
    }

    #[test]
    fn the_message_of_a_running_search_says_what_is_wrong() {
        assert_eq!(
            SearchRunning.to_string(),
            "another search for a name is still running"
        );
    }
}

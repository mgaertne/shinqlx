//! The votes of `essentials`: vetting a called vote, passing it after a delay, `!yes` and `!no`,
//! and the map pool.

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicI64, Ordering};
use core::time::Duration;
use std::path::Path;
use std::sync::OnceLock;

use shinqlx_plugin_api::{
    ClientId, CommandContext, CommandOutcome, CommandSpec, Host, Team, Timers, Verdict,
    VoteCalledEvent,
};

use super::actions::Command;
use super::tell;
use crate::native_plugins::cvars;

const VOTE_RESOLUTION_DELAY: f64 = 29.0;
const NO_POOL: &str = "No map pool is being enforced. You are free to vote any map.";

pub(super) type Mappool = BTreeMap<String, Vec<String>>;

pub(super) fn parse_mappool(contents: &str) -> Mappool {
    let mut mappool = Mappool::new();
    for line in contents.lines() {
        let line = line.trim_start();
        if line.starts_with('#') {
            continue;
        }
        let Some((map, factory)) = line.split_once('|') else {
            continue;
        };
        mappool
            .entry(map.trim().to_lowercase())
            .or_default()
            .push(factory.trim().to_owned());
    }
    mappool
}

fn load_mappool(host: &dyn Host) -> Option<Mappool> {
    let cvar = |name: &str| host.cvar(name).ok().flatten();
    let file = cvar("sv_mappoolfile")?;
    ["fs_homepath", "fs_basepath"]
        .into_iter()
        .filter_map(cvar)
        .map(|base| Path::new(&base).join("baseq3").join(&file))
        .find(|path| path.is_file())
        .and_then(|path| match std::fs::read_to_string(&path) {
            Ok(contents) => Some(parse_mappool(&contents)),
            Err(error) => {
                let _ = host.print(&format!(
                    "essentials: could not read the map pool {path:?}: {error}\n"
                ));
                None
            }
        })
}

fn listing(mappool: &Mappool, indent: usize) -> String {
    mappool
        .iter()
        .map(|(map, factories)| {
            format!(
                "{}{map:25} Factories: {}",
                " ".repeat(indent),
                factories.join(", ")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn prefix(host: &dyn Host) -> String {
    host.cvar("qlx_commandPrefix")
        .ok()
        .flatten()
        .unwrap_or_default()
}

fn refused(host: &dyn Host, caller: ClientId, message: &str) -> Verdict {
    tell(
        host,
        caller,
        &format!(
            "{message} Use {}mappool to see available options.",
            prefix(host)
        ),
    );
    Verdict::Block
}

/// The state of the votes that the plugin judges and passes.
#[derive(Debug, Default)]
pub(super) struct Votes {
    count: AtomicI64,
    last: AtomicI64,
    mappool: OnceLock<Mappool>,
    timers: Timers,
}

impl Votes {
    pub(super) fn init(&self, host: &dyn Host) {
        cvars::create(host, "qlx_votepass", "1");
        cvars::create(host, "qlx_votepassThreshold", "0.33");
        cvars::create(host, "qlx_teamsizeMinimum", "1");
        cvars::create(host, "qlx_teamsizeMaximum", "8");
        cvars::create(host, "qlx_enforceMappool", "0");
        if let Some(mappool) = load_mappool(host) {
            let _ = self.mappool.set(mappool);
        }
    }

    pub(super) fn run_timers(&self, host: &dyn Host) {
        self.timers.run(host);
    }

    fn enforced_mappool(&self, host: &dyn Host) -> Option<&Mappool> {
        self.mappool
            .get()
            .filter(|_| cvars::number(host, "qlx_enforceMappool", 0_i64) != 0)
    }

    pub(super) fn vote_called(
        self: &Arc<Self>,
        host: &dyn Host,
        event: &VoteCalledEvent<'_>,
    ) -> Verdict {
        let vote = event.vote.to_lowercase();
        if vote == "teamsize"
            && let Ok(size) = event.args.trim().parse::<i64>()
        {
            let verdict = self.check_teamsize(host, event.caller, size);
            if verdict == Verdict::Block {
                return verdict;
            }
        } else if vote == "map"
            && let Some(mappool) = self.enforced_mappool(host)
            && check_map(host, event, mappool) == Verdict::Block
        {
            return Verdict::Block;
        }

        self.pass_later(host);
        Verdict::Allow
    }

    fn check_teamsize(&self, host: &dyn Host, caller: ClientId, size: i64) -> Verdict {
        let (minimum, maximum) = (
            cvars::number(host, "qlx_teamsizeMinimum", 1_i64),
            cvars::number(host, "qlx_teamsizeMaximum", 8_i64),
        );
        if size > maximum {
            tell(
                host,
                caller,
                "The team size is larger than what the server allows.",
            );
            Verdict::Block
        } else if size < minimum {
            tell(
                host,
                caller,
                "The team size is smaller than what the server allows.",
            );
            Verdict::Block
        } else {
            Verdict::Allow
        }
    }

    fn pass_later(self: &Arc<Self>, host: &dyn Host) {
        if cvars::number(host, "qlx_votepass", 1_i64) == 0 {
            return;
        }
        let vote_id = self.count.fetch_add(1, Ordering::SeqCst);
        self.last.store(vote_id, Ordering::SeqCst);
        let threshold = cvars::number(host, "qlx_votepassThreshold", 0.33_f64).clamp(0.0, 1.0);
        let votes = Arc::clone(self);
        self.timers.after(
            Duration::from_secs_f64(VOTE_RESOLUTION_DELAY),
            move |host| votes.force(host, threshold, vote_id),
        );
    }

    /// Passes the vote if it is still the one that was called, leads, and enough players of the
    /// teams took part.
    fn force(&self, host: &dyn Host, require: f64, vote_id: i64) {
        if self.last.load(Ordering::SeqCst) != vote_id {
            return;
        }
        let Some(count) = host.vote() else {
            return;
        };
        if count.yes <= count.no {
            return;
        }
        if require != 0.0 {
            let players = host
                .players()
                .iter()
                .filter(|player| matches!(player.team, Team::Red | Team::Blue | Team::Free))
                .count();
            let voted = f64::from(count.yes) + f64::from(count.no);
            if players == 0 || voted / (players as f64) < require {
                return;
            }
        }
        let _ = host.force_vote(true);
    }
}

fn check_map(host: &dyn Host, event: &VoteCalledEvent<'_>, mappool: &Mappool) -> Verdict {
    let mut words = event.args.split_whitespace();
    let Some(map) = words.next() else {
        tell(host, event.caller, "Available maps and factories:");
        tell(host, event.caller, &listing(mappool, 2));
        return Verdict::Block;
    };
    let Some(factories) = mappool.get(&map.to_lowercase()) else {
        return refused(host, event.caller, "This map is not allowed.");
    };
    let factory = words
        .next()
        .map(str::to_owned)
        .or_else(|| host.game().map(|game| game.factory));
    if factory.is_some_and(|factory| !factory.is_empty() && !factories.contains(&factory)) {
        return refused(
            host,
            event.caller,
            "This factory is not allowed on that map.",
        );
    }
    Verdict::Allow
}

fn decide(context: &CommandContext<'_>, pass: bool) -> CommandOutcome {
    match context.host().force_vote(pass) {
        Ok(true) => {}
        Ok(false) => context.reply("There is no active vote!"),
        Err(error) => context.reply(&format!("^1{error}")),
    }
    CommandOutcome::Done
}

fn list_mappool(votes: &Votes, context: &CommandContext<'_>) -> CommandOutcome {
    let host = context.host();
    let message = votes
        .enforced_mappool(host)
        .map_or_else(|| NO_POOL.to_owned(), |mappool| listing(mappool, 0));
    tell(host, context.caller(), &message);
    CommandOutcome::StopAll
}

/// The commands of the votes: `!yes`, `!no` and the map pool.
pub(super) fn commands(votes: &Arc<Votes>) -> Vec<Command> {
    let votes = Arc::clone(votes);
    vec![
        (
            CommandSpec::new(["yes"]).with_permission(2),
            Arc::new(|context: &CommandContext<'_>| decide(context, true)),
        ),
        (
            CommandSpec::new(["no"]).with_permission(2),
            Arc::new(|context: &CommandContext<'_>| decide(context, false)),
        ),
        (
            CommandSpec::new(["mappool", "maps", "maplist"]).with_client_cmd_permission(0),
            Arc::new(move |context: &CommandContext<'_>| list_mappool(&votes, context)),
        ),
    ]
}

#[cfg(test)]
mod votes_tests {
    use alloc::sync::Arc;

    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{
        Channel, ClientId, CommandOutcome, GameInfo, Host, PlayerInfo, Team, Verdict,
        VoteCalledEvent,
    };

    use super::{Mappool, NO_POOL, Votes, commands, listing, parse_mappool};

    const CALLER: ClientId = ClientId::new(1);

    fn server() -> MemoryHost {
        MemoryHost::default()
            .with_cvar("qlx_commandPrefix", "!")
            .with_player(PlayerInfo::new(
                CALLER,
                "Admin",
                76_561_198_000_000_001,
                Team::Red,
            ))
            .with_text("minqlx:players:76561198000000001:permission", "5")
    }

    fn pool() -> Mappool {
        parse_mappool("# the pool\ncampgrounds|ca\ncampgrounds|ffa\nWarehouse|ctf\nnonsense\n")
    }

    fn votes_with_pool(host: &MemoryHost) -> Arc<Votes> {
        let votes = Arc::new(Votes::default());
        votes.init(host);
        votes
            .mappool
            .set(pool())
            .expect("the pool should be set once");
        votes
    }

    fn called(votes: &Arc<Votes>, host: &MemoryHost, vote: &str, args: &str) -> Verdict {
        votes.vote_called(host, &VoteCalledEvent::new(CALLER, vote, args))
    }

    fn told(host: &MemoryHost) -> Vec<String> {
        host.tells().into_iter().map(|(_, text)| text).collect()
    }

    #[test]
    fn the_pool_has_the_maps_with_their_factories_and_ignores_comments_and_lines_without_a_bar() {
        assert_eq!(
            pool().into_iter().collect::<Vec<_>>(),
            vec![
                (
                    "campgrounds".to_owned(),
                    vec!["ca".to_owned(), "ffa".to_owned()]
                ),
                ("warehouse".to_owned(), vec!["ctf".to_owned()]),
            ]
        );
    }

    fn pool_file(dir: &tempfile::TempDir, name: &str, contents: impl AsRef<[u8]>) {
        std::fs::create_dir_all(dir.path().join("baseq3")).expect("could not create baseq3");
        std::fs::write(dir.path().join("baseq3").join(name), contents)
            .expect("could not write the map pool");
    }

    fn path_of(dir: &tempfile::TempDir) -> String {
        dir.path().to_string_lossy().into_owned()
    }

    fn loaded(host: &MemoryHost) -> Option<Mappool> {
        let votes = Votes::default();
        votes.init(host);
        votes.mappool.into_inner()
    }

    #[test]
    #[cfg_attr(miri, ignore = "reads files")]
    fn the_pool_is_loaded_from_the_homepath() {
        let home = tempfile::tempdir().expect("could not create the temp dir");
        pool_file(&home, "mappool.txt", "campgrounds|ca\ncampgrounds|ffa\n");
        let host = server()
            .with_cvar("sv_mappoolfile", "mappool.txt")
            .with_cvar("fs_homepath", &path_of(&home))
            .with_cvar("fs_basepath", "/nonexistent-shinqlx-test-basepath");

        let mappool = loaded(&host).expect("no map pool loaded");

        assert_eq!(mappool["campgrounds"], ["ca", "ffa"]);
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore = "reads files")]
    fn the_pool_is_found_in_the_basepath_when_the_homepath_has_none(#[case] with_homepath: bool) {
        let base = tempfile::tempdir().expect("could not create the temp dir");
        pool_file(&base, "pool.txt", "overkill|ca\n");
        let empty_home = tempfile::tempdir().expect("could not create the temp dir");
        let mut host = server()
            .with_cvar("sv_mappoolfile", "pool.txt")
            .with_cvar("fs_basepath", &path_of(&base));
        if with_homepath {
            host = host.with_cvar("fs_homepath", &path_of(&empty_home));
        }

        let mappool = loaded(&host).expect("no map pool loaded");

        assert_eq!(mappool["overkill"], ["ca"]);
    }

    #[test]
    fn without_a_file_name_or_a_search_path_there_is_no_pool() {
        assert_eq!(loaded(&server()), None);
        assert_eq!(
            loaded(&server().with_cvar("sv_mappoolfile", "pool.txt")),
            None
        );
    }

    #[test]
    #[cfg_attr(miri, ignore = "reads files")]
    fn a_missing_file_gives_no_pool() {
        let base = tempfile::tempdir().expect("could not create the temp dir");
        let host = server()
            .with_cvar("sv_mappoolfile", "missing.txt")
            .with_cvar("fs_basepath", &path_of(&base));

        assert_eq!(loaded(&host), None);
    }

    #[test]
    #[cfg_attr(miri, ignore = "reads files")]
    fn an_unreadable_file_gives_no_pool_and_is_reported() {
        let home = tempfile::tempdir().expect("could not create the temp dir");
        pool_file(&home, "broken.txt", [0xff, 0xfe, 0xfd]);
        let host = server()
            .with_cvar("sv_mappoolfile", "broken.txt")
            .with_cvar("fs_homepath", &path_of(&home));

        assert_eq!(loaded(&host), None);
        assert!(host.printed()[0].starts_with("essentials: could not read the map pool"));
    }

    #[test]
    fn the_listing_pads_the_maps_and_indents_every_line() {
        assert_eq!(
            listing(&pool(), 2),
            "  campgrounds               Factories: ca, ffa\n  warehouse                 Factories: ctf"
        );
    }

    #[test]
    fn init_creates_the_cvars_with_the_defaults_of_the_python_plugin() {
        let host = server();

        Votes::default().init(&host);

        for (name, value) in [
            ("qlx_votepass", "1"),
            ("qlx_votepassThreshold", "0.33"),
            ("qlx_teamsizeMinimum", "1"),
            ("qlx_teamsizeMaximum", "8"),
            ("qlx_enforceMappool", "0"),
        ] {
            assert_eq!(host.cvar(name), Ok(Some(value.to_owned())));
        }
    }

    #[rstest]
    #[case("9", "The team size is larger than what the server allows.")]
    #[case("0", "The team size is smaller than what the server allows.")]
    fn a_teamsize_vote_outside_of_the_limits_is_blocked(#[case] size: &str, #[case] message: &str) {
        let host = server();
        let votes = votes_with_pool(&host);

        assert_eq!(called(&votes, &host, "teamsize", size), Verdict::Block);
        assert_eq!(told(&host), vec![message.to_owned()]);
        assert_eq!(votes.timers.len(), 0);
    }

    #[rstest]
    #[case("teamsize", "4")]
    #[case("TeamSize", " 8 ")]
    #[case("teamsize", "x")]
    #[case("kick", "bob")]
    #[case("map", "anything goes")]
    fn other_votes_are_passed_on_and_get_a_timer(#[case] vote: &str, #[case] args: &str) {
        let host = server();
        let votes = votes_with_pool(&host);

        assert_eq!(called(&votes, &host, vote, args), Verdict::Allow);
        assert_eq!(told(&host), Vec::<String>::new());
        assert_eq!(votes.timers.len(), 1);
    }

    #[test]
    fn without_votepass_no_timer_waits() {
        let host = server().with_cvar("qlx_votepass", "0");
        let votes = votes_with_pool(&host);

        assert_eq!(called(&votes, &host, "kick", "bob"), Verdict::Allow);
        assert_eq!(votes.timers.len(), 0);
    }

    #[rstest]
    #[case("", "Available maps and factories:")]
    #[case(
        "nowhere",
        "This map is not allowed. Use !mappool to see available options."
    )]
    #[case(
        "campgrounds ctf",
        "This factory is not allowed on that map. Use !mappool to see available options."
    )]
    #[case(
        "WAREHOUSE ca",
        "This factory is not allowed on that map. Use !mappool to see available options."
    )]
    fn a_map_outside_of_the_enforced_pool_is_blocked(#[case] args: &str, #[case] message: &str) {
        let host = server().with_cvar("qlx_enforceMappool", "1");
        let votes = votes_with_pool(&host);

        assert_eq!(called(&votes, &host, "map", args), Verdict::Block);
        assert_eq!(told(&host)[0], message);
    }

    #[rstest]
    #[case("campgrounds")]
    #[case("CampGrounds ffa")]
    #[case("warehouse ctf")]
    fn a_map_of_the_pool_is_passed_on(#[case] args: &str) {
        let host = server().with_cvar("qlx_enforceMappool", "1");
        let votes = votes_with_pool(&host);

        assert_eq!(called(&votes, &host, "map", args), Verdict::Allow);
    }

    #[test]
    fn the_factory_of_the_running_game_counts_when_the_vote_names_none() {
        let host = server()
            .with_cvar("qlx_enforceMappool", "1")
            .with_game(GameInfo::new("campgrounds", "ctf"));
        let votes = votes_with_pool(&host);

        assert_eq!(called(&votes, &host, "map", "campgrounds"), Verdict::Block);
        assert_eq!(
            told(&host),
            vec![
                "This factory is not allowed on that map. Use !mappool to see available options."
                    .to_owned()
            ]
        );
    }

    #[test]
    fn a_pool_that_is_not_enforced_does_not_judge_maps() {
        let host = server();
        let votes = votes_with_pool(&host);

        assert_eq!(called(&votes, &host, "map", "nowhere"), Verdict::Allow);
    }

    fn voted(yes: i32, no: i32) -> MemoryHost {
        server()
            .with_player(PlayerInfo::new(ClientId::new(2), "Ada", 2, Team::Blue))
            .with_player(PlayerInfo::new(ClientId::new(3), "Bob", 3, Team::Free))
            .with_player(PlayerInfo::new(ClientId::new(4), "Eve", 4, Team::Spectator))
            .with_vote(yes, no)
    }

    #[rstest]
    #[case(3, 0, 0.33, true)]
    #[case(1, 0, 0.33, true)]
    #[case(1, 0, 0.5, false)]
    #[case(2, 0, 0.5, true)]
    #[case(1, 1, 0.0, false)]
    #[case(0, 1, 0.0, false)]
    #[case(1, 0, 0.0, true)]
    fn a_leading_vote_passes_when_enough_players_of_the_teams_took_part(
        #[case] yes: i32,
        #[case] no: i32,
        #[case] require: f64,
        #[case] forced: bool,
    ) {
        let host = voted(yes, no);
        let votes = Votes::default();

        votes.force(&host, require, 0);

        assert_eq!(
            host.forced_votes(),
            if forced { vec![true] } else { vec![] }
        );
    }

    #[test]
    fn an_outdated_vote_is_not_passed() {
        let host = voted(3, 0);
        let votes = Votes::default();
        votes.last.store(5, core::sync::atomic::Ordering::SeqCst);

        votes.force(&host, 0.0, 4);

        assert_eq!(host.forced_votes(), Vec::<bool>::new());
    }

    #[test]
    fn nobody_in_the_teams_means_no_passed_vote() {
        let host = MemoryHost::default()
            .with_player(PlayerInfo::new(CALLER, "Eve", 4, Team::Spectator))
            .with_vote(3, 0);

        Votes::default().force(&host, 0.33, 0);

        assert_eq!(host.forced_votes(), Vec::<bool>::new());
    }

    #[test]
    fn without_a_vote_nothing_is_passed() {
        let host = server();

        Votes::default().force(&host, 0.0, 0);

        assert_eq!(host.forced_votes(), Vec::<bool>::new());
    }

    fn run(host: &MemoryHost, votes: &Arc<Votes>, message: &str) -> (CommandOutcome, Vec<String>) {
        if host.registered_commands().is_empty() {
            for (spec, handler) in commands(votes) {
                host.register_command(spec, handler)
                    .expect("the command should register");
            }
        }
        let run = host
            .run_command(CALLER, Channel::Chat, message)
            .expect("the command should run");
        (run.outcome, run.replies)
    }

    #[rstest]
    #[case("!yes", true)]
    #[case("!no", false)]
    fn yes_and_no_decide_the_vote(#[case] message: &str, #[case] pass: bool) {
        let host = server().with_vote(1, 0);
        let votes = Arc::new(Votes::default());

        let (outcome, replies) = run(&host, &votes, message);

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(replies, Vec::<String>::new());
        assert_eq!(host.forced_votes(), vec![pass]);
    }

    #[test]
    fn yes_without_a_vote_says_so() {
        let host = server();
        let votes = Arc::new(Votes::default());

        let (_, replies) = run(&host, &votes, "!yes");

        assert_eq!(replies, vec!["There is no active vote!".to_owned()]);
    }

    #[test]
    fn the_commands_of_the_votes_have_the_permissions_of_the_python_plugin() {
        let votes = Arc::new(Votes::default());

        let specs = commands(&votes)
            .into_iter()
            .map(|(spec, _)| (spec.names.join("|"), spec.permission, spec.client_cmd_perm))
            .collect::<Vec<_>>();

        assert_eq!(
            specs,
            vec![
                ("yes".to_owned(), 2, 5),
                ("no".to_owned(), 2, 5),
                ("mappool|maps|maplist".to_owned(), 0, 0),
            ]
        );
    }

    #[rstest]
    #[case(true, "campgrounds ")]
    #[case(false, NO_POOL)]
    fn mappool_tells_the_pool_only_when_it_is_enforced(
        #[case] enforced: bool,
        #[case] first: &str,
    ) {
        let host = server().with_cvar("qlx_enforceMappool", if enforced { "1" } else { "0" });
        let votes = votes_with_pool(&host);
        for (spec, handler) in commands(&votes) {
            host.register_command(spec, handler)
                .expect("the command should register");
        }

        let run = host
            .run_command(CALLER, Channel::ClientCommand, "!maplist")
            .expect("the client command should run");

        assert_eq!(run.outcome, CommandOutcome::StopAll);
        assert!(told(&host)[0].starts_with(first), "{:?}", told(&host));
    }
}

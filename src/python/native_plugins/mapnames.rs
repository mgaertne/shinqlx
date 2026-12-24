use alloc::collections::BTreeMap;
use alloc::sync::Arc;

use super::{register_hook, tell};
use crate::engine::types::{CS_ROTATIONMAPS, CS_VOTE_STRING};
use crate::maps::model::MapInfo;
use crate::maps::scan::Snapshot;
use crate::maps::{name, store};
use crate::python;
use crate::python::commands::CommandPriorities;
use crate::python::events_enum::EventName;
use crate::python::prelude::*;
use crate::python::{Player, Plugin, PythonReturnCodes};

const STOP_EVENT: i32 = PythonReturnCodes::RET_STOP_EVENT as i32;
const MIN_PARTIAL_LENGTH: usize = 3;
const MAX_LISTED_MATCHES: usize = 10;
const MAX_INFO_STRING_LENGTH: usize = 1023;

/// Lets players call map votes with the long name of a map and shows the long names in the votes.
#[pyclass(name = "mapnames", module = "shinqlx", extends = Plugin, frozen)]
pub(super) struct MapNames;

#[derive(Debug, PartialEq)]
enum Resolution<'a> {
    Unchanged,
    Found {
        map: &'a MapInfo,
        factory: Option<&'a str>,
    },
    Ambiguous(Vec<&'a MapInfo>),
}

fn normalized(text: &str) -> String {
    python::clean_text(&text)
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn long_names(map: &MapInfo) -> impl Iterator<Item = &str> {
    core::iter::once(map.longname.as_str()).chain(
        map.arenas
            .iter()
            .filter_map(|arena| arena.longname.as_deref()),
    )
}

fn without_quotes(word: &str) -> &str {
    word.trim_matches('"')
}

/// The words after `callvote map`, or `None` for every other client command.
fn map_vote_words(command: &str) -> Option<Vec<&str>> {
    let mut words = command
        .split_whitespace()
        .map(without_quotes)
        .filter(|word| !word.is_empty());
    let called = words.next()?;
    if !(called.eq_ignore_ascii_case("callvote") || called.eq_ignore_ascii_case("cv")) {
        return None;
    }
    words.next()?.eq_ignore_ascii_case("map").then_some(())?;
    Some(words.collect())
}

fn is_factory(snapshot: &Snapshot, id: &str) -> bool {
    snapshot
        .factories
        .iter()
        .any(|info| info.factory.id.eq_ignore_ascii_case(id))
}

/// The installed maps and those of workshop items that are not mounted, which another plugin may
/// mount when the vote is called.
fn votable_maps(snapshot: &Snapshot) -> impl Iterator<Item = &MapInfo> {
    let unmounted = snapshot
        .catalog
        .iter()
        .filter(|(key, _)| !snapshot.maps.contains_key(*key))
        .map(|(_, map)| map);
    snapshot.maps.values().chain(unmounted)
}

fn votable_map<'a>(snapshot: &'a Snapshot, short_name: &str) -> Option<&'a MapInfo> {
    let key = name::map_key(short_name);
    snapshot
        .maps
        .get(&key)
        .or_else(|| snapshot.catalog.get(&key))
}

fn matching<'a>(
    snapshot: &'a Snapshot,
    wanted: &str,
    is_match: impl Fn(&str, &str) -> bool,
) -> Vec<&'a MapInfo> {
    let mut matches: Vec<_> = votable_maps(snapshot)
        .filter(|map| {
            long_names(map)
                .chain([map.name.as_str()])
                .any(|known| is_match(&normalized(known), wanted))
        })
        .collect();
    matches.sort_by_cached_key(|map| map.key());
    matches
}

fn resolve<'a>(snapshot: &'a Snapshot, words: &[&'a str]) -> Resolution<'a> {
    let Some((first, _)) = words.split_first() else {
        return Resolution::Unchanged;
    };
    if votable_map(snapshot, first).is_some() {
        return Resolution::Unchanged;
    }

    let mut phrases = vec![(normalized(&words.concat()), None)];
    if let Some((last, rest)) = words.split_last()
        && !rest.is_empty()
        && is_factory(snapshot, last)
    {
        phrases.push((normalized(&rest.concat()), Some(*last)));
    }

    let exact = |known: &str, wanted: &str| known == wanted;
    let partial = |known: &str, wanted: &str| {
        wanted.chars().count() >= MIN_PARTIAL_LENGTH && known.contains(wanted)
    };
    for is_match in [exact, partial] {
        for (wanted, factory) in &phrases {
            if wanted.is_empty() {
                continue;
            }
            match matching(snapshot, wanted, is_match).as_slice() {
                [] => {}
                [map] => {
                    return Resolution::Found {
                        map,
                        factory: *factory,
                    };
                }
                several => return Resolution::Ambiguous(several.to_vec()),
            }
        }
    }
    Resolution::Unchanged
}

fn edit_distance(left: &str, right: &str) -> usize {
    let right: Vec<char> = right.chars().collect();
    let mut row: Vec<usize> = (0..=right.len()).collect();
    for (deleted, left_char) in left.chars().enumerate() {
        let mut diagonal = deleted;
        let mut left_cell = deleted + 1;
        for (cell, right_char) in row.iter_mut().skip(1).zip(&right) {
            let substituted = diagonal + usize::from(left_char != *right_char);
            diagonal = *cell;
            left_cell = substituted.min(*cell + 1).min(left_cell + 1);
            *cell = left_cell;
        }
        if let Some(first) = row.first_mut() {
            *first = deleted + 1;
        }
    }
    row.last().copied().unwrap_or_default()
}

/// Whether the long name reads like the short one: equal without a leading "the", or differing in at
/// most every fifth character.
fn is_similar(long_name: &str, short_name: &str) -> bool {
    let (long_name, short_name) = (normalized(long_name), normalized(short_name));
    let without_article = |name: &str| name.strip_prefix("the").unwrap_or(name).to_owned();
    let (long_name, short_name) = (without_article(&long_name), without_article(&short_name));
    let longer = long_name.chars().count().max(short_name.chars().count());
    edit_distance(&long_name, &short_name) * 5 <= longer
}

/// The long name as it may appear in a configstring, `None` when the map has no other name than its
/// short one.
fn shown_long_name(map: &MapInfo) -> Option<String> {
    let long_name: String = map
        .longname
        .chars()
        .filter(|character| !character.is_control() && !matches!(character, '\\' | '"' | ';'))
        .collect();
    let long_name = long_name.trim();
    (!normalized(long_name).is_empty() && long_name != map.name).then(|| long_name.to_owned())
}

fn long_name_of(snapshot: &Snapshot, short_name: &str) -> Option<String> {
    votable_map(snapshot, short_name).and_then(shown_long_name)
}

fn vote_string_with_long_name(snapshot: &Snapshot, vote_string: &str) -> Option<String> {
    let mut words = vote_string.split_whitespace().map(without_quotes);
    words.next()?.eq_ignore_ascii_case("map").then_some(())?;
    let short_name = words.next()?;
    let long_name = long_name_of(snapshot, short_name)
        .filter(|long_name| !is_similar(long_name, short_name))?;
    let factory: Vec<&str> = words.collect();
    if factory.iter().any(|word| word.starts_with('(')) {
        return None;
    }
    Some(
        ["map", long_name.as_str()]
            .into_iter()
            .map(str::to_owned)
            .chain([format!("({short_name})")])
            .chain(factory.into_iter().map(str::to_owned))
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// The map-end vote as info string: `\map_0\<name>\title_0\<title>\…`.
fn rotation_with_long_names(snapshot: &Snapshot, info_string: &str) -> Option<String> {
    let mut fields: Vec<String> = info_string.split('\\').map(str::to_owned).collect();
    let first_key = usize::from(info_string.starts_with('\\'));
    let entries: BTreeMap<&str, &str> = fields
        .get(first_key..)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[key, value]| (key.as_str(), value.as_str()))
        .collect();
    let titles: BTreeMap<String, String> = entries
        .iter()
        .filter_map(|(key, short_name)| {
            let slot = key.strip_prefix("map_")?;
            Some((format!("title_{slot}"), long_name_of(snapshot, short_name)?))
        })
        .collect();

    for [key, value] in fields.get_mut(first_key..)?.as_chunks_mut::<2>().0 {
        if let Some(title) = titles.get(key.as_str()) {
            value.clone_from(title);
        }
    }

    let rewritten = fields.join("\\");
    (rewritten != info_string && rewritten.len() <= MAX_INFO_STRING_LENGTH).then_some(rewritten)
}

fn tell_matches(player: &Bound<'_, Player>, matches: &[&MapInfo]) -> PyResult<()> {
    tell(player, "More than one map matches:")?;
    matches
        .iter()
        .take(MAX_LISTED_MATCHES)
        .try_for_each(|map| {
            tell(
                player,
                &format!("  ^4{}^7 (^4{}^7)", map.longname, map.name),
            )
        })?;
    match matches.len().checked_sub(MAX_LISTED_MATCHES) {
        None | Some(0) => Ok(()),
        Some(more) => tell(player, &format!("  and {more} more")),
    }
}

fn current_snapshot() -> Option<Arc<Snapshot>> {
    store::current()
}

#[pymethods]
impl MapNames {
    fn handle_client_command<'py>(
        slf: &Bound<'py, Self>,
        player: &Bound<'py, Player>,
        cmd: &str,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        let py = slf.py();
        let Some(words) = map_vote_words(cmd) else {
            return Ok(None);
        };
        let Some(snapshot) = current_snapshot() else {
            return Ok(None);
        };

        match resolve(&snapshot, &words) {
            Resolution::Unchanged => Ok(None),
            Resolution::Found { map, factory } => {
                let command = ["callvote", "map", map.name.as_str()]
                    .into_iter()
                    .chain(factory)
                    .collect::<Vec<_>>()
                    .join(" ");
                Ok(Some(command.into_pyobject(py)?.into_any()))
            }
            Resolution::Ambiguous(matches) => {
                tell_matches(player, &matches)?;
                Ok(Some(STOP_EVENT.into_pyobject(py)?.into_any()))
            }
        }
    }

    fn handle_set_configstring(_slf: &Bound<'_, Self>, index: u32, value: &str) -> Option<String> {
        let rewrite = match index {
            CS_VOTE_STRING => vote_string_with_long_name,
            CS_ROTATIONMAPS => rotation_with_long_names,
            _ => return None,
        };
        rewrite(current_snapshot()?.as_ref(), value)
    }
}

pub(super) fn create(py: Python<'_>) -> PyResult<Bound<'_, Plugin>> {
    let plugin = Bound::new(
        py,
        PyClassInitializer::from(Plugin::py_new(py)).add_subclass(MapNames),
    )?;

    register_hook(
        plugin.as_super(),
        EventName::ClientCommand,
        "handle_client_command",
        CommandPriorities::PRI_NORMAL,
    )?;
    register_hook(
        plugin.as_super(),
        EventName::SetConfigstring,
        "handle_set_configstring",
        CommandPriorities::PRI_NORMAL,
    )?;

    Ok(plugin.into_super())
}

#[cfg(test)]
mod mapnames_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{
        Resolution, edit_distance, is_similar, map_vote_words, resolve, rotation_with_long_names,
        vote_string_with_long_name,
    };
    use crate::maps::factory::Factory;
    use crate::maps::model::{FactoryInfo, MapInfo, WorldSpawn};
    use crate::maps::scan::Snapshot;

    fn snapshot() -> Snapshot {
        let mut snapshot = Snapshot::default();
        for (name, message) in [
            ("ra3map1", Some("Rocket Arena: Map 1")),
            ("campgrounds", Some("The Camping Grounds")),
            ("trinity", Some("Trinity")),
            ("longestyard", Some("The Longest Yard")),
            ("spacectf", Some("The Longest Yard CTF")),
            ("bare", None),
        ] {
            let worldspawn = WorldSpawn {
                message: message.map(str::to_owned),
                ..WorldSpawn::default()
            };
            let info = MapInfo::assemble(name, Some(worldspawn), Vec::new(), Vec::new());
            snapshot.maps.insert(info.key(), info);
        }
        let worldspawn = WorldSpawn {
            message: Some("Cold Storage".to_owned()),
            ..WorldSpawn::default()
        };
        let cold = MapInfo::assemble("coldmap", Some(worldspawn), Vec::new(), Vec::new());
        snapshot.catalog.insert(cold.key(), cold);
        snapshot.factories = vec![FactoryInfo {
            factory: Factory {
                id: "ca".to_owned(),
                title: None,
                author: None,
                description: None,
                basegt: None,
                cvars: Default::default(),
            },
            source: None,
        }];
        snapshot
    }

    #[rstest]
    #[case("callvote map ra3map1", Some(vec!["ra3map1"]))]
    #[case("CV Map \"The Camping Grounds\" ca", Some(vec!["The", "Camping", "Grounds", "ca"]))]
    #[case("callvote map", Some(vec![]))]
    #[case("callvote kick Eve", None)]
    #[case("say callvote map x", None)]
    #[case("", None)]
    fn only_map_votes_are_read(#[case] command: &str, #[case] expected: Option<Vec<&str>>) {
        assert_eq!(map_vote_words(command), expected);
    }

    #[rstest]
    #[case("The Camping Grounds", "campgrounds", None)]
    #[case("the camping grounds CA", "campgrounds", Some("CA"))]
    #[case("rocket arena map 1", "ra3map1", None)]
    #[case("camping", "campgrounds", None)]
    #[case("the longest yard", "longestyard", None)]
    #[case("yard ctf ca", "spacectf", Some("ca"))]
    #[case("cold storage", "coldmap", None)]
    fn long_names_are_resolved(
        #[case] args: &str,
        #[case] map_name: &str,
        #[case] expected_factory: Option<&str>,
    ) {
        let snapshot = snapshot();
        let words: Vec<&str> = args.split(' ').collect();

        let Resolution::Found { map, factory } = resolve(&snapshot, &words) else {
            panic!("expected a map for {args}");
        };

        assert_eq!((map.name.as_str(), factory), (map_name, expected_factory));
    }

    #[rstest]
    #[case("campgrounds")]
    #[case("coldmap ca")]
    #[case("CampGrounds ca")]
    #[case("nowhere")]
    #[case("th")]
    #[case("^1")]
    fn short_names_and_unknown_names_stay(#[case] args: &str) {
        let snapshot = snapshot();
        let words: Vec<&str> = args.split(' ').collect();

        assert_eq!(resolve(&snapshot, &words), Resolution::Unchanged);
    }

    #[rstest]
    #[case("", "", 0)]
    #[case("abc", "", 3)]
    #[case("", "abc", 3)]
    #[case("heroeskeep", "heroskeep", 1)]
    #[case("kitten", "sitting", 3)]
    fn edit_distance_counts_the_changed_characters(
        #[case] left: &str,
        #[case] right: &str,
        #[case] expected: usize,
    ) {
        assert_eq!(edit_distance(left, right), expected);
    }

    #[rstest]
    #[case("Hell's Gate", "hellsgate", true)]
    #[case("Heroes' Keep", "heroskeep", true)]
    #[case("The Longest Yard", "longestyard", true)]
    #[case("Edge", "theedge", true)]
    #[case("The Camping Grounds", "campgrounds", false)]
    #[case("Lost Arena", "13arena", false)]
    #[case("Rocket Arena: Map 1", "ra3map1", false)]
    fn similar_names_are_recognized(
        #[case] long_name: &str,
        #[case] short_name: &str,
        #[case] expected: bool,
    ) {
        assert_eq!(is_similar(long_name, short_name), expected);
    }

    #[test]
    fn a_similar_long_name_is_shown_in_the_map_end_vote_only() {
        let mut snapshot = snapshot();
        let worldspawn = WorldSpawn {
            message: Some("Heroes' Keep".to_owned()),
            ..WorldSpawn::default()
        };
        let info = MapInfo::assemble("heroskeep", Some(worldspawn), Vec::new(), Vec::new());
        snapshot.maps.insert(info.key(), info);

        assert_eq!(vote_string_with_long_name(&snapshot, "map heroskeep"), None);
        assert_eq!(
            rotation_with_long_names(&snapshot, r"\map_0\heroskeep\title_0\heroskeep").as_deref(),
            Some(r"\map_0\heroskeep\title_0\Heroes' Keep")
        );
    }

    #[test]
    fn several_matches_are_ambiguous() {
        let snapshot = snapshot();

        let Resolution::Ambiguous(matches) = resolve(&snapshot, &["longest"]) else {
            panic!("expected several matches");
        };

        let names: Vec<&str> = matches.iter().map(|map| map.name.as_str()).collect();
        assert_eq!(names, ["longestyard", "spacectf"]);
    }

    #[rstest]
    #[case("map ra3map1", Some("map Rocket Arena: Map 1 (ra3map1)"))]
    #[case("map ra3map1 ca", Some("map Rocket Arena: Map 1 (ra3map1) ca"))]
    #[case("map \"ra3map1\"", Some("map Rocket Arena: Map 1 (ra3map1)"))]
    #[case("map Rocket Arena (ra3map1)", None)]
    #[case("map coldmap", Some("map Cold Storage (coldmap)"))]
    #[case("map trinity", None)]
    #[case("map bare", None)]
    #[case("map nowhere", None)]
    #[case("kick ra3map1", None)]
    #[case("", None)]
    fn the_vote_string_shows_the_long_name(
        #[case] vote_string: &str,
        #[case] expected: Option<&str>,
    ) {
        assert_eq!(
            vote_string_with_long_name(&snapshot(), vote_string).as_deref(),
            expected
        );
    }

    #[rstest]
    #[case(
        r"\map_0\ra3map1\title_0\ra3map1\gt_0\4\map_1\campgrounds\title_1\x",
        Some(r"\map_0\ra3map1\title_0\Rocket Arena: Map 1\gt_0\4\map_1\campgrounds\title_1\The Camping Grounds")
    )]
    #[case(
        r"title_0\x\map_0\ra3map1",
        Some(r"title_0\Rocket Arena: Map 1\map_0\ra3map1")
    )]
    #[case(r"\map_0\nowhere\title_0\Somewhere", None)]
    #[case("", None)]
    fn the_map_end_vote_shows_the_long_names(
        #[case] info_string: &str,
        #[case] expected: Option<&str>,
    ) {
        assert_eq!(
            rotation_with_long_names(&snapshot(), info_string).as_deref(),
            expected
        );
    }
}

#[cfg(test)]
mod mapnames_creation_tests {
    use pyo3::intern;
    use rstest::rstest;

    use super::create;
    use crate::python::events::{
        ClientCommandDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
        SetConfigstringDispatcher,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::{EVENT_DISPATCHERS, pyshinqlx_test_support};
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn creating_the_plugin_registers_its_hooks(_pyshinqlx_setup: ()) {
        pyshinqlx_test_support::with_cvars(
            pyshinqlx_test_support::memory_cvars(&[("zmq_stats_enable", c"0")]),
            || {
                Python::attach(|py| {
                    let dispatchers = Bound::new(py, EventDispatcherManager::default())
                        .expect("this should not happen");
                    dispatchers
                        .add_dispatcher(&py.get_type::<ClientCommandDispatcher>())
                        .expect("could not add the dispatcher");
                    dispatchers
                        .add_dispatcher(&py.get_type::<SetConfigstringDispatcher>())
                        .expect("could not add the dispatcher");
                    EVENT_DISPATCHERS.store(Some(dispatchers.unbind().into()));

                    let plugin = create(py).expect("could not create the plugin");

                    assert!(
                        plugin
                            .getattr(intern!(py, "hooks"))
                            .and_then(|hooks| hooks.len())
                            .is_ok_and(|count| count == 2)
                    );
                })
            },
        );
    }
}

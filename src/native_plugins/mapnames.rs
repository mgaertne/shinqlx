//! Map votes with the long name of a map, the plugin `mapnames`.
//!
//! Players can call `callvote map` with the long name of a map instead of its file name, and the
//! votes show the long name next to the short one.

use alloc::collections::BTreeMap;

use shinqlx_plugin_api::{
    ClientCommandEvent, ClientId, ConfigstringEvent, Host, MapEntry, Plugin, TextVerdict,
    clean_text,
};

use super::host_ext::HostExt;
use crate::engine::types::{CS_ROTATIONMAPS, CS_VOTE_STRING};

const MIN_PARTIAL_LENGTH: usize = 3;
const MAX_LISTED_MATCHES: usize = 10;
const MAX_INFO_STRING_LENGTH: usize = 1023;

/// The maps a vote can name and the factories, as the host knows them.
struct Known {
    maps: Vec<MapEntry>,
    factories: Vec<String>,
}

impl Known {
    fn of(host: &dyn Host) -> Self {
        Self {
            maps: host.votable_maps(),
            factories: host.factory_ids(),
        }
    }

    fn votable_map(&self, short_name: &str) -> Option<&MapEntry> {
        self.maps
            .iter()
            .find(|map| map.name.eq_ignore_ascii_case(short_name))
    }

    fn is_factory(&self, id: &str) -> bool {
        self.factories
            .iter()
            .any(|factory| factory.eq_ignore_ascii_case(id))
    }
}

#[derive(Debug, PartialEq)]
enum Resolution<'a> {
    Unchanged,
    Found {
        map: &'a MapEntry,
        factory: Option<&'a str>,
    },
    Ambiguous(Vec<&'a MapEntry>),
}

fn normalized(text: &str) -> String {
    clean_text(text)
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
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

fn matching<'a>(
    known: &'a Known,
    wanted: &str,
    is_match: impl Fn(&str, &str) -> bool,
) -> Vec<&'a MapEntry> {
    let mut matches: Vec<_> = known
        .maps
        .iter()
        .filter(|map| {
            map.long_names()
                .chain([map.name.as_str()])
                .any(|name| is_match(&normalized(name), wanted))
        })
        .collect();
    matches.sort_by_cached_key(|map| map.name.to_ascii_lowercase());
    matches
}

fn resolve<'a>(known: &'a Known, words: &[&'a str]) -> Resolution<'a> {
    let Some((first, _)) = words.split_first() else {
        return Resolution::Unchanged;
    };
    if known.votable_map(first).is_some() {
        return Resolution::Unchanged;
    }

    let mut phrases = vec![(normalized(&words.concat()), None)];
    if let Some((last, rest)) = words.split_last()
        && !rest.is_empty()
        && known.is_factory(last)
    {
        phrases.push((normalized(&rest.concat()), Some(*last)));
    }

    let exact = |name: &str, wanted: &str| name == wanted;
    let partial = |name: &str, wanted: &str| {
        wanted.chars().count() >= MIN_PARTIAL_LENGTH && name.contains(wanted)
    };
    for is_match in [exact, partial] {
        for (wanted, factory) in &phrases {
            if wanted.is_empty() {
                continue;
            }
            match matching(known, wanted, is_match).as_slice() {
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
fn shown_long_name(map: &MapEntry) -> Option<String> {
    let long_name: String = map
        .long_name
        .chars()
        .filter(|character| !character.is_control() && !matches!(character, '\\' | '"' | ';'))
        .collect();
    let long_name = long_name.trim();
    (!normalized(long_name).is_empty() && long_name != map.name).then(|| long_name.to_owned())
}

fn long_name_of(known: &Known, short_name: &str) -> Option<String> {
    known.votable_map(short_name).and_then(shown_long_name)
}

fn vote_string_with_long_name(known: &Known, vote_string: &str) -> Option<String> {
    let mut words = vote_string.split_whitespace().map(without_quotes);
    words.next()?.eq_ignore_ascii_case("map").then_some(())?;
    let short_name = words.next()?;
    let long_name =
        long_name_of(known, short_name).filter(|long_name| !is_similar(long_name, short_name))?;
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
fn rotation_with_long_names(known: &Known, info_string: &str) -> Option<String> {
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
            Some((format!("title_{slot}"), long_name_of(known, short_name)?))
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

fn tell_matches(host: &dyn Host, client_id: ClientId, matches: &[&MapEntry]) {
    let lines = core::iter::once("More than one map matches:".to_owned())
        .chain(
            matches
                .iter()
                .take(MAX_LISTED_MATCHES)
                .map(|map| format!("  ^4{}^7 (^4{}^7)", map.long_name, map.name)),
        )
        .chain(
            matches
                .len()
                .checked_sub(MAX_LISTED_MATCHES)
                .filter(|&more| more > 0)
                .map(|more| format!("  and {more} more")),
        );
    for line in lines {
        host.tell_quietly(client_id, &line);
    }
}

/// Lets players call map votes with the long name of a map and shows the long names in the votes.
#[derive(Debug, Clone, Copy, Default)]
pub struct MapNames;

impl Plugin for MapNames {
    fn name(&self) -> &str {
        "mapnames"
    }

    fn client_command(&self, host: &dyn Host, event: &ClientCommandEvent<'_>) -> TextVerdict {
        let Some(words) = map_vote_words(event.command) else {
            return TextVerdict::Pass;
        };
        let known = Known::of(host);
        match resolve(&known, &words) {
            Resolution::Unchanged => TextVerdict::Pass,
            Resolution::Found { map, factory } => TextVerdict::Replace(
                ["callvote", "map", map.name.as_str()]
                    .into_iter()
                    .chain(factory)
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            Resolution::Ambiguous(matches) => {
                tell_matches(host, event.client_id, &matches);
                TextVerdict::Swallow
            }
        }
    }

    fn set_configstring(&self, host: &dyn Host, event: &ConfigstringEvent<'_>) -> TextVerdict {
        let rewrite = match event.index {
            CS_VOTE_STRING => vote_string_with_long_name,
            CS_ROTATIONMAPS => rotation_with_long_names,
            _ => return TextVerdict::Pass,
        };
        rewrite(&Known::of(host), event.value).map_or(TextVerdict::Pass, TextVerdict::Replace)
    }
}

#[cfg(test)]
mod mapnames_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{
        ClientCommandEvent, ClientId, ConfigstringEvent, MapEntry, PlayerInfo, Plugin, Team,
        TextVerdict,
    };

    use super::{
        CS_ROTATIONMAPS, CS_VOTE_STRING, Known, MapNames, Resolution, edit_distance, is_similar,
        map_vote_words, resolve, rotation_with_long_names, vote_string_with_long_name,
    };

    const CALLER: ClientId = ClientId::new(2);

    fn maps() -> Vec<MapEntry> {
        [
            ("bare", "bare"),
            ("campgrounds", "The Camping Grounds"),
            ("coldmap", "Cold Storage"),
            ("longestyard", "The Longest Yard"),
            ("ra3map1", "Rocket Arena: Map 1"),
            ("spacectf", "The Longest Yard CTF"),
            ("trinity", "Trinity"),
        ]
        .into_iter()
        .map(|(name, long_name)| MapEntry::new(name, long_name))
        .collect()
    }

    fn known_with(extra: Option<MapEntry>) -> Known {
        let mut maps = maps();
        maps.extend(extra);
        maps.sort_by(|left, right| left.name.cmp(&right.name));
        Known {
            maps,
            factories: vec!["ca".to_owned()],
        }
    }

    fn known() -> Known {
        known_with(None)
    }

    fn host() -> MemoryHost {
        MemoryHost::default()
            .with_maps(&maps(), &["ca"])
            .with_player(PlayerInfo::new(CALLER, "^2caller", 1, Team::Red))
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
        let known = known();
        let words: Vec<&str> = args.split(' ').collect();

        let Resolution::Found { map, factory } = resolve(&known, &words) else {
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
        let known = known();
        let words: Vec<&str> = args.split(' ').collect();

        assert_eq!(resolve(&known, &words), Resolution::Unchanged);
    }

    #[test]
    fn the_names_of_the_arenas_are_found_too() {
        let known = known_with(Some(
            MapEntry::new("duelmap", "Duel").with_arena_name("The Dusty Bridge"),
        ));

        let Resolution::Found { map, .. } = resolve(&known, &["dusty", "bridge"]) else {
            panic!("expected the map of the arena");
        };

        assert_eq!(map.name, "duelmap");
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
        let known = known_with(Some(MapEntry::new("heroskeep", "Heroes' Keep")));

        assert_eq!(vote_string_with_long_name(&known, "map heroskeep"), None);
        assert_eq!(
            rotation_with_long_names(&known, r"\map_0\heroskeep\title_0\heroskeep").as_deref(),
            Some(r"\map_0\heroskeep\title_0\Heroes' Keep")
        );
    }

    #[test]
    fn several_matches_are_ambiguous() {
        let known = known();

        let Resolution::Ambiguous(matches) = resolve(&known, &["longest"]) else {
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
            vote_string_with_long_name(&known(), vote_string).as_deref(),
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
            rotation_with_long_names(&known(), info_string).as_deref(),
            expected
        );
    }

    #[test]
    fn a_long_name_in_a_map_vote_is_replaced_by_the_short_one() {
        let host = host();

        assert_eq!(
            MapNames.client_command(
                &host,
                &ClientCommandEvent::new(CALLER, "callvote map the camping grounds ca")
            ),
            TextVerdict::Replace("callvote map campgrounds ca".to_owned())
        );
        assert_eq!(
            MapNames.client_command(
                &host,
                &ClientCommandEvent::new(CALLER, "callvote map trinity")
            ),
            TextVerdict::Pass
        );
        assert_eq!(
            MapNames.client_command(&host, &ClientCommandEvent::new(CALLER, "say hello")),
            TextVerdict::Pass
        );
    }

    #[test]
    fn an_ambiguous_vote_is_dropped_and_the_candidates_are_told_to_the_caller() {
        let host = host();

        let verdict = MapNames.client_command(
            &host,
            &ClientCommandEvent::new(CALLER, "callvote map longest"),
        );

        assert_eq!(verdict, TextVerdict::Swallow);
        assert_eq!(
            host.tells()
                .into_iter()
                .map(|(_, text)| text)
                .collect::<Vec<_>>(),
            [
                "More than one map matches:",
                "  ^4The Longest Yard^7 (^4longestyard^7)",
                "  ^4The Longest Yard CTF^7 (^4spacectf^7)",
            ]
        );
    }

    #[test]
    fn at_most_ten_candidates_are_listed() {
        let many: Vec<MapEntry> = (0..13)
            .map(|index| MapEntry::new(format!("arena{index:02}"), format!("Same Arena {index}")))
            .collect();
        let host = MemoryHost::default()
            .with_maps(&many, &[])
            .with_player(PlayerInfo::new(CALLER, "^2caller", 1, Team::Red));

        MapNames.client_command(&host, &ClientCommandEvent::new(CALLER, "cv map same arena"));

        let told: Vec<String> = host.tells().into_iter().map(|(_, text)| text).collect();
        assert_eq!(told.len(), 12);
        assert_eq!(told.last().map(String::as_str), Some("  and 3 more"));
    }

    #[test]
    fn the_configstrings_of_votes_show_the_long_names() {
        let host = host();

        assert_eq!(
            MapNames.set_configstring(
                &host,
                &ConfigstringEvent::new(CS_VOTE_STRING, "map coldmap")
            ),
            TextVerdict::Replace("map Cold Storage (coldmap)".to_owned())
        );
        assert_eq!(
            MapNames.set_configstring(
                &host,
                &ConfigstringEvent::new(CS_ROTATIONMAPS, r"\map_0\coldmap\title_0\x")
            ),
            TextVerdict::Replace(r"\map_0\coldmap\title_0\Cold Storage".to_owned())
        );
        assert_eq!(
            MapNames.set_configstring(&host, &ConfigstringEvent::new(3, "map coldmap")),
            TextVerdict::Pass
        );
        assert_eq!(
            MapNames.set_configstring(&host, &ConfigstringEvent::new(CS_VOTE_STRING, "map bare")),
            TextVerdict::Pass
        );
    }

    #[test]
    fn a_server_that_has_not_scanned_its_maps_changes_nothing() {
        let host = MemoryHost::default();

        assert_eq!(
            MapNames.client_command(
                &host,
                &ClientCommandEvent::new(CALLER, "callvote map the camping grounds")
            ),
            TextVerdict::Pass
        );
        assert_eq!(
            MapNames.set_configstring(
                &host,
                &ConfigstringEvent::new(CS_VOTE_STRING, "map coldmap")
            ),
            TextVerdict::Pass
        );
    }

    #[test]
    fn the_plugin_is_called_mapnames() {
        assert_eq!(MapNames.name(), "mapnames");
    }
}

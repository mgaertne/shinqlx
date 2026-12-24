//! What a console can complete from the names Quake Live and shinqlx bring and from what it knows of its sessions.

use std::collections::{HashMap, HashSet};

use crate::console::arguments::{console_arguments, plugin_arguments};
use crate::console::guide::{
    flags_for, help_for, plugin_command_help, plugin_command_names, qlx_cvar_names,
    shinqlx_command_names, value_labels,
};

/// Console commands of Quake Live, one per line.
const COMMANDS: &str = include_str!("commands.txt");
/// Console variables of Quake Live, one per line.
const CVARS: &str = include_str!("cvars.txt");

/// Console variables with their default and the values named in their usage: `name<TAB>default<TAB>value|value`.
const CVAR_VALUES: &str = include_str!("cvar_values.txt");

/// The default the server reported for a cvar, then the default and the values of its usage in the console guide, then
/// the range the server reported, without repeats.
fn known_values(cvar: &str, user: &Knowledge) -> Vec<String> {
    let guide = CVAR_VALUES
        .lines()
        .map(|line| line.splitn(3, '\t'))
        .find(|fields| {
            fields
                .clone()
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case(cvar))
        })
        .map(|mut fields| {
            let default = fields.nth(1).unwrap_or_default();
            let hints = fields.next().unwrap_or_default();
            core::iter::once(default)
                .chain(hints.split('|'))
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let learned = user.cvars.get(&cvar.to_lowercase());
    let labelled: Vec<String> = user
        .labels
        .get(&cvar.to_lowercase())
        .into_iter()
        .flatten()
        .map(|(value, _)| value.clone())
        .chain(
            value_labels(cvar)
                .into_iter()
                .map(|(value, _)| value.to_string()),
        )
        .collect();

    let mut values: Vec<String> = Vec::new();
    for value in learned
        .map(|cvar| cvar.default.clone())
        .into_iter()
        .chain(guide)
        .chain(labelled)
        .chain(
            learned
                .into_iter()
                .flat_map(|cvar| [cvar.minimum.clone(), cvar.maximum.clone()]),
        )
    {
        if !value.is_empty() && !values.contains(&value) {
            values.push(value);
        }
    }
    values
}

/// What a value of a cvar means: the user's own label first, then the one of the console guide.
fn value_label(cvar: &str, value: &str, user: &Knowledge) -> Option<String> {
    user.labels
        .get(&cvar.to_lowercase())
        .into_iter()
        .flatten()
        .find(|(known, _)| known == value)
        .map(|(_, label)| label.clone())
        .or_else(|| {
            value_labels(cvar)
                .into_iter()
                .find(|(known, _)| *known == value)
                .map(|(_, label)| label.to_string())
        })
}

/// The cvar whose value the cursor is at: `set <cvar> |` or `<cvar> |`.
fn cvar_of_value<'a>(words: &[&'a str]) -> Option<&'a str> {
    match words {
        [command, cvar] if is_set_command(command) => Some(cvar),
        [cvar] => Some(cvar),
        _ => None,
    }
}

/// The completions with the text for the list: the meaning for values, the description for names.
fn describe(
    found: Vec<String>,
    before: &str,
    start: usize,
    user: &Knowledge,
) -> Vec<(String, Option<String>)> {
    let words = before.split_whitespace().collect::<Vec<_>>();
    let cvar = cvar_of_value(&words);
    let describe_names = start == 0;

    found
        .into_iter()
        .map(|item| {
            let text = if describe_names {
                let letters = flag_letters(&item, user);
                let parts: Vec<String> = [
                    (!letters.is_empty()).then(|| format!("[{letters}]")),
                    setting_note(&item, user),
                    help_for(&item).map(str::to_string),
                ]
                .into_iter()
                .flatten()
                .collect();
                (!parts.is_empty()).then(|| parts.join(" "))
            } else if matches!(words.as_slice(), [qlx] if qlx.eq_ignore_ascii_case("qlx")) {
                plugin_command_help(&item).map(str::to_string)
            } else if matches!(words.as_slice(), [help] if help.eq_ignore_ascii_case("help")) {
                help_for(&item).map(str::to_string)
            } else {
                cvar.and_then(|cvar| {
                    value_label(cvar, &item, user).or_else(|| help_for(cvar).map(str::to_string))
                })
            };
            (item, text)
        })
        .collect()
}

fn is_set_command(command: &str) -> bool {
    ["set", "seta", "sets", "setu"]
        .iter()
        .any(|set| command.eq_ignore_ascii_case(set))
}

/// Names the user keeps in files or the server reported.
#[derive(Debug, Default)]
pub struct Knowledge {
    pub(super) names: Vec<String>,
    pub(super) maps: Vec<String>,
    pub(super) plugin_commands: Vec<String>,
    pub(super) usages: HashMap<String, String>,
    pub(super) factories: Vec<String>,
    pub(super) labels: HashMap<String, Vec<(String, String)>>,
    pub(super) cvars: HashMap<String, LearnedCvar>,
    pub(super) latched: HashSet<String>,
    pub(super) read_only: HashSet<String>,
    pub(super) cvar_flags: HashMap<String, String>,
}

/// The flag letters of the guide and of the server together; a latched cvar is not read-only.
fn effective_flags(cvar: &str, user: &Knowledge) -> String {
    let name = cvar.to_lowercase();
    let mut flags = flags_for(cvar).to_string();
    if let Some(reported) = user.cvar_flags.get(&name) {
        flags.push_str(reported);
    }
    if user.latched.contains(&name) {
        flags.retain(|flag| !matches!(flag, 'R' | 'W'));
        flags.push('L');
    } else if user.read_only.contains(&name) {
        flags.push('R');
    }
    flags
}

/// The letters once each, in the order of the slots of `cvarlist`, for the list: `SA`.
fn flag_letters(cvar: &str, user: &Knowledge) -> String {
    let flags = effective_flags(cvar, user);
    "SURIALCTW"
        .chars()
        .filter(|letter| flags.contains(*letter))
        .collect()
}

/// What setting the cvar does according to the guide and to what the server said: `latched`, `read-only` and so on.
fn setting_note(cvar: &str, user: &Knowledge) -> Option<String> {
    let flags = effective_flags(cvar, user);
    let notes: Vec<&str> = ['C', 'I', 'L', 'R', 'W']
        .into_iter()
        .filter(|flag| flags.contains(*flag))
        .map(|flag| match flag {
            'C' => "cheat",
            'I' => "init only",
            'L' => "latched",
            'R' => "read-only",
            _ => "write-protected",
        })
        .collect();

    (!notes.is_empty()).then(|| format!("[{}]", notes.join(", ")))
}

/// The default and the range of a cvar, as the server reported them.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct LearnedCvar {
    pub(super) default: String,
    pub(super) minimum: String,
    pub(super) maximum: String,
}

/// The usage the server reported for the command that the line starts with.
fn usage_hint(before: &str, user: &Knowledge) -> Option<String> {
    let command = before.split_whitespace().next()?.to_lowercase();
    user.usages.get(&command).cloned()
}

fn is_map_command(command: &str) -> bool {
    ["map", "devmap"]
        .iter()
        .any(|map| command.eq_ignore_ascii_case(map))
}

/// The names that start with `word` first, then the ones that only contain it, so `gametype` finds `g_gametype`.
fn matching_names<'a>(names: impl Iterator<Item = &'a str>, word: &str) -> Vec<String> {
    let word = word.to_lowercase();
    let (prefixed, containing): (Vec<&str>, Vec<&str>) = names
        .filter(|name| name.to_lowercase().contains(&word))
        .partition(|name| name.to_lowercase().starts_with(&word));
    owned(prefixed.into_iter().chain(containing))
}

/// What `help` answers by itself, see `guide::local_help`.
const HELP_TOPICS: [&str; 1] = ["cvarflags"];

/// Cvar names after `set`, the values of a cvar after `set <cvar>` or after the cvar itself, and map names after `map`,
/// `devmap` and `callvote map`, and the factories after the map.
fn argument_completions(before: &str, word: &str, user: &Knowledge) -> Vec<String> {
    let word = word.to_lowercase();
    let starts_with_word = |name: &str| name.to_lowercase().starts_with(&word);
    let starting = |names: Vec<String>| -> Vec<String> {
        names
            .into_iter()
            .filter(|name| starts_with_word(name))
            .collect()
    };
    let words = before.split_whitespace().collect::<Vec<_>>();

    match without_vote(&words) {
        [command] if is_map_command(command) => starting(user.maps.clone()),
        [command, _map] if is_map_command(command) => starting(user.factories.clone()),
        _ => match words.as_slice() {
            [command] if is_set_command(command) => matching_names(
                user.names
                    .iter()
                    .map(String::as_str)
                    .chain(CVARS.lines())
                    .chain(qlx_cvar_names()),
                &word,
            ),
            [command, cvar] if is_set_command(command) => starting(known_values(cvar, user)),
            [qlx] if qlx.eq_ignore_ascii_case("qlx") => plugin_commands(user)
                .into_iter()
                .filter(|name| {
                    let bare = name.trim_start_matches(|c: char| !c.is_alphanumeric());
                    starts_with_word(name) || starts_with_word(bare)
                })
                .collect(),
            [qlx, command, given @ ..] if qlx.eq_ignore_ascii_case("qlx") => {
                starting(plugin_argument_completions(command, given, user))
            }
            [help] if help.eq_ignore_ascii_case("help") => starting(owned(
                HELP_TOPICS.into_iter().chain(shinqlx_command_names()),
            )),
            [command, given @ ..] if !console_arguments(command, given).is_empty() => {
                starting(owned(console_arguments(command, given).iter().copied()))
            }
            [cvar] => starting(known_values(cvar, user)),
            _ => Vec::new(),
        },
    }
}

fn owned<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    names.map(str::to_string).collect()
}

/// The words of a vote about the map without the `callvote`, other words as they are.
fn without_vote<'a, 'b>(words: &'a [&'b str]) -> &'a [&'b str] {
    match words {
        [vote, rest @ ..]
            if vote.eq_ignore_ascii_case("callvote")
                && rest.first().is_some_and(|map| is_map_command(map)) =>
        {
            rest
        }
        words => words,
    }
}

/// The commands of the plugins the server reported, those of the standard plugins until it has.
fn plugin_commands(user: &Knowledge) -> Vec<String> {
    if user.plugin_commands.is_empty() {
        plugin_command_names().collect()
    } else {
        user.plugin_commands.clone()
    }
}

/// The maps and factories for the commands that change the map, the fixed words for the others.
fn plugin_argument_completions(command: &str, given: &[&str], user: &Knowledge) -> Vec<String> {
    let name = command.trim_start_matches(|c: char| !c.is_alphanumeric());
    if name.eq_ignore_ascii_case("map") || name.eq_ignore_ascii_case("changemap") {
        return match given.len() {
            0 => user.maps.clone(),
            1 => user.factories.clone(),
            _ => Vec::new(),
        };
    }

    plugin_arguments(command, given)
        .iter()
        .map(|argument| (*argument).to_string())
        .collect()
}

/// History entries starting with `buffer` come first, followed by the known commands and cvars that start with `word`
/// when the first word of the line is being completed, or by the cvar names and values that fit the arguments.
fn completions<'a>(
    buffer: &str,
    word: &str,
    start: usize,
    history: impl Iterator<Item = &'a str>,
    user: &Knowledge,
) -> Vec<String> {
    let mut found: Vec<String> = history
        .filter(|item| item.starts_with(buffer))
        .map(|item| item[start..].to_string())
        .collect();

    let known = if start == 0 {
        matching_names(
            user.names
                .iter()
                .map(String::as_str)
                .chain(COMMANDS.lines())
                .chain(shinqlx_command_names())
                .chain(CVARS.lines())
                .chain(qlx_cvar_names())
                .chain(["help"]),
            word,
        )
    } else {
        argument_completions(buffer.get(..start).unwrap_or_default(), word, user)
    };
    found.extend(known);

    let mut seen = HashSet::new();
    found.retain(|name| seen.insert(name.to_lowercase()));
    found
}

/// An entry of the list of completions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// The text that replaces the word at the cursor.
    pub value: String,
    /// What to list instead of the value.
    pub display: Option<String>,
    /// What the value means.
    pub description: Option<String>,
}

/// The completions for the word at the end of a line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Completion {
    /// The byte position at which the word starts.
    pub start: usize,
    /// What may replace the word, the best first.
    pub suggestions: Vec<Suggestion>,
}

impl Completion {
    /// The word of `typed` that the suggestions replace.
    #[must_use]
    pub fn word<'a>(&self, typed: &'a str) -> &'a str {
        typed.get(self.start..).unwrap_or_default()
    }
}

impl Knowledge {
    /// What may complete the last word of `typed`, the line up to the cursor. Lines of the `history`, newest
    /// first, come before the known names.
    pub fn complete<'a>(&self, typed: &str, history: impl Iterator<Item = &'a str>) -> Completion {
        let start = typed
            .char_indices()
            .rfind(|(_, character)| character.is_whitespace())
            .map_or(0, |(at, character)| at + character.len_utf8());
        let word = typed.get(start..).unwrap_or_default();
        let before = typed.get(..start).unwrap_or_default();

        let found = completions(typed, word, start, history, self);
        if found.is_empty()
            && start > 0
            && let Some(usage) = usage_hint(before, self)
        {
            return Completion {
                start,
                suggestions: vec![Suggestion {
                    value: word.to_string(),
                    display: Some(usage),
                    description: Some("reported by this server".to_string()),
                }],
            };
        }

        let suggestions = describe(found, before, start, self)
            .into_iter()
            .map(|(value, description)| Suggestion {
                value,
                display: None,
                description,
            })
            .collect();
        Completion { start, suggestions }
    }
}

#[cfg(test)]
mod completion_tests {
    use super::{
        Knowledge, LearnedCvar, completions, describe, known_values, setting_note, usage_hint,
        value_label,
    };
    use crate::console::guide::help_for;
    use crate::console::session_files::parse_labels;

    #[test]
    fn first_word_completes_known_commands_and_cvars() {
        let found = completions("sta", "sta", 0, [].into_iter(), &Knowledge::default());

        assert!(found.iter().any(|name| name == "status"), "{found:?}");
    }

    #[test]
    fn the_commands_of_shinqlx_complete_without_a_fetch() {
        let user = Knowledge::default();

        let plugin = completions("plugin", "plugin", 0, [].into_iter(), &user);
        let qlx = completions("ql", "ql", 0, [].into_iter(), &user);

        assert!(plugin.iter().any(|name| name == "plugincmds"), "{plugin:?}");
        assert!(qlx.iter().any(|name| name == "qlx"), "{qlx:?}");
    }

    #[test]
    fn the_cvars_of_shinqlx_complete_with_their_values_without_a_fetch() {
        let user = Knowledge::default();

        let first = completions("qlx_demoRec", "qlx_demoRec", 0, [].into_iter(), &user);
        let set = completions("set demoRec", "demoRec", 4, [].into_iter(), &user);
        let values = completions("qlx_mapsScan ", "", 13, [].into_iter(), &user);

        assert_eq!(first, ["qlx_demoRecord"]);
        assert_eq!(set, ["qlx_demoRecord"]);
        assert_eq!(values, ["1", "0", "2"]);
    }

    #[test]
    fn the_arguments_of_plugin_and_console_commands_complete() {
        let user = Knowledge {
            maps: vec!["aerowalk".to_string(), "campgrounds".to_string()],
            factories: vec!["ca".to_string(), "ctf".to_string()],
            ..Knowledge::default()
        };
        let complete = |buffer: &str, word: &str| {
            completions(
                buffer,
                word,
                buffer.len() - word.len(),
                [].into_iter(),
                &user,
            )
        };

        assert_eq!(complete("qlx !workshop re", "re"), ["remove"]);
        assert_eq!(complete("qlx !ban 3 1 d", "d"), ["days"]);
        assert_eq!(complete("qlx !map camp", "camp"), ["campgrounds"]);
        assert_eq!(complete("qlx !map campgrounds ", ""), ["ca", "ctf"]);
        assert!(complete("qlx !map campgrounds ca ", "").is_empty());
        assert_eq!(complete("reliable ", ""), ["reset"]);
        assert_eq!(complete("help plug", "plug"), ["plugincmds"]);
        assert!(complete("qlx !kick 3 ", "").is_empty());
    }

    #[test]
    fn qlx_completes_the_standard_plugins_as_long_as_the_server_reported_none() {
        let user = Knowledge::default();

        let found = completions("qlx checkb", "checkb", 4, [].into_iter(), &user);

        assert_eq!(found, ["!checkban"]);
    }

    #[test]
    fn names_match_in_the_middle_after_the_ones_that_start_with_the_word() {
        let user = Knowledge::default();

        let first = completions("gametype", "gametype", 0, [].into_iter(), &user);
        let set = completions("set gametype", "gametype", 4, [].into_iter(), &user);

        assert!(first.iter().any(|name| name == "g_gametype"), "{first:?}");
        assert!(set.iter().any(|name| name == "g_gametype"), "{set:?}");
        let ranked = completions("sv_", "sv_", 0, [].into_iter(), &user);
        let boundary = ranked.iter().position(|name| !name.starts_with("sv_"));
        assert!(
            boundary.is_none_or(|at| ranked[..at].iter().all(|name| name.starts_with("sv_"))),
            "{ranked:?}"
        );
    }

    #[test]
    fn first_word_completion_ignores_the_case() {
        let found = completions(
            "SV_HOST",
            "SV_HOST",
            0,
            [].into_iter(),
            &Knowledge::default(),
        );

        assert!(found.iter().any(|name| name == "sv_hostname"), "{found:?}");
    }

    #[test]
    fn history_comes_first_and_is_not_repeated() {
        let found = completions(
            "kick",
            "kick",
            0,
            ["kick bob", "kick"].into_iter(),
            &Knowledge::default(),
        );

        assert_eq!(found[..2], ["kick bob", "kick"]);
        assert_eq!(found.iter().filter(|name| *name == "kick").count(), 1);
    }

    #[test]
    fn repeats_between_history_and_lists_are_removed_regardless_of_the_case() {
        let user = Knowledge {
            names: vec!["sv_padpackets".to_string(), "sv_padPackets".to_string()],
            ..Knowledge::default()
        };

        let found = completions(
            "sv_pad",
            "sv_pad",
            0,
            ["sv_padPackets", "sv_padPackets"].into_iter(),
            &user,
        );

        assert_eq!(found, ["sv_padPackets"]);
    }

    #[test]
    fn user_names_are_completed_and_not_repeated() {
        let user = Knowledge {
            names: vec!["qlx_myplugin".to_string(), "status".to_string()],
            maps: Vec::new(),
            ..Knowledge::default()
        };

        let found = completions("qlx_my", "qlx_my", 0, [].into_iter(), &user);
        let status = completions("status", "status", 0, [].into_iter(), &user);

        assert_eq!(found, ["qlx_myplugin"]);
        assert_eq!(status.iter().filter(|name| *name == "status").count(), 1);
    }

    #[test]
    fn help_completes_its_topic() {
        let user = Knowledge::default();

        assert_eq!(
            completions("help cvar", "cvar", 5, [].into_iter(), &user),
            ["cvarflags"]
        );
        assert_eq!(
            completions("hel", "hel", 0, [].into_iter(), &user),
            ["help"]
        );
    }

    #[test]
    fn set_completes_cvar_names() {
        let found = completions(
            "set sv_host",
            "sv_host",
            4,
            [].into_iter(),
            &Knowledge::default(),
        );

        assert_eq!(found, ["sv_hostname"]);
    }

    #[test]
    fn set_completes_the_default_and_the_values_of_the_cvar() {
        let found = completions(
            "seta r_debugSurface ",
            "",
            20,
            [].into_iter(),
            &Knowledge::default(),
        );

        assert_eq!(found, ["0", "1", "2"]);
    }

    #[test]
    fn a_cvar_completes_its_values_without_set() {
        let found = completions(
            "cg_drawFPS 1",
            "1",
            11,
            [].into_iter(),
            &Knowledge::default(),
        );

        assert_eq!(found, ["1"]);
    }

    #[test]
    fn map_commands_complete_map_names() {
        let user = Knowledge {
            names: Vec::new(),
            maps: vec!["aerowalk".to_string(), "zen".to_string()],
            factories: vec!["ca".to_string(), "ctf".to_string()],
            ..Knowledge::default()
        };

        assert_eq!(
            completions("map ", "", 4, [].into_iter(), &user),
            ["aerowalk", "zen"]
        );
        assert_eq!(
            completions("devmap Z", "Z", 7, [].into_iter(), &user),
            ["zen"]
        );
        assert_eq!(
            completions("callvote map a", "a", 13, [].into_iter(), &user),
            ["aerowalk"]
        );
        assert!(completions("kick ", "", 5, [].into_iter(), &user).is_empty());
        assert_eq!(
            completions("map zen ", "", 8, [].into_iter(), &user),
            ["ca", "ctf"]
        );
        assert_eq!(
            completions("callvote map zen ct", "ct", 17, [].into_iter(), &user),
            ["ctf"]
        );
    }

    #[test]
    fn qlx_completes_the_commands_of_the_plugins() {
        let user = Knowledge {
            plugin_commands: vec![
                "!ban".to_string(),
                "!unban".to_string(),
                "version".to_string(),
            ],
            ..Knowledge::default()
        };

        assert_eq!(
            completions("qlx ", "", 4, [].into_iter(), &user),
            ["!ban", "!unban", "version"]
        );
        assert_eq!(
            completions("qlx un", "un", 4, [].into_iter(), &user),
            ["!unban"]
        );
        assert_eq!(
            completions("qlx !b", "!b", 4, [].into_iter(), &user),
            ["!ban"]
        );
        assert!(completions("kick ", "", 5, [].into_iter(), &user).is_empty());
    }

    #[test]
    fn qlx_describes_the_commands_of_the_standard_plugins() {
        let user = Knowledge::default();
        let found = ["!blue".to_string(), "mycmd".to_string()];

        let described = describe(found.to_vec(), "qlx ", 4, &user);

        assert!(
            described[0]
                .1
                .as_deref()
                .is_some_and(|text| text.contains("blue team")),
            "{described:?}"
        );
        assert_eq!(described[1].1, None);
    }

    #[test]
    fn the_qlx_cvars_are_described_by_name() {
        let user = Knowledge::default();

        let described = describe(vec!["qlx_commandPrefix".to_string()], "", 0, &user);

        assert!(
            described[0]
                .1
                .as_deref()
                .is_some_and(|text| text.contains("chat commands")),
            "{described:?}"
        );
    }

    #[test]
    fn the_guide_flags_that_limit_setting_are_noted() {
        let user = Knowledge::default();

        assert_eq!(
            setting_note("sv_cheats", &user),
            Some("[read-only]".to_string())
        );
        assert_eq!(
            setting_note("bot_enable", &user),
            Some("[latched]".to_string())
        );
        assert_eq!(setting_note("sv_hostname", &user), None);
    }

    #[test]
    fn init_only_and_cheat_cvars_are_noted_too() {
        let user = Knowledge::default();

        assert_eq!(
            setting_note("fs_basegame", &user),
            Some("[init only]".to_string())
        );
        assert_eq!(
            setting_note("bot_debug", &user),
            Some("[cheat]".to_string())
        );
    }

    #[test]
    fn the_cvar_of_a_value_is_the_word_before_it_or_after_set() {
        assert_eq!(super::cvar_of_value(&["g_gravity"]), Some("g_gravity"));
        assert_eq!(
            super::cvar_of_value(&["set", "g_gravity"]),
            Some("g_gravity")
        );
        assert_eq!(super::cvar_of_value(&["map", "campgrounds"]), None);
        assert_eq!(super::cvar_of_value(&["set", "a", "b"]), None);
    }

    #[test]
    fn the_flags_of_the_cvarlist_are_noted() {
        let mut user = Knowledge::default();
        user.cvar_flags
            .insert("sv_hostname".to_string(), "SAC".to_string());

        assert_eq!(
            setting_note("sv_hostname", &user),
            Some("[cheat]".to_string())
        );
    }

    #[test]
    fn a_read_only_cvar_reported_by_the_server_is_noted() {
        let mut user = Knowledge::default();
        user.read_only.insert("sv_hostname".to_string());

        assert_eq!(
            setting_note("sv_hostname", &user),
            Some("[read-only]".to_string())
        );
    }

    #[test]
    fn a_latched_cvar_reported_by_the_server_replaces_the_read_only_note() {
        let mut user = Knowledge::default();
        user.latched.insert("sv_cheats".to_string());

        assert_eq!(
            setting_note("sv_cheats", &user),
            Some("[latched]".to_string())
        );
        assert_eq!(setting_note("unknown_cvar", &user), None);
    }

    #[test]
    fn learned_defaults_and_ranges_come_before_and_after_the_guide_values() {
        let mut user = Knowledge::default();
        user.cvars.insert(
            "r_debugsurface".to_string(),
            LearnedCvar {
                default: "1".to_string(),
                minimum: "0".to_string(),
                maximum: "9".to_string(),
            },
        );

        assert_eq!(known_values("r_debugSurface", &user), ["1", "0", "2", "9"]);
    }

    #[test]
    fn the_learned_usage_is_found_by_the_command_of_the_line() {
        let mut user = Knowledge::default();
        user.usages
            .insert("dir".to_string(), "dir <directory> [extension]".to_string());

        assert_eq!(
            usage_hint("DIR ", &user).as_deref(),
            Some("dir <directory> [extension]")
        );
        assert_eq!(usage_hint("kick ", &user), None);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "takes minutes under Miri: searches the built-in help texts"
    )]
    fn values_are_listed_with_their_meaning_but_inserted_without_it() {
        let user = Knowledge::default();
        let found = completions("g_gametype ", "", 11, [].into_iter(), &user);

        let described = describe(found, "g_gametype ", 11, &user);

        let ca = described
            .iter()
            .find(|(value, _)| value == "4")
            .expect("the value 4 is offered");
        assert_eq!(ca.1.as_deref(), Some("Clan Arena"));
    }

    #[test]
    fn values_without_a_meaning_show_the_help_of_their_cvar() {
        let user = Knowledge::default();

        let described = describe(vec!["800".to_string()], "g_gravity ", 10, &user);

        assert_eq!(
            described[0].1.as_deref(),
            help_for("g_gravity"),
            "{described:?}"
        );
        assert!(described[0].1.is_some());
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "takes minutes under Miri: searches the built-in help texts"
    )]
    fn names_are_listed_with_their_description_however_many_there_are() {
        let user = Knowledge::default();

        let described = describe(vec!["addbot".to_string(); 60], "", 0, &user);

        assert!(described.iter().all(|(_, description)| {
            description.as_deref() == Some("Adds a computer opponent.")
        }));
    }

    #[test]
    fn the_flag_letters_of_a_cvar_lead_its_description_in_the_menu() {
        let mut user = Knowledge::default();
        user.cvar_flags
            .insert("timelimit".to_string(), "AC".to_string());

        let described = describe(
            vec!["timelimit".to_string(), "sv_cheats".to_string()],
            "",
            0,
            &user,
        );

        assert_eq!(
            described[0].1.as_deref(),
            Some("[SAC] [cheat] Sets the time limit on your server.")
        );
        assert!(
            described[1]
                .1
                .as_deref()
                .is_some_and(|text| text.starts_with("[R] [read-only]"))
        );
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "takes minutes under Miri: searches the built-in help texts"
    )]
    fn the_completion_replaces_the_word_before_the_cursor() {
        let knowledge = Knowledge::default();

        let value = knowledge.complete("g_gametype 4", [].into_iter());
        let after_blank = knowledge.complete("g_gametype ", [].into_iter());

        assert_eq!((value.start, value.word("g_gametype 4")), (11, "4"));
        assert!(
            after_blank
                .suggestions
                .iter()
                .any(|s| s.value == "4" && s.description.as_deref() == Some("Clan Arena"))
        );
    }

    #[test]
    fn a_wide_blank_separates_words_too() {
        let line = "map\u{a0}camp";

        let completion = Knowledge::default().complete(line, [line].into_iter());

        assert_eq!(completion.word(line), "camp");
    }

    #[test]
    fn user_values_get_their_own_meaning_before_the_guide() {
        let user = Knowledge {
            labels: parse_labels(&[
                "g_gametype\t4\tmy clan arena".to_string(),
                "qlx_mode\t7\tfast".to_string(),
                "broken line".to_string(),
            ]),
            ..Knowledge::default()
        };

        assert_eq!(
            value_label("G_GAMETYPE", "4", &user).as_deref(),
            Some("my clan arena")
        );
        assert_eq!(
            value_label("g_gametype", "5", &user).as_deref(),
            Some("Capture the Flag")
        );
        assert!(
            known_values("qlx_mode", &user)
                .iter()
                .any(|value| value == "7")
        );
    }

    #[test]
    fn the_default_of_a_cvar_without_value_hints_is_offered() {
        assert_eq!(known_values("g_gravity", &Knowledge::default()), ["800"]);
        assert!(known_values("no_such_cvar", &Knowledge::default()).is_empty());
    }

    #[test]
    fn later_words_only_complete_from_the_history() {
        let found = completions(
            "kick bo",
            "bo",
            5,
            ["kick bob"].into_iter(),
            &Knowledge::default(),
        );

        assert_eq!(found, ["bob"]);
    }
}

//! The fixed words that the commands of shinqlx and of its standard plugins take as arguments.

/// The standard plugins of shinqlx, for the commands that take the name of a plugin.
const PLUGINS: [&str; 11] = [
    "ban",
    "clan",
    "demos",
    "essentials",
    "log",
    "motd",
    "names",
    "permission",
    "plugin_manager",
    "silence",
    "workshop",
];

const TIME_UNITS: [&str; 7] = [
    "seconds", "minutes", "hours", "days", "weeks", "months", "years",
];

/// The words that can follow `<command> <given>`, where `command` is a console command of shinqlx.
pub(crate) fn console_arguments(command: &str, given: &[&str]) -> &'static [&'static str] {
    match (command.to_lowercase().as_str(), given) {
        ("reliable" | "scoreboard", []) => &["reset"],
        ("plugincmds", []) => &PLUGINS,
        _ => &[],
    }
}

/// The words that can follow `qlx <command> <given>`, with or without the prefix of the command.
pub(crate) fn plugin_arguments(command: &str, given: &[&str]) -> &'static [&'static str] {
    let command = command
        .trim_start_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    let first = given.first().map(|word| word.to_lowercase());

    match (command.as_str(), given.len(), first.as_deref()) {
        ("load" | "unload" | "reload", 0, _) => &PLUGINS,
        ("workshop", 0, _) => &["add", "remove", "list"],
        ("workshop", 1, Some("list")) => &["all"],
        ("workshop", 2, Some("remove")) => &["keep", "purge"],
        ("lock" | "unlock", 0, _) => &["red", "blue", "spectator"],
        ("request", 0, _) => &["demo"],
        ("ban" | "silence", 2, _) => &TIME_UNITS,
        ("setperm", 1, _) => &["0", "1", "2", "3", "4", "5"],
        _ => &[],
    }
}

#[cfg(test)]
mod arguments_tests {
    use super::{PLUGINS, TIME_UNITS, console_arguments, plugin_arguments};

    #[test]
    fn commands_of_the_plugins_take_their_words() {
        let expected: [(&str, &[&str], &[&str]); 13] = [
            ("!load", &[], &PLUGINS),
            ("RELOAD", &[], &PLUGINS),
            ("!workshop", &[], &["add", "remove", "list"]),
            ("!workshop", &["List"], &["all"]),
            ("!workshop", &["remove", "7"], &["keep", "purge"]),
            ("!workshop", &["add"], &[]),
            ("!unlock", &[], &["red", "blue", "spectator"]),
            ("!request", &[], &["demo"]),
            ("!ban", &["3", "1"], &TIME_UNITS),
            ("!silence", &["3", "1"], &TIME_UNITS),
            ("!ban", &["3"], &[]),
            ("!setperm", &["3"], &["0", "1", "2", "3", "4", "5"]),
            ("!kick", &[], &[]),
        ];

        for (command, given, words) in expected {
            assert_eq!(
                plugin_arguments(command, given),
                words,
                "{command} {given:?}"
            );
        }
    }

    #[test]
    fn console_commands_of_shinqlx_take_their_words() {
        assert_eq!(console_arguments("reliable", &[]), ["reset"]);
        assert_eq!(console_arguments("Scoreboard", &[]), ["reset"]);
        assert_eq!(console_arguments("plugincmds", &[]), PLUGINS);
        assert!(console_arguments("reliable", &["reset"]).is_empty());
        assert!(console_arguments("kick", &[]).is_empty());
    }
}

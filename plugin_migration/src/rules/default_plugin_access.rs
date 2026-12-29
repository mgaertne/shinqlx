use super::{Rule, RuleOutput, Warning};
use crate::source::{self, Source};
use crate::tree;

/// A default plugin that shinqlx provides in Rust, with the members that other plugins can call.
/// The commands and handlers of the plugin are Rust code and cannot be called from Python.
struct NativePlugin {
    name: &'static str,
    members: &'static [&'static str],
}

const NATIVE_PLUGINS: [NativePlugin; 12] = [
    NativePlugin {
        name: "ban",
        members: &["is_banned", "leave_status", "warn_player"],
    },
    NativePlugin {
        name: "clan",
        members: &[],
    },
    NativePlugin {
        name: "demos",
        members: &[],
    },
    NativePlugin {
        name: "essentials",
        members: &[],
    },
    NativePlugin {
        name: "log",
        members: &[],
    },
    NativePlugin {
        name: "mapnames",
        members: &[],
    },
    NativePlugin {
        name: "motd",
        members: &[],
    },
    NativePlugin {
        name: "names",
        members: &[],
    },
    NativePlugin {
        name: "permission",
        members: &[],
    },
    NativePlugin {
        name: "plugin_manager",
        members: &[],
    },
    NativePlugin {
        name: "silence",
        members: &["is_silenced"],
    },
    NativePlugin {
        name: "workshop",
        members: &[],
    },
];

/// Warns about uses of the plugin interface that shinqlx does not provide in the same way.
pub(crate) struct DefaultPluginAccess;

fn is_provided(plugin: &NativePlugin, member: &str) -> bool {
    plugin.members.contains(&member)
}

fn plugin_name_of_lookup<'a>(
    lookup: tree_sitter::Node<'_>,
    source: &Source<'a>,
) -> Option<&'a str> {
    if lookup.kind() != "subscript" {
        return None;
    }
    let plugins = lookup.child_by_field_name("value")?;
    let is_plugins = match plugins.kind() {
        "identifier" => source.text_of(plugins) == "plugins",
        "attribute" => plugins
            .child_by_field_name("attribute")
            .is_some_and(|name| source.text_of(name) == "plugins"),
        _ => false,
    };
    let key = lookup.child_by_field_name("subscript")?;
    (is_plugins && key.kind() == "string").then(|| source.text_of(key).trim_matches(['"', '\'']))
}

fn is_plugin_class(object: tree_sitter::Node<'_>, source: &Source<'_>) -> bool {
    match object.kind() {
        "identifier" => source.text_of(object) == "Plugin",
        "attribute" => object
            .child_by_field_name("attribute")
            .is_some_and(|name| source.text_of(name) == "Plugin"),
        _ => false,
    }
}

impl Rule for DefaultPluginAccess {
    fn name(&self) -> &'static str {
        "default-plugin-access"
    }

    fn apply(&self, source: &Source<'_>) -> RuleOutput {
        let mut output = RuleOutput::default();
        tree::walk(source.root(), &mut |node| {
            if node.kind() != "attribute" {
                return;
            }
            let Some(member) = node.child_by_field_name("attribute") else {
                return;
            };
            let member_name = source.text_of(member);

            if member_name == "next_frame_tasks" {
                output.warnings.push(Warning::new(
                    source::line_of(node),
                    "next_frame_tasks is a queue.SimpleQueue in shinqlx (put/get_nowait), use the \
                     next_frame decorator instead",
                ));
                return;
            }

            if matches!(member_name, "StatsListener" | "stats_listener")
                && node
                    .child_by_field_name("object")
                    .is_some_and(|object| matches!(source.text_of(object), "minqlx" | "shinqlx"))
            {
                output.warnings.push(Warning::new(
                    source::line_of(node),
                    "the stats listener exists in shinqlx only with the Cargo feature zmq-stats, \
                    the stats \
                     events work without the ZMQ socket",
                ));
                return;
            }

            if member_name == "cointoss"
                && node
                    .child_by_field_name("object")
                    .is_some_and(|object| is_plugin_class(object, source))
            {
                output.warnings.push(Warning::new(
                    source::line_of(node),
                    "Plugin.cointoss is gone in shinqlx, it did nothing in minqlx either",
                ));
                return;
            }

            let native_plugin = node
                .child_by_field_name("object")
                .and_then(|object| plugin_name_of_lookup(object, source))
                .and_then(|name| NATIVE_PLUGINS.iter().find(|plugin| plugin.name == name));
            if let Some(plugin) = native_plugin
                && !is_provided(plugin, member_name)
            {
                output.warnings.push(Warning::new(
                    source::line_of(node),
                    format!(
                        "the default plugin {name} is written in Rust and does not \
                        provide `{member_name}`, \
                         keep the Python plugin {name} in the plugins directory",
                        name = plugin.name
                    ),
                ));
            }
        });
        output
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{DefaultPluginAccess, NATIVE_PLUGINS};
    use crate::rules::Rule;
    use crate::source::Source;

    fn warnings(text: &str) -> usize {
        let source = Source::parse(text).expect("the test source is valid python");
        let output = DefaultPluginAccess.apply(&source);
        assert!(output.edits.is_empty());
        output.warnings.len()
    }

    #[rstest]
    #[case("self.plugins['essentials'].mappool\n", 1)]
    #[case("self.plugins[\"essentials\"].parse_mappool(path)\n", 1)]
    #[case("minqlx.Plugin.plugins['essentials'].update_player(p)\n", 1)]
    #[case("plugins['ban'].is_banned(p)\n", 0)]
    #[case("self.plugins['silence'].is_silenced(p)\n", 0)]
    #[case("self.plugins['essentials'].force(1, 2)\n", 1)]
    #[case("self.plugins['essentials'].cmd_kick(p, m, c)\n", 1)]
    #[case("self.plugins['ban'].handle_player_connect(p)\n", 1)]
    #[case("self.plugins['ban'].cmd_ban(p, m, c)\n", 1)]
    #[case("self.plugins['demos'].cmd_demo(p, m, c)\n", 1)]
    #[case("self.plugins['mapnames'].map_name(m)\n", 1)]
    #[case("self.plugins['ban'].leave_status(p)\n", 0)]
    #[case("self.plugins['ban'].warn_player(p, 0.5)\n", 0)]
    #[case("self.plugins['balance'].suggested_pair\n", 0)]
    #[case("self.plugins['fun'].play_sound(x)\n", 0)]
    #[case("self.other['essentials'].mappool\n", 0)]
    #[case("minqlx.next_frame_tasks.append(x)\n", 1)]
    #[case("minqlx.Plugin.cointoss(a, b)\n", 1)]
    #[case("Plugin.cointoss()\n", 1)]
    #[case("self.cointoss()\n", 0)]
    #[case("minqlx.stats_listener().stop()\n", 1)]
    #[case("isinstance(x, minqlx.StatsListener)\n", 1)]
    #[case("self.stats_listener = None\n", 0)]
    #[case("self.stats = None\n", 0)]
    fn counts_warnings(#[case] input: &str, #[case] expected: usize) {
        assert_eq!(warnings(input), expected);
    }

    fn names_in_the_native_plugin_list() -> Vec<String> {
        let path = format!(
            "{}/../src/python/native_plugins/mod.rs",
            env!("CARGO_MANIFEST_DIR")
        );
        let list = fs::read_to_string(&path).expect("could not read the list of the plugins");
        list.lines()
            .filter_map(|line| {
                let call = line.trim_start();
                let rest = call
                    .strip_prefix("rust(\"")
                    .or_else(|| call.strip_prefix("shell(\""))?;
                rest.split_once('"').map(|(name, _)| name.to_owned())
            })
            .collect()
    }

    #[test]
    fn the_table_lists_exactly_the_native_plugins_of_shinqlx() {
        let mut listed = names_in_the_native_plugin_list();
        let mut known = NATIVE_PLUGINS
            .iter()
            .map(|plugin| plugin.name.to_owned())
            .collect::<Vec<_>>();
        listed.sort();
        known.sort();

        assert!(!listed.is_empty(), "no plugin found in the list of shinqlx");
        assert_eq!(known, listed);
    }

    #[test]
    fn every_listed_member_exists_in_the_rust_plugin() {
        for plugin in NATIVE_PLUGINS
            .iter()
            .filter(|plugin| !plugin.members.is_empty())
        {
            let path = format!(
                "{}/../src/python/native_plugins/{}.rs",
                env!("CARGO_MANIFEST_DIR"),
                plugin.name,
            );
            let rust_source = fs::read_to_string(&path).expect("could not read the rust plugin");
            for member in plugin.members {
                assert!(
                    rust_source.contains(&format!("fn {member}("))
                        || rust_source.contains(&format!("fn {member}<")),
                    "{} does not define {member}",
                    plugin.name
                );
            }
        }
    }
}

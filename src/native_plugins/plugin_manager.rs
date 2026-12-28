//! Loading, unloading and reloading plugins while the server runs, the plugin `plugin_manager`.
//!
//! The commands `!load`, `!unload` and `!reload` act on one plugin, `!loadall`, `!unloadall` and
//! `!reloadall` on all of them but the manager itself. A plugin runs Python code when it is
//! reloaded, so `!reload`, `!loadall` and `!reloadall` do their work in the next frame and answer
//! in the channel the command was typed in.

use alloc::sync::Arc;
use core::time::Duration;

use shinqlx_plugin_api::{
    CommandContext, CommandOutcome, CommandSpec, Host, Plugin, PluginError, Timers,
};

use super::later::Later;

const NAME: &str = "plugin_manager";
const PERMISSION: i32 = 5;

type Operation = fn(&dyn Host, &str) -> Result<(), PluginError>;
type Command = fn(&Arc<Timers>, &CommandContext<'_>) -> CommandOutcome;

fn others(host: &dyn Host) -> Vec<String> {
    host.loaded_plugins()
        .into_iter()
        .filter(|plugin| plugin != NAME)
        .collect()
}

fn outcome_of(
    plugin: &str,
    (success, failure): (&str, &str),
    result: Result<(), PluginError>,
) -> String {
    match result {
        Ok(()) => format!("Plugin ^6{plugin} ^7has been successfully {success}."),
        Err(error) => format!("Plugin ^6{plugin} ^7has failed to {failure}: {error}"),
    }
}

/// Runs the operation on every other plugin and gives the failures, one line for each.
fn on_others(host: &dyn Host, operation: Operation, failure: &str) -> Vec<String> {
    others(host)
        .into_iter()
        .filter_map(|plugin| {
            operation(host, &plugin)
                .err()
                .map(|error| format!("Plugin ^6{plugin} ^7has failed to {failure}: {error}"))
        })
        .collect()
}

/// Does the work in the next frame and tells the channel of the command, or the console, when it
/// is done.
fn next_frame(
    timers: &Timers,
    context: &CommandContext<'_>,
    work: impl FnOnce(&dyn Host, Later) + Send + 'static,
) -> CommandOutcome {
    let later = Later::keep(context, NAME);
    timers.after(Duration::ZERO, move |host| {
        work(host, later);
        later.close(host);
    });
    CommandOutcome::Done
}

fn act_now(
    context: &CommandContext<'_>,
    words: (&str, &str),
    operation: Operation,
) -> CommandOutcome {
    let Some(plugin) = context.words().get(1) else {
        return CommandOutcome::Usage;
    };
    let result = operation(context.host(), plugin);
    context.reply(&outcome_of(plugin, words, result));
    CommandOutcome::Done
}

fn load(_timers: &Arc<Timers>, context: &CommandContext<'_>) -> CommandOutcome {
    act_now(context, ("loaded", "load"), |host, plugin| {
        host.load_plugin(plugin)
    })
}

fn unload(_timers: &Arc<Timers>, context: &CommandContext<'_>) -> CommandOutcome {
    act_now(context, ("unloaded", "unload"), |host, plugin| {
        host.unload_plugin(plugin)
    })
}

fn reload(timers: &Arc<Timers>, context: &CommandContext<'_>) -> CommandOutcome {
    let Some(plugin) = context.words().get(1).map(|plugin| (*plugin).to_owned()) else {
        return CommandOutcome::Usage;
    };
    next_frame(timers, context, move |host, later| {
        let result = host.reload_plugin(&plugin);
        later.say(host, &outcome_of(&plugin, ("reloaded", "reload"), result));
    })
}

fn load_all(timers: &Arc<Timers>, context: &CommandContext<'_>) -> CommandOutcome {
    next_frame(timers, context, |host, later| {
        let message = match host.load_preset_plugins() {
            Ok(()) => "Successfully loaded all plugins in ^6qlx_plugins^7.".to_owned(),
            Err(error) => format!("Plugins failed to load: {error}"),
        };
        later.say(host, &message);
    })
}

fn unload_all(_timers: &Arc<Timers>, context: &CommandContext<'_>) -> CommandOutcome {
    for failure in on_others(
        context.host(),
        |host, plugin| host.unload_plugin(plugin),
        "unload",
    ) {
        context.reply(&failure);
    }
    context.reply(&format!("Successfully unloaded all plugins except {NAME}."));
    CommandOutcome::Done
}

fn reload_all(timers: &Arc<Timers>, context: &CommandContext<'_>) -> CommandOutcome {
    next_frame(timers, context, |host, later| {
        for failure in on_others(host, |host, plugin| host.reload_plugin(plugin), "reload") {
            later.say(host, &failure);
        }
        later.say(
            host,
            &format!("Successfully reloaded all plugins except {NAME}."),
        );
    })
}

fn register(host: &dyn Host, timers: &Arc<Timers>, name: &str, usage: &str, command: Command) {
    let timers = Arc::clone(timers);
    let spec = CommandSpec::new([name])
        .with_permission(PERMISSION)
        .with_usage(usage);
    let handler = move |context: &CommandContext<'_>| command(&timers, context);
    if let Err(error) = host.register_command(spec, Arc::new(handler)) {
        let _ = host.print(&format!("{NAME}: {error}\n"));
    }
}

/// Loads, unloads and reloads plugins while the server runs.
#[derive(Debug, Default)]
pub struct PluginManager {
    timers: Arc<Timers>,
}

impl Plugin for PluginManager {
    fn name(&self) -> &str {
        NAME
    }

    fn init(&self, host: &dyn Host) {
        for (name, usage, command) in [
            ("load", "<plugin>", load as Command),
            ("unload", "<plugin>", unload),
            ("reload", "<plugin>", reload),
            ("loadall", "", load_all),
            ("unloadall", "", unload_all),
            ("reloadall", "", reload_all),
        ] {
            register(host, &self.timers, name, usage, command);
        }
    }

    fn frame(&self, host: &dyn Host) {
        self.timers.run(host);
    }
}

#[cfg(test)]
mod plugin_manager_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{Channel, ClientId, CommandOutcome, Plugin};

    use super::PluginManager;

    const ADMIN: ClientId = ClientId::new(0);

    fn manager(host: MemoryHost) -> (MemoryHost, PluginManager) {
        let manager = PluginManager::default();
        manager.init(&host);
        (host, manager)
    }

    fn run(host: &MemoryHost, message: &str) -> (CommandOutcome, Vec<String>) {
        let run = host
            .run_command(ADMIN, Channel::Chat, message)
            .expect("the command should run");
        (run.outcome, run.replies)
    }

    fn later(host: &MemoryHost) -> Vec<String> {
        host.later_replies()
            .into_iter()
            .map(|(_, text)| text)
            .collect()
    }

    #[test]
    fn the_manager_registers_its_six_commands_for_admins() {
        let (host, _) = manager(MemoryHost::default());

        let commands = host.registered_commands();

        assert_eq!(
            commands
                .iter()
                .map(|command| (command.names[0].as_str(), command.permission))
                .collect::<Vec<_>>(),
            [
                ("load", 5),
                ("unload", 5),
                ("reload", 5),
                ("loadall", 5),
                ("unloadall", 5),
                ("reloadall", 5),
            ]
        );
        assert_eq!(commands[0].usage, "<plugin>");
        assert_eq!(commands[3].usage, "");
    }

    #[rstest]
    #[case("!load", "load")]
    #[case("!unload", "unload")]
    #[case("!reload", "reload")]
    fn commands_for_one_plugin_ask_for_usage_without_one(
        #[case] message: &str,
        #[case] name: &str,
    ) {
        let (host, _) = manager(MemoryHost::default());

        let (outcome, replies) = run(&host, message);

        assert_eq!(outcome, CommandOutcome::Usage, "{name}");
        assert_eq!(replies, [format!("^7Usage: ^6!{name} <plugin>")]);
        assert_eq!(host.plugin_actions(), Vec::<String>::new());
    }

    #[rstest]
    #[case(
        "!load ban",
        "Plugin ^6ban ^7has been successfully loaded.",
        "load ban"
    )]
    #[case(
        "!unload ban",
        "Plugin ^6ban ^7has been successfully unloaded.",
        "unload ban"
    )]
    fn load_and_unload_report_their_success(
        #[case] message: &str,
        #[case] expected: &str,
        #[case] action: &str,
    ) {
        let (host, _) = manager(MemoryHost::default().with_plugins(&["ban"]));

        let (outcome, replies) = run(&host, message);

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(replies, [expected]);
        assert_eq!(host.plugin_actions(), [action]);
    }

    #[rstest]
    #[case("!load ban", "load")]
    #[case("!unload ban", "unload")]
    fn load_and_unload_report_their_failure(#[case] message: &str, #[case] verb: &str) {
        let (host, _) = manager(
            MemoryHost::default().with_plugin_failure("ban", "PluginLoadError - it is broken"),
        );

        let (_, replies) = run(&host, message);

        assert_eq!(
            replies,
            [format!(
                "Plugin ^6ban ^7has failed to {verb}: PluginLoadError - it is broken"
            )]
        );
    }

    #[test]
    fn a_plugin_with_the_source_in_its_name_goes_to_the_loader_as_typed() {
        let (host, _) = manager(MemoryHost::default());

        run(&host, "!load r!essentials");

        assert_eq!(host.plugin_actions(), ["load r!essentials"]);
    }

    #[test]
    fn reload_happens_in_the_next_frame_and_answers_in_the_channel() {
        let (host, manager) = manager(MemoryHost::default().with_plugins(&["ban"]));

        let (outcome, replies) = run(&host, "!reload ban");

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(replies, Vec::<String>::new());
        assert_eq!(host.plugin_actions(), Vec::<String>::new());
        assert_eq!(host.kept_replies().len(), 1);

        manager.frame(&host);

        assert_eq!(host.plugin_actions(), ["reload ban"]);
        assert_eq!(
            later(&host),
            ["Plugin ^6ban ^7has been successfully reloaded."]
        );
        assert_eq!(host.kept_replies(), Vec::new());
    }

    #[test]
    fn a_failed_reload_tells_why_in_the_next_frame() {
        let (host, manager) =
            manager(MemoryHost::default().with_plugin_failure("ban", "PluginLoadError - gone"));

        run(&host, "!reload ban");
        manager.frame(&host);

        assert_eq!(
            later(&host),
            ["Plugin ^6ban ^7has failed to reload: PluginLoadError - gone"]
        );
    }

    #[test]
    fn loadall_loads_the_preset_in_the_next_frame() {
        let (host, manager) = manager(MemoryHost::default());

        run(&host, "!loadall");
        assert_eq!(host.plugin_actions(), Vec::<String>::new());
        manager.frame(&host);

        assert_eq!(host.plugin_actions(), ["load_preset "]);
        assert_eq!(
            later(&host),
            ["Successfully loaded all plugins in ^6qlx_plugins^7."]
        );
    }

    #[test]
    fn a_preset_that_fails_to_load_is_told() {
        let (host, manager) =
            manager(MemoryHost::default().with_plugin_failure("", "PluginLoadError - no preset"));

        run(&host, "!loadall");
        manager.frame(&host);

        assert_eq!(
            later(&host),
            ["Plugins failed to load: PluginLoadError - no preset"]
        );
    }

    #[test]
    fn unloadall_unloads_every_other_plugin_and_keeps_the_manager() {
        let (host, _) =
            manager(MemoryHost::default().with_plugins(&["essentials", "plugin_manager", "ban"]));

        let (outcome, replies) = run(&host, "!unloadall");

        assert_eq!(outcome, CommandOutcome::Done);
        assert_eq!(host.plugin_actions(), ["unload essentials", "unload ban"]);
        assert_eq!(
            replies,
            ["Successfully unloaded all plugins except plugin_manager."]
        );
    }

    #[test]
    fn unloadall_names_the_plugins_that_fail_to_unload() {
        let (host, _) = manager(
            MemoryHost::default()
                .with_plugins(&["essentials", "ban"])
                .with_plugin_failure("ban", "PluginUnloadError - stuck"),
        );

        let (_, replies) = run(&host, "!unloadall");

        assert_eq!(
            replies,
            [
                "Plugin ^6ban ^7has failed to unload: PluginUnloadError - stuck",
                "Successfully unloaded all plugins except plugin_manager.",
            ]
        );
    }

    #[test]
    fn reloadall_reloads_every_other_plugin_in_the_next_frame() {
        let (host, manager) = manager(
            MemoryHost::default()
                .with_plugins(&["plugin_manager", "essentials", "ban"])
                .with_plugin_failure("ban", "PluginLoadError - gone"),
        );

        run(&host, "!reloadall");
        assert_eq!(host.plugin_actions(), Vec::<String>::new());
        manager.frame(&host);

        assert_eq!(host.plugin_actions(), ["reload essentials", "reload ban"]);
        assert_eq!(
            later(&host),
            [
                "Plugin ^6ban ^7has failed to reload: PluginLoadError - gone",
                "Successfully reloaded all plugins except plugin_manager.",
            ]
        );
    }

    #[test]
    fn the_plugin_is_called_plugin_manager() {
        assert_eq!(PluginManager::default().name(), "plugin_manager");
    }
}

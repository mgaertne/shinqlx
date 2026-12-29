//! What the built-in plugins do with the host over and over: tell the console what went wrong and
//! register the commands they own.

use alloc::sync::Arc;
use core::fmt::Display;

use shinqlx_plugin_api::{CommandHandler, CommandSpec, Host};

pub(super) trait HostExt: Host {
    /// Prints the error to the console of the server, led by the name of the plugin.
    fn report(&self, plugin: &str, error: &dyn Display) {
        let _ = self.print(&format!("{plugin}: {error}\n"));
    }

    /// Registers a command of the plugin and reports it if the host refuses it.
    fn register(&self, plugin: &str, spec: CommandSpec, handler: Arc<dyn CommandHandler>) {
        if let Err(error) = self.register_command(spec, handler) {
            self.report(plugin, &error);
        }
    }

    /// Registers every command of the plugin and reports the ones the host refuses.
    fn register_all(
        &self,
        plugin: &str,
        commands: impl IntoIterator<Item = (CommandSpec, Arc<dyn CommandHandler>)>,
    ) {
        for (spec, handler) in commands {
            self.register(plugin, spec, handler);
        }
    }
}

impl<H: Host + ?Sized> HostExt for H {}

#[cfg(test)]
mod host_ext_tests {
    use alloc::sync::Arc;

    use pretty_assertions::assert_eq;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{CommandContext, CommandHandler, CommandOutcome, CommandSpec};

    use super::HostExt;

    fn handler() -> Arc<dyn CommandHandler> {
        Arc::new(|_: &CommandContext<'_>| CommandOutcome::Done)
    }

    #[test]
    fn an_error_is_printed_with_the_name_of_the_plugin() {
        let host = MemoryHost::default();

        host.report("motd", &"it broke");

        assert_eq!(host.printed(), ["motd: it broke\n"]);
    }

    #[test]
    fn the_commands_register_and_the_refused_ones_are_reported() {
        let host = MemoryHost::default();

        host.register_all(
            "demo",
            [
                (CommandSpec::new(["first"]), handler()),
                (CommandSpec::new(Vec::<&str>::new()), handler()),
                (CommandSpec::new(["second"]), handler()),
            ],
        );

        assert_eq!(host.printed().len(), 1);
        assert!(host.printed()[0].starts_with("demo: "));
    }
}

# shinqlx_plugin_api

The API for plugins of [shinqlx](https://github.com/mgaertne/shinqlx) that are written in Rust, and a host to test them
without a server.

A plugin implements the trait `Plugin`, reacts to the events of the game and registers commands through the `Host` that
the server hands it. The module `testing` has a `MemoryHost` that stands in for the server, so a plugin is tested with
`cargo test` and needs no running Quake Live server.

```rust
use shinqlx_plugin_api::{CommandContext, CommandOutcome, CommandSpec, Host, Plugin};
use std::sync::Arc;

struct Hello;

impl Plugin for Hello {
    fn init(&self, host: &dyn Host) {
        let greet = |context: &CommandContext<'_>| {
            context.reply("Hello!");
            CommandOutcome::Done
        };
        let _ = host.register_command(CommandSpec::new(["hello"]), Arc::new(greet));
    }
}
```

The crate documentation describes the events, the commands, the timers and the database of the plugins with examples.
The page "Plugins in Rust" of the [documentation of shinqlx](https://github.com/mgaertne/shinqlx/blob/main/docs/rust_plugins.rst)
explains how a plugin is built into the server or loaded as a library.

## License

BSD 3-Clause, see the file `LICENSE` of the repository.

//! The answer of a command that is done later.

use shinqlx_plugin_api::{CommandContext, Host, ReplyId};

/// Where the answer of a command goes when it is done: the channel the command was typed in, or the
/// console of the server if that channel could not be kept.
#[derive(Debug, Clone, Copy)]
pub(super) struct Later {
    reply: Option<ReplyId>,
    plugin: &'static str,
}

impl Later {
    /// Keeps the channel of the command for the plugin.
    pub(super) fn keep(context: &CommandContext<'_>, plugin: &'static str) -> Self {
        Self::new(context.keep_reply(), plugin)
    }

    pub(super) fn new(reply: Option<ReplyId>, plugin: &'static str) -> Self {
        Self { reply, plugin }
    }

    pub(super) fn say(self, host: &dyn Host, text: &str) {
        match self.reply {
            Some(id) => {
                let _ = host.reply_to(id, text);
            }
            None => {
                let _ = host.print(&format!("{}: {text}\n", self.plugin));
            }
        }
    }

    pub(super) fn close(self, host: &dyn Host) {
        if let Some(id) = self.reply {
            host.drop_reply(id);
        }
    }
}

#[cfg(test)]
mod later_tests {
    use pretty_assertions::assert_eq;
    use shinqlx_plugin_api::testing::MemoryHost;

    use super::Later;

    #[test]
    fn an_answer_without_a_kept_channel_goes_to_the_console_with_the_name_of_the_plugin() {
        let host = MemoryHost::default();

        Later::new(None, "sample").say(&host, "Item 99 is installed");
        Later::new(None, "sample").close(&host);

        assert_eq!(host.printed(), ["sample: Item 99 is installed\n"]);
        assert_eq!(host.later_replies(), Vec::new());
    }
}

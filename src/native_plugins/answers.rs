//! How the commands of the native plugins answer: to the caller only.

use shinqlx_plugin_api::{CommandContext, CommandOutcome};

/// Answers the caller only, as the Python plugins did through the dummy player of the console, and
/// ends the command with this answer.
pub(super) fn tell_privately(context: &CommandContext<'_>, message: &str) -> CommandOutcome {
    context.tell_caller(message);
    CommandOutcome::StopAll
}

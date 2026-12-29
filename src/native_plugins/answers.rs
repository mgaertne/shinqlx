//! How the commands of the native plugins answer: to the caller only, and when the database does not.

use shinqlx_plugin_api::{CommandContext, CommandOutcome, HostError};

const DATABASE_DID_NOT_ANSWER: &str = "The database did not answer.";

/// Answers the caller only, as the Python plugins did through the dummy player of the console, and
/// ends the command with this answer.
pub(super) fn tell_privately(context: &CommandContext<'_>, message: &str) -> CommandOutcome {
    context.tell_caller(message);
    CommandOutcome::StopAll
}

/// Runs a command that needs the database, and tells the caller if the database did not answer.
pub(super) fn answered(
    context: &CommandContext<'_>,
    command: impl FnOnce(&CommandContext<'_>) -> Result<CommandOutcome, HostError>,
) -> CommandOutcome {
    command(context).unwrap_or_else(|_| {
        context.reply(DATABASE_DID_NOT_ANSWER);
        CommandOutcome::StopAll
    })
}

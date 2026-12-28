//! What the commands of the native plugins answer when the database does not.

use shinqlx_plugin_api::{CommandContext, CommandOutcome, HostError};

const DATABASE_DID_NOT_ANSWER: &str = "The database did not answer.";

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

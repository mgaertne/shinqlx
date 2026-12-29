//! How the commands of the native plugins answer: to the caller only, and when the database does not.

use shinqlx_plugin_api::{Channel, CommandContext, CommandOutcome, HostError};

const DATABASE_DID_NOT_ANSWER: &str = "The database did not answer.";

/// Replies to the caller only and keeps the command out of the chat. A caller on the console has no
/// client number to tell, so the answer goes to the console, as the Python plugins did through the
/// dummy player of the console.
pub(super) fn tell_privately(context: &CommandContext<'_>, message: &str) -> CommandOutcome {
    if context.channel() == Channel::Console {
        context.reply(message);
    } else {
        let _ = context.host().tell(context.caller(), message);
    }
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

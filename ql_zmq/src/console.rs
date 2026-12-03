//! What the rcon consoles of `ql_rcon` and `ql_deck` have in common: the completion, the local help, and what
//! they learn from the replies of a server.

mod arguments;
mod completion;
mod dialogue;
mod fetch;
mod guide;
mod learn;
mod profile;
mod replies;
mod session_files;
mod status;

pub use completion::{Completion, Knowledge, Suggestion};
pub use dialogue::{CompletionStore, Dialogue, Typed};
pub use fetch::{Completions, Fetched};
pub use learn::Learned;
pub use profile::{Connection, ServerFile};
pub use session_files::SessionFiles;

/// The names in alphabetical order, each once, whatever their case.
fn sorted_unique(mut names: Vec<String>) -> Vec<String> {
    names.sort_unstable_by_key(|name| name.to_lowercase());
    names.dedup_by_key(|name| name.to_lowercase());
    names
}

//! The words of a command, read as the values the command needs.

use core::error::Error;
use core::fmt;
use core::str::FromStr;

use crate::command::CommandContext;
use crate::host::HostError;
use crate::targets::{Resolution, Target};
use crate::types::PlayerInfo;

const INVALID_ID: &str = "Invalid ID.";

/// Why a command ends before it did its work.
///
/// A command that returns it in a `Result` (see [`IntoCommandOutcome`](crate::IntoCommandOutcome))
/// does not answer by itself: the usage is shown, or the caller is told, privately.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Failure {
    /// A word that the command needs is missing, so the usage is shown.
    Usage,
    /// The caller was told already, for example that a name matched several players.
    Reported,
    /// The caller is told this, as it stands.
    Invalid(String),
    /// A call of the host failed.
    Host(HostError),
}

impl Failure {
    /// A failure that tells the caller `message`.
    #[must_use]
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }

    /// The same failure, but a word that was not understood is told with `message` instead of the
    /// words of the kind of value. The other failures stay as they are.
    #[must_use]
    pub fn saying(self, message: &str) -> Self {
        match self {
            Self::Invalid(_) => Self::Invalid(message.to_owned()),
            other => other,
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage => f.write_str("a word of the command is missing"),
            Self::Reported => f.write_str("the caller has been told"),
            Self::Invalid(message) => f.write_str(message),
            Self::Host(error) => fmt::Display::fmt(error, f),
        }
    }
}

impl Error for Failure {}

impl From<HostError> for Failure {
    fn from(error: HostError) -> Self {
        Self::Host(error)
    }
}

/// A value that a word of a command can be read as.
///
/// ```
/// use shinqlx_plugin_api::testing::MemoryHost;
/// use shinqlx_plugin_api::{
///     Channel, ClientId, CommandContext, CommandOutcome, CommandSpec, Failure, Host, PlayerInfo,
///     Team,
/// };
/// use std::sync::Arc;
///
/// let ada = ClientId::new(1);
/// let host = MemoryHost::default()
///     .with_command_prefix("!")
///     .with_player(PlayerInfo::new(ada, "Ada", 1, Team::Red));
/// let handler = |context: &CommandContext<'_>| -> Result<CommandOutcome, Failure> {
///     let mut args = context.args();
///     let player: PlayerInfo = args.required()?;
///     let times: Option<u32> = args.optional()?;
///     context.reply(&format!("{} x{}", player.name, times.unwrap_or(1)));
///     Ok(CommandOutcome::Done)
/// };
/// host.register_command(CommandSpec::new(["hit"]), Arc::new(handler))
///     .expect("the host takes the command");
///
/// let run = host.run_command(ada, Channel::Chat, "!hit ada 3").expect("the command matched");
/// assert_eq!(run.replies, ["Ada x3"]);
///
/// let run = host.run_command(ada, Channel::Chat, "!hit").expect("the command matched");
/// assert_eq!(run.outcome, CommandOutcome::Usage);
/// ```
pub trait FromWord: Sized {
    /// Reads the word, or says why it is no such value.
    ///
    /// # Errors
    ///
    /// [`Failure::Invalid`] if the word is no such value, [`Failure::Reported`] if the caller was
    /// told already.
    fn from_word(context: &CommandContext<'_>, word: &str) -> Result<Self, Failure>;
}

fn parsed<T: FromStr>(word: &str, kind: &str) -> Result<T, Failure> {
    word.parse()
        .map_err(|_| Failure::invalid(format!("Invalid {kind}: {word}.")))
}

impl FromWord for String {
    fn from_word(_context: &CommandContext<'_>, word: &str) -> Result<Self, Failure> {
        Ok(word.to_owned())
    }
}

impl FromWord for i32 {
    fn from_word(_context: &CommandContext<'_>, word: &str) -> Result<Self, Failure> {
        parsed(word, "number")
    }
}

impl FromWord for u32 {
    fn from_word(_context: &CommandContext<'_>, word: &str) -> Result<Self, Failure> {
        parsed(word, "number")
    }
}

impl FromWord for i64 {
    fn from_word(_context: &CommandContext<'_>, word: &str) -> Result<Self, Failure> {
        parsed(word, "number")
    }
}

impl FromWord for f64 {
    fn from_word(_context: &CommandContext<'_>, word: &str) -> Result<Self, Failure> {
        parsed(word, "number")
    }
}

impl FromWord for Target {
    fn from_word(context: &CommandContext<'_>, word: &str) -> Result<Self, Failure> {
        match context.resolve(word) {
            Resolution::Target(target) => Ok(target),
            Resolution::Reported => Err(Failure::Reported),
            _ => Err(Failure::invalid(INVALID_ID)),
        }
    }
}

impl FromWord for PlayerInfo {
    fn from_word(context: &CommandContext<'_>, word: &str) -> Result<Self, Failure> {
        match Target::from_word(context, word)? {
            Target::Connected(player) => Ok(player),
            _ => Err(Failure::invalid(INVALID_ID)),
        }
    }
}

/// The words of a command after its name, read one after the other.
#[derive(Debug)]
pub struct Arguments<'c, 'a> {
    context: &'c CommandContext<'a>,
    next: usize,
}

impl<'c, 'a> Arguments<'c, 'a> {
    pub(crate) const fn new(context: &'c CommandContext<'a>) -> Self {
        Self { context, next: 1 }
    }

    /// The next word, read as a `T`.
    ///
    /// # Errors
    ///
    /// [`Failure::Usage`] if there is no word left, otherwise what [`FromWord::from_word`] says.
    pub fn required<T: FromWord>(&mut self) -> Result<T, Failure> {
        self.optional()?.ok_or(Failure::Usage)
    }

    /// The next word, read as a `T`, or `None` if there is no word left.
    ///
    /// # Errors
    ///
    /// What [`FromWord::from_word`] says about a word that is there.
    pub fn optional<T: FromWord>(&mut self) -> Result<Option<T>, Failure> {
        let Some(word) = self.context.words().get(self.next) else {
            return Ok(None);
        };
        self.next += 1;
        T::from_word(self.context, word).map(Some)
    }

    /// All the words that are left, joined with a space; empty if there are none.
    pub fn rest(&mut self) -> String {
        let rest = self.context.words().get(self.next..).unwrap_or_default();
        self.next = self.context.words().len();
        rest.join(" ")
    }
}

#[cfg(test)]
mod arguments_tests {
    use core::cell::RefCell;

    use pretty_assertions::assert_eq;

    use super::{Failure, FromWord};
    use crate::command::{Channel, CommandContext};
    use crate::host::HostError;
    use crate::targets::Target;
    use crate::testing::MemoryHost;
    use crate::types::{ClientId, PlayerInfo, Team};

    const ADA: ClientId = ClientId::new(2);

    fn host() -> MemoryHost {
        MemoryHost::default().with_players([
            PlayerInfo::new(ADA, "Ada", 1, Team::Red),
            PlayerInfo::new(ClientId::new(3), "Adam", 2, Team::Blue),
            PlayerInfo::new(ClientId::new(4), "Bob", 3, Team::Blue),
        ])
    }

    fn with_words<R>(
        host: &MemoryHost,
        words: &[&str],
        test: impl FnOnce(&CommandContext<'_>) -> R,
    ) -> R {
        let replies = RefCell::new(Vec::new());
        let reply = |text: &str| replies.borrow_mut().push(text.to_owned());
        let context = CommandContext::new(ADA, Channel::Chat, words.to_vec(), host, &reply);
        test(&context)
    }

    #[test]
    fn the_words_after_the_name_are_read_one_by_one() {
        let host = host();

        with_words(
            &host,
            &["!demo", "bob", "5", "2.5", "a", "long", "tail"],
            |context| {
                let mut args = context.args();

                assert_eq!(
                    args.required::<PlayerInfo>().map(|player| player.name),
                    Ok("Bob".to_owned())
                );
                assert_eq!(args.required::<i32>(), Ok(5));
                assert_eq!(args.optional::<f64>(), Ok(Some(2.5)));
                assert_eq!(args.rest(), "a long tail");
                assert_eq!(args.optional::<i32>(), Ok(None));
                assert_eq!(args.required::<i32>(), Err(Failure::Usage));
            },
        );
    }

    #[test]
    fn a_word_that_is_no_number_says_so_or_what_the_command_says() {
        let host = host();

        with_words(&host, &["!demo", "abc"], |context| {
            let failure = context.args().required::<u32>();
            assert_eq!(failure, Err(Failure::invalid("Invalid number: abc.")));

            let failure = context
                .args()
                .required::<u32>()
                .map_err(|failure| failure.saying("Invalid damage value."));
            assert_eq!(failure, Err(Failure::invalid("Invalid damage value.")));
        });
        assert_eq!(
            Failure::Usage.saying("never shown"),
            Failure::Usage,
            "only a word that was not understood is told differently"
        );
    }

    #[test]
    fn an_empty_slot_is_an_invalid_id_and_a_name_that_fits_nobody_or_several_is_reported() {
        let host = host();

        with_words(&host, &["!demo", "40", "nobody", "ad"], |context| {
            let mut args = context.args();

            assert_eq!(
                args.required::<PlayerInfo>(),
                Err(Failure::invalid("Invalid ID."))
            );
            assert_eq!(args.required::<PlayerInfo>(), Err(Failure::Reported));
            assert_eq!(args.required::<Target>(), Err(Failure::Reported));
        });
        assert_eq!(
            host.tells_to(ADA).len(),
            3,
            "nobody is told in one message, the two that fit in two (the count and the list)"
        );
    }

    #[test]
    fn a_text_is_taken_as_it_is_and_a_failed_host_call_is_a_failure() {
        let host = host();

        with_words(&host, &["!demo", "text"], |context| {
            assert_eq!(String::from_word(context, "text"), Ok("text".to_owned()));
        });
        assert_eq!(
            Failure::from(HostError::Database),
            Failure::Host(HostError::Database)
        );
        assert_eq!(
            Failure::Usage.to_string(),
            "a word of the command is missing"
        );
        assert_eq!(Failure::Reported.to_string(), "the caller has been told");
        assert_eq!(Failure::invalid("no").to_string(), "no");
        assert_eq!(
            Failure::Host(HostError::Database).to_string(),
            "the database did not answer"
        );
    }
}

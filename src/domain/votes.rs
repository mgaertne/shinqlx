//! The vote that is running: what was voted so far and how to end it.

use super::EngineUnavailable;
use super::configstring::ConfigstringStore;
use super::derived_events::{CS_VOTE_NO, CS_VOTE_YES};
use super::level::Level;
use super::player_control::{PlayerChange, PlayerControl};
use super::players::Players;

/// The yes and no votes so far, `None` if nobody has voted or the engine does not tell.
///
/// A count that is no number is read as no count, because the engine writes numbers only.
pub(crate) fn count(configstrings: &dyn ConfigstringStore) -> Option<(i32, i32)> {
    let read = |index: u32| {
        let text = configstrings.get(u16::try_from(index).ok()?).ok()?;
        text.parse::<i32>().ok()
    };
    Some((read(CS_VOTE_YES)?, read(CS_VOTE_NO)?))
}

/// Lets every active client vote yes if `pass` is set and no otherwise.
///
/// Returns `false` without a change if no vote runs.
///
/// # Errors
///
/// [`EngineUnavailable`] if the number of clients is not known.
pub(crate) fn force(
    level: &dyn Level,
    players: &dyn Players,
    control: &dyn PlayerControl,
    pass: bool,
) -> Result<bool, EngineUnavailable> {
    if level.vote_time().is_none() {
        return Ok(false);
    }

    for client_id in 0..players.max_clients()? {
        if players
            .client(client_id)
            .is_some_and(|client| client.is_active())
        {
            let _ = control.apply(client_id, PlayerChange::Vote(pass));
        }
    }
    Ok(true)
}

#[cfg(test)]
mod votes_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{count, force};
    use crate::domain::EngineUnavailable;
    use crate::domain::configstring::memory::MemoryConfigstrings;
    use crate::domain::level::memory::MemoryLevel;
    use crate::domain::player_control::PlayerChange;
    use crate::domain::player_control::memory::MemoryPlayerControl;
    use crate::domain::players::memory::MemoryPlayers;
    use crate::domain::players::{CLIENT_ACTIVE, CLIENT_FREE};

    #[rstest]
    #[case("7", "2", Some((7, 2)))]
    #[case("0", "0", Some((0, 0)))]
    #[case("", "2", None)]
    #[case("7", "", None)]
    #[case("x", "2", None)]
    #[case("7", "-", None)]
    fn the_count_is_read_from_the_configstrings(
        #[case] yes: &str,
        #[case] no: &str,
        #[case] expected: Option<(i32, i32)>,
    ) {
        let configstrings = MemoryConfigstrings::default().with(10, yes).with(11, no);

        assert_eq!(count(&configstrings), expected);
    }

    fn players() -> MemoryPlayers {
        MemoryPlayers::default()
            .with_max_clients(4)
            .with_client(0, CLIENT_ACTIVE, "", 1)
            .with_client(1, CLIENT_FREE, "", 2)
            .with_client(2, CLIENT_ACTIVE, "", 3)
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    fn every_active_client_votes_the_same(#[case] pass: bool) {
        let level = MemoryLevel::running().with_vote_time(100);
        let control = MemoryPlayerControl::default()
            .with_player(0)
            .with_player(1)
            .with_player(2);

        let result = force(&level, &players(), &control, pass);

        assert_eq!(result, Ok(true));
        assert_eq!(
            control.applied(),
            vec![(0, PlayerChange::Vote(pass)), (2, PlayerChange::Vote(pass))]
        );
    }

    #[test]
    fn without_a_vote_nobody_votes() {
        let level = MemoryLevel::running();
        let control = MemoryPlayerControl::default().with_player(0);

        let result = force(&level, &players(), &control, true);

        assert_eq!(result, Ok(false));
        assert_eq!(control.applied(), vec![]);
    }

    #[test]
    fn without_the_number_of_clients_the_engine_is_unavailable() {
        let level = MemoryLevel::running().with_vote_time(100);
        let control = MemoryPlayerControl::default();

        let result = force(&level, &MemoryPlayers::default(), &control, true);

        assert_eq!(result, Err(EngineUnavailable));
    }
}

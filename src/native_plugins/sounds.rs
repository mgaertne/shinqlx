//! The sounds that the native plugins play, and the flag with which a player switches them off.
//!
//! The flag is stored under the key that the Python plugin `essentials` used, so both sides read
//! the same value: `1` or no value for a player who hears sounds, `0` for one who does not.

use shinqlx_plugin_api::{Host, HostError};

const FLAG: &str = "essentials:sounds_enabled";

fn flag_key(steam_id: u64) -> String {
    format!("minqlx:players:{steam_id}:flags:{FLAG}")
}

/// Whether the player wants to hear sounds, which they do until they say otherwise.
pub(super) fn enabled(host: &dyn Host, steam_id: u64) -> bool {
    host.get(&flag_key(steam_id))
        .ok()
        .flatten()
        .is_none_or(|value| value != "0")
}

/// Stores whether the player wants to hear sounds.
///
/// # Errors
///
/// [`HostError::Database`] if the database does not answer.
pub(super) fn set_enabled(host: &dyn Host, steam_id: u64, enabled: bool) -> Result<(), HostError> {
    host.set(&flag_key(steam_id), if enabled { "1" } else { "0" })
}

fn is_a_word(path: &str) -> bool {
    !path.is_empty() && !path.contains([';', '"', '\n', '\r'])
}

/// Whether the path names a sound that a command can play: no music, and nothing that would end
/// the console command.
pub(super) fn playable_sound(path: &str) -> bool {
    is_a_word(path) && !path.contains("music/")
}

/// Whether the path names music that a command can play.
pub(super) fn playable_music(path: &str) -> bool {
    is_a_word(path) && !path.contains("sound/")
}

#[cfg(test)]
mod sounds_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::testing::MemoryHost;

    use super::{enabled, playable_music, playable_sound, set_enabled};

    const STEAM_ID: u64 = 76_561_198_000_000_002;
    const KEY: &str = "minqlx:players:76561198000000002:flags:essentials:sounds_enabled";

    #[test]
    fn a_player_hears_sounds_until_they_switch_them_off() {
        let host = MemoryHost::default();
        assert!(enabled(&host, STEAM_ID));

        assert_eq!(set_enabled(&host, STEAM_ID, false), Ok(()));
        assert_eq!(host.text(KEY), Some("0".to_owned()));
        assert!(!enabled(&host, STEAM_ID));

        assert_eq!(set_enabled(&host, STEAM_ID, true), Ok(()));
        assert_eq!(host.text(KEY), Some("1".to_owned()));
        assert!(enabled(&host, STEAM_ID));
    }

    #[test]
    fn a_database_that_is_down_leaves_the_sounds_on() {
        let host = MemoryHost::default().with_database_down();

        assert!(enabled(&host, STEAM_ID));
        assert!(set_enabled(&host, STEAM_ID, false).is_err());
    }

    #[rstest]
    #[case("sound/vo/crash_new/37b_07_alt.wav", true)]
    #[case("", false)]
    #[case("music/track.ogg", false)]
    #[case("a;quit", false)]
    #[case("a\"b", false)]
    #[case("a\nb", false)]
    fn sounds_are_playable_unless_they_are_music_or_break_the_command(
        #[case] path: &str,
        #[case] expected: bool,
    ) {
        assert_eq!(playable_sound(path), expected);
    }

    #[rstest]
    #[case("music/track.ogg", true)]
    #[case("", false)]
    #[case("sound/a.wav", false)]
    #[case("a;quit", false)]
    fn music_is_playable_unless_it_is_a_sound_or_breaks_the_command(
        #[case] path: &str,
        #[case] expected: bool,
    ) {
        assert_eq!(playable_music(path), expected);
    }
}

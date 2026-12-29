//! What a plugin does with cvars over and over: create one unless it is there, and read one with a
//! fallback.
//!
//! ```
//! use shinqlx_plugin_api::testing::MemoryHost;
//! use shinqlx_plugin_api::{CvarsExt, Host};
//!
//! let host = MemoryHost::default().with_cvar("qlx_greetingDelay", "30");
//!
//! assert_eq!(host.set_cvar_once("qlx_greetingDelay", "10"), Ok(false));
//! assert_eq!(host.set_cvar_once("qlx_greeting", "hello"), Ok(true));
//! assert_eq!(host.cvar_or("qlx_greetingDelay", 5_u32), 30);
//! assert_eq!(host.cvar_or("qlx_greeting", "".to_owned()), "hello");
//! ```

use core::str::FromStr;

use crate::host::{Host, HostError};
use crate::types::CvarFlags;

/// The comfort functions of the cvars, for every [`Host`].
pub trait CvarsExt: Host {
    /// Sets the cvar to the value unless it exists already, `true` if it was created.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn set_cvar_once(&self, name: &str, value: &str) -> Result<bool, HostError> {
        if self.cvar(name)?.is_some() {
            return Ok(false);
        }
        self.set_cvar(name, value)?;
        Ok(true)
    }

    /// Creates the cvar with the value and the limits unless it exists already, `true` if it was
    /// created. An existing cvar gets no limits.
    ///
    /// # Errors
    ///
    /// [`HostError::EngineUnavailable`] if the engine is not there.
    fn create_limited_cvar_once(
        &self,
        name: &str,
        value: &str,
        minimum: &str,
        maximum: &str,
        flags: CvarFlags,
    ) -> Result<bool, HostError> {
        if self.cvar(name)?.is_some() {
            return Ok(false);
        }
        self.create_limited_cvar(name, value, minimum, maximum, flags)
    }

    /// The value of the cvar as a `T`, a `String` or a number for example, or `default` if there is
    /// no such cvar, it is empty, it does not parse or the engine is not there. A value that does
    /// not parse as it is gets parsed again without the blanks around it.
    #[must_use]
    fn cvar_or<T: FromStr>(&self, name: &str, default: T) -> T {
        self.cvar(name)
            .ok()
            .flatten()
            .filter(|value| !value.is_empty())
            .and_then(|value| value.parse().ok().or_else(|| value.trim().parse().ok()))
            .unwrap_or(default)
    }
}

impl<H: Host + ?Sized> CvarsExt for H {}

#[cfg(test)]
mod cvars_tests {
    use pretty_assertions::assert_eq;

    use super::CvarsExt;
    use crate::host::Host;
    use crate::testing::MemoryHost;
    use crate::types::CvarFlags;

    #[test]
    fn a_cvar_is_created_only_when_it_is_missing() {
        let host = MemoryHost::default().with_cvar("sample_there", "7");

        assert_eq!(host.set_cvar_once("sample_there", "1"), Ok(false));
        assert_eq!(host.set_cvar_once("sample_new", "2"), Ok(true));

        assert_eq!(host.cvar("sample_there"), Ok(Some("7".to_owned())));
        assert_eq!(host.cvar("sample_new"), Ok(Some("2".to_owned())));
    }

    #[test]
    fn a_text_falls_back_to_the_default_without_a_cvar_or_with_an_empty_one() {
        let host = MemoryHost::default()
            .with_cvar("sample_set", "value")
            .with_cvar("sample_empty", "");

        assert_eq!(host.cvar_or("sample_set", "other".to_owned()), "value");
        assert_eq!(host.cvar_or("sample_empty", "other".to_owned()), "other");
        assert_eq!(host.cvar_or("sample_missing", "other".to_owned()), "other");
    }

    #[test]
    fn a_number_falls_back_to_the_default_without_a_cvar_or_a_number() {
        let host = MemoryHost::default()
            .with_cvar("sample_int", " 12 ")
            .with_cvar("sample_float", "0.25")
            .with_cvar("sample_word", "many");

        assert_eq!(host.cvar_or("sample_int", 3_i64), 12);
        assert_eq!(host.cvar_or("sample_float", 1.0_f64), 0.25);
        assert_eq!(host.cvar_or("sample_word", 3_i64), 3);
        assert_eq!(host.cvar_or("sample_missing", 3_i64), 3);
    }

    #[test]
    fn a_limited_cvar_is_created_only_when_it_is_missing_and_gets_its_flags() {
        let host = MemoryHost::default().with_cvar("sample_there", "7");

        assert_eq!(
            host.create_limited_cvar_once("sample_there", "1", "0", "5", CvarFlags::ARCHIVE),
            Ok(false)
        );
        assert_eq!(
            host.create_limited_cvar_once("sample_new", "2", "0", "5", CvarFlags::ARCHIVE),
            Ok(true)
        );

        assert_eq!(host.cvar_limits_of("sample_there"), None);
        assert_eq!(
            host.cvar_limits_of("sample_new"),
            Some(("0".to_owned(), "5".to_owned()))
        );
        assert_eq!(host.cvar_flags_of("sample_new"), Some(CvarFlags::ARCHIVE));
    }

    #[test]
    fn the_helpers_work_on_a_host_behind_a_reference() {
        let host = MemoryHost::default().with_cvar("sample_int", "4");
        let dynamic: &dyn Host = &host;

        assert_eq!(dynamic.cvar_or("sample_int", 0_i32), 4);
        assert_eq!(dynamic.set_cvar_once("sample_int", "9"), Ok(false));
    }
}

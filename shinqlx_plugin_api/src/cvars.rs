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

/// What the host answers for a cvar, to make a value of: the text, or nothing if the cvar is
/// missing or the engine is not there.
///
/// A type of a plugin reads its settings from a cvar by implementing `From<Cvar>` and is read with
/// [`CvarsExt::cvar_as`]. `String`, the numbers and every type that has a `FromStr` can be read as
/// an `Option` and with a default through [`CvarsExt::cvar_or`], and `bool` is a switch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cvar {
    value: Option<String>,
}

impl Cvar {
    /// A cvar with the value, `None` for one that is missing.
    #[must_use]
    pub fn new(value: Option<String>) -> Self {
        Self { value }
    }

    /// The text of the cvar, `None` if it is missing or empty.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        self.value.as_deref().filter(|value| !value.is_empty())
    }

    /// The value as a `T`, `None` if the cvar is missing, empty or does not parse. A value that
    /// does not parse as it is gets parsed again without the blanks around it.
    #[must_use]
    pub fn parse<T: FromStr>(&self) -> Option<T> {
        let text = self.text()?;
        text.parse().ok().or_else(|| text.trim().parse().ok())
    }
}

impl<T: FromStr> From<Cvar> for Option<T> {
    fn from(cvar: Cvar) -> Self {
        cvar.parse()
    }
}

impl From<Cvar> for bool {
    /// `true` for `true` and for a number that is not `0`, `false` for the rest.
    fn from(cvar: Cvar) -> Self {
        cvar.text().is_some_and(|text| {
            text == "true" || text.trim().parse::<i64>().is_ok_and(|number| number != 0)
        })
    }
}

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

    /// The cvar as the type makes of it, a type of the plugin that implements `From<Cvar>` for
    /// example. A cvar that is missing, or a host that has no engine, gives a [`Cvar`] without a
    /// value.
    #[must_use]
    fn cvar_as<T: From<Cvar>>(&self, name: &str) -> T {
        T::from(Cvar::new(self.cvar(name).ok().flatten()))
    }

    /// The value of the cvar as a `T`, a `String` or a number for example, or `default` if there is
    /// no such cvar, it is empty, it does not parse or the engine is not there. A value that does
    /// not parse as it is gets parsed again without the blanks around it.
    #[must_use]
    fn cvar_or<T>(&self, name: &str, default: T) -> T
    where
        Option<T>: From<Cvar>,
    {
        self.cvar_as::<Option<T>>(name).unwrap_or(default)
    }
}

impl<H: Host + ?Sized> CvarsExt for H {}

#[cfg(test)]
mod cvars_tests {
    use pretty_assertions::assert_eq;

    use super::{Cvar, CvarsExt};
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
    fn a_switch_is_on_for_true_and_for_a_number_that_is_not_zero() {
        let host = MemoryHost::default()
            .with_cvar("sample_true", "true")
            .with_cvar("sample_one", " 1 ")
            .with_cvar("sample_zero", "0")
            .with_cvar("sample_word", "yes")
            .with_cvar("sample_empty", "");

        assert!(host.cvar_as::<bool>("sample_true"));
        assert!(host.cvar_as::<bool>("sample_one"));
        assert!(!host.cvar_as::<bool>("sample_zero"));
        assert!(!host.cvar_as::<bool>("sample_word"));
        assert!(!host.cvar_as::<bool>("sample_empty"));
        assert!(!host.cvar_as::<bool>("sample_missing"));
    }

    #[test]
    fn a_type_of_the_plugin_is_made_from_the_cvar() {
        #[derive(Debug, PartialEq)]
        enum Mode {
            Quiet,
            Loud,
        }

        impl From<Cvar> for Mode {
            fn from(cvar: Cvar) -> Self {
                match cvar.text() {
                    Some("loud") => Self::Loud,
                    _ => Self::Quiet,
                }
            }
        }

        let host = MemoryHost::default().with_cvar("sample_mode", "loud");

        assert_eq!(host.cvar_as::<Mode>("sample_mode"), Mode::Loud);
        assert_eq!(host.cvar_as::<Mode>("sample_missing"), Mode::Quiet);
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

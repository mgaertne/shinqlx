//! The cvars that the native plugins create and read.

use core::str::FromStr;

use shinqlx_plugin_api::Host;

/// Creates the cvar with the value unless it exists already.
pub(super) fn create(host: &dyn Host, name: &str, default: &str) {
    if matches!(host.cvar(name), Ok(None)) {
        let _ = host.set_cvar(name, default);
    }
}

/// The text of the cvar, or `default` if there is no such cvar or it is empty.
pub(super) fn text(host: &dyn Host, name: &str, default: &str) -> String {
    host.cvar(name)
        .ok()
        .flatten()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| default.to_owned())
}

/// The value of the cvar as a number, or `default` if there is no such cvar or it is no number.
pub(super) fn number<T: FromStr>(host: &dyn Host, name: &str, default: T) -> T {
    host.cvar(name)
        .ok()
        .flatten()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(default)
}

#[cfg(test)]
mod cvars_tests {
    use pretty_assertions::assert_eq;
    use shinqlx_plugin_api::Host;
    use shinqlx_plugin_api::testing::MemoryHost;

    use super::{create, number, text};

    #[test]
    fn a_cvar_is_created_only_when_it_is_missing() {
        let host = MemoryHost::default().with_cvar("sample_there", "7");

        create(&host, "sample_there", "1");
        create(&host, "sample_new", "2");

        assert_eq!(host.cvar("sample_there"), Ok(Some("7".to_owned())));
        assert_eq!(host.cvar("sample_new"), Ok(Some("2".to_owned())));
    }

    #[test]
    fn a_text_falls_back_to_the_default_without_a_cvar_or_with_an_empty_one() {
        let host = MemoryHost::default()
            .with_cvar("sample_set", "value")
            .with_cvar("sample_empty", "");

        assert_eq!(text(&host, "sample_set", "other"), "value");
        assert_eq!(text(&host, "sample_empty", "other"), "other");
        assert_eq!(text(&host, "sample_missing", "other"), "other");
    }

    #[test]
    fn a_number_falls_back_to_the_default_without_a_cvar_or_a_number() {
        let host = MemoryHost::default()
            .with_cvar("sample_int", " 12 ")
            .with_cvar("sample_float", "0.25")
            .with_cvar("sample_word", "many");

        assert_eq!(number(&host, "sample_int", 3_i64), 12);
        assert_eq!(number(&host, "sample_float", 1.0_f64), 0.25);
        assert_eq!(number(&host, "sample_word", 3_i64), 3);
        assert_eq!(number(&host, "sample_missing", 3_i64), 3);
    }
}

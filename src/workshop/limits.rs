//! Limits of the engine that many workshop items run into, and the warnings for them.
//!
//! Measured on a test server with the engine alone: the names and checksums of all `.pk3` files go into an info string
//! of 8192 characters; when it overflows, the engine drops `sv_paks` from it and clients no longer get the checksums.
//! The engine also keeps its workshop items in a table of 256 slots.

/// The length of an info string.
const INFO_STRING_LIMIT: usize = 8192;
/// What the system info holds besides `sv_paks` and `sv_pakNames`: the other keys and the separators.
const INFO_STRING_BASE: usize = 300;
const WARN_PERCENT: usize = 80;
const CRITICAL_PERCENT: usize = 95;

/// The slots of the engine's table of mounted workshop items.
const SLOTS: usize = 256;
const SLOTS_WARN: usize = 240;
/// The last slot stays free, so the engine never has to deal with a full table.
const SLOTS_REFUSE: usize = SLOTS - 1;

/// How serious a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Severity {
    Warning,
    Critical,
}

/// A limit that is close or reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Finding {
    pub(crate) severity: Severity,
    pub(crate) message: String,
}

/// The finding for the info string that carries the checksums and names of all archives, from the values of the cvars
/// `sv_paks` and `sv_pakNames`; `None` while there is room.
pub(crate) fn info_string(paks: &str, pak_names: &str) -> Option<Finding> {
    let used = paks.len() + pak_names.len() + INFO_STRING_BASE;
    let percent = used * 100 / INFO_STRING_LIMIT;
    if percent >= 100 {
        Some(Finding {
            severity: Severity::Critical,
            message: format!(
                "The archives would fill {percent}% ({used} of {INFO_STRING_LIMIT} characters) of the info string of \
                the engine, which has overflowed: it dropped sv_paks, so players can no longer download or check the \
                workshop items. Take items out of the list or mount them only when a map needs them."
            ),
        })
    } else if percent >= CRITICAL_PERCENT {
        Some(Finding {
            severity: Severity::Critical,
            message: format!(
                "The archives fill {percent}% ({used} of {INFO_STRING_LIMIT} characters) of the info string of the \
                engine. When it overflows, the engine drops sv_paks from it and players can no longer download or \
                check the workshop items. Take items out of the list or mount them only when a map needs them."
            ),
        })
    } else if percent >= WARN_PERCENT {
        Some(Finding {
            severity: Severity::Warning,
            message: format!(
                "The archives fill {percent}% ({used} of {INFO_STRING_LIMIT} characters) of the info string of the \
                engine. With a few more items it overflows."
            ),
        })
    } else {
        None
    }
}

/// The finding for the table of mounted items; `None` while there is room.
pub(crate) fn slots(mounted: usize) -> Option<Finding> {
    if mounted >= SLOTS_REFUSE {
        Some(Finding {
            severity: Severity::Critical,
            message: format!(
                "{mounted} of the {SLOTS} slots for workshop items are used. The engine cannot mount more."
            ),
        })
    } else if mounted >= SLOTS_WARN {
        Some(Finding {
            severity: Severity::Warning,
            message: format!(
                "{mounted} of the {SLOTS} slots for workshop items are used. The engine cannot mount more than {SLOTS}."
            ),
        })
    } else {
        None
    }
}

/// Whether the table has no room for another item.
pub(crate) fn slots_are_full(mounted: usize) -> bool {
    mounted >= SLOTS_REFUSE
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    fn text_of(length: usize) -> String {
        "x".repeat(length)
    }

    #[rstest]
    #[case(0, 0, None)]
    #[case(3000, 2900, None)]
    #[case(3300, 3000, Some(Severity::Warning))]
    #[case(3354, 2992, Some(Severity::Warning))]
    #[case(3900, 3700, Some(Severity::Critical))]
    #[case(5000, 4000, Some(Severity::Critical))]
    fn the_info_string_is_judged_by_the_length_of_both_cvars(
        #[case] paks: usize,
        #[case] pak_names: usize,
        #[case] severity: Option<Severity>,
    ) {
        let finding = info_string(&text_of(paks), &text_of(pak_names));

        assert_eq!(finding.map(|finding| finding.severity), severity);
    }

    #[test]
    fn the_stock_of_the_measurement_is_critical_just_before_the_engine_overflows() {
        // 355 archives: 7697 characters of values worked, 380 archives did not.
        let finding = info_string(&text_of(3900), &text_of(3797)).expect("a finding");

        assert_eq!(finding.severity, Severity::Critical);
        assert!(finding.message.contains("97%"), "{}", finding.message);
    }

    #[test]
    fn an_info_string_that_has_overflowed_is_reported_as_such() {
        let finding = info_string(&text_of(6000), &text_of(5000)).expect("a finding");

        assert_eq!(finding.severity, Severity::Critical);
        assert!(
            finding.message.contains("has overflowed"),
            "{}",
            finding.message
        );
    }

    #[test]
    fn a_warning_names_the_fill_level_and_the_limit() {
        let finding = info_string(&text_of(3300), &text_of(3000)).expect("a finding");

        assert!(finding.message.contains("8192"), "{}", finding.message);
        assert!(finding.message.contains('%'), "{}", finding.message);
    }

    #[rstest]
    #[case(0, None)]
    #[case(239, None)]
    #[case(240, Some(Severity::Warning))]
    #[case(254, Some(Severity::Warning))]
    #[case(255, Some(Severity::Critical))]
    #[case(256, Some(Severity::Critical))]
    fn the_table_warns_when_it_is_nearly_full(
        #[case] mounted: usize,
        #[case] severity: Option<Severity>,
    ) {
        assert_eq!(slots(mounted).map(|finding| finding.severity), severity);
    }

    #[rstest]
    #[case(254, false)]
    #[case(255, true)]
    #[case(256, true)]
    fn another_item_is_refused_when_one_slot_is_left(#[case] mounted: usize, #[case] full: bool) {
        assert_eq!(slots_are_full(mounted), full);
    }
}

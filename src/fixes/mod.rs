#[cfg(all(target_os = "linux", feature = "clientkick-fix"))]
use core::fmt;
#[cfg(all(target_os = "linux", feature = "clientkick-fix"))]
use std::io;

#[cfg(target_os = "linux")]
use crate::engine::modules::CodeSegment;

#[cfg(any(all(target_os = "linux", feature = "botlib-route-fix"), test))]
pub(crate) mod botlib_route_fix;
#[cfg(all(target_os = "linux", feature = "clientkick-fix"))]
pub(crate) mod clientkick_fix;
#[cfg(unix)]
pub(crate) mod crash_guard;
#[cfg(any(all(target_os = "linux", feature = "steam-query-limit"), test))]
pub(crate) mod query_rate_limiter;
#[cfg(all(target_os = "linux", feature = "race-hooks"))]
pub(crate) mod race_touch;
pub(crate) mod reliable_guard;
pub(crate) mod scoreboard_trim;
#[cfg(any(all(target_os = "linux", feature = "fps-patch"), test))]
pub(crate) mod sv_fps_patch;
#[cfg(feature = "zmq-rcon-fix")]
pub(crate) mod zmq_rcon;

/// What an instruction with a 32-bit displacement relative to its end refers to.
///
/// # Safety
///
/// `code + disp_offset` must be readable for four bytes.
#[cfg(any(
    all(
        target_os = "linux",
        any(feature = "zmq-rcon-fix", feature = "botlib-route-fix")
    ),
    test
))]
unsafe fn relative_target(
    code: *const u8,
    disp_offset: usize,
    instruction_end: usize,
) -> *const u8 {
    // SAFETY: guaranteed by the caller.
    let displacement = unsafe { code.add(disp_offset).cast::<i32>().read_unaligned() };
    let displacement = isize::try_from(displacement).unwrap_or_default();
    code.wrapping_add(instruction_end)
        .wrapping_offset(displacement)
}

/// Looks up what the fixes need in the code of the engine.
#[cfg(target_os = "linux")]
pub(crate) fn engine_functions_found(maps: &[CodeSegment]) {
    #[cfg(feature = "zmq-rcon-fix")]
    zmq_rcon::register_socket_of(maps);
    #[cfg(feature = "botlib-route-fix")]
    botlib_route_fix::install(maps);
    #[cfg(not(any(feature = "zmq-rcon-fix", feature = "botlib-route-fix")))]
    let _ = maps;
}

/// Patches the game module once its hooks are in place.
pub(crate) fn game_module_hooked(callvote_command: Option<usize>) {
    #[cfg(all(target_os = "linux", feature = "clientkick-fix"))]
    if let Some(address) = callvote_command {
        clientkick_fix::patch_callvote_command(address);
    }
    #[cfg(not(all(target_os = "linux", feature = "clientkick-fix")))]
    let _ = callvote_command;
}

/// Why a patch was not applied.
#[cfg(all(target_os = "linux", feature = "clientkick-fix"))]
#[derive(Debug)]
pub(crate) enum PatchError {
    /// The memory protection could not be changed.
    Protect(io::Error),
    /// The target is not inside a segment of a loaded module, so the protection to restore is unknown.
    NotInModule,
    /// The mask is empty.
    EmptyMask,
    /// Original bytes, patch and mask differ in length.
    LengthMismatch,
    /// The code at the target is neither the expected original nor the patched code.
    UnexpectedCode,
}

#[cfg(all(target_os = "linux", feature = "clientkick-fix"))]
impl fmt::Display for PatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Protect(err) => write!(f, "the memory protection could not be changed: {err}"),
            Self::NotInModule => write!(f, "the target is not inside a loaded module"),
            Self::EmptyMask => write!(f, "the mask is empty"),
            Self::LengthMismatch => write!(f, "original bytes, patch and mask differ in length"),
            Self::UnexpectedCode => write!(f, "the code at the target is not the expected one"),
        }
    }
}

/// What a successful patch run did to the code.
#[cfg(all(target_os = "linux", feature = "clientkick-fix"))]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PatchOutcome {
    Applied,
    AlreadyApplied,
}

#[cfg(test)]
mod fixes_tests {
    use super::game_module_hooked;

    #[test]
    fn a_game_module_without_callvote_command_is_left_alone() {
        game_module_hooked(None);
    }

    #[cfg(all(target_os = "linux", feature = "clientkick-fix"))]
    #[test]
    fn patch_errors_tell_what_went_wrong() {
        use super::PatchError;

        assert_eq!(
            PatchError::NotInModule.to_string(),
            "the target is not inside a loaded module"
        );
        assert_eq!(PatchError::EmptyMask.to_string(), "the mask is empty");
        assert_eq!(
            PatchError::LengthMismatch.to_string(),
            "original bytes, patch and mask differ in length"
        );
        assert_eq!(
            PatchError::UnexpectedCode.to_string(),
            "the code at the target is not the expected one"
        );
        assert!(
            PatchError::Protect(std::io::Error::from_raw_os_error(libc::EACCES))
                .to_string()
                .starts_with("the memory protection could not be changed")
        );
    }
}

use core::fmt::Debug;
use core::hint::cold_path;

use log::error;

pub use crate::domain::scripting::PythonInitializationError;
use crate::engine::patterns::QuakeLiveFunction;

/// Why a lookup or call into the running engine failed. Plugins see these as Python exceptions.
#[derive(Debug, PartialEq, Eq)]
pub enum QuakeLiveEngineError {
    NullPointerPassed,
    EntityNotFound,
    EntitiesNotInitialized,
    InvalidId(i32),
    ClientNotFound,
    MainEngineNotInitialized,
    Unavailable(InitError),
}

impl From<InitError> for QuakeLiveEngineError {
    fn from(error: InitError) -> Self {
        Self::Unavailable(error)
    }
}

/// Why the engine, the game module or the scripting could not be set up. These end the server start.
#[derive(Debug, PartialEq, Eq)]
pub enum InitError {
    ProcessNotFound(String),
    #[cfg(target_os = "linux")]
    NoMemoryMappingInformationFound(String),
    StaticFunctionNotFound(QuakeLiveFunction),
    PythonInitializationFailed(PythonInitializationError),
    DetourCouldNotBeCreated(QuakeLiveFunction),
    DetourCouldNotBeEnabled(QuakeLiveFunction),
    StaticDetourNotFound(QuakeLiveFunction),
    VmFunctionNotFound(QuakeLiveFunction),
    MainEngineNotInitialized,
}

impl InitError {
    /// Logs why a detour could not be created and turns the cause into the error for `function`.
    pub(crate) fn detour_not_created<E: Debug>(
        function: impl Into<QuakeLiveFunction>,
    ) -> impl FnOnce(E) -> Self {
        let function = function.into();
        move |cause| {
            cold_path();
            error!(target: "shinqlx", func = "hook"; "creating the detour of {function:?} failed: {cause:?}");
            Self::DetourCouldNotBeCreated(function)
        }
    }

    /// Logs why a detour could not be enabled and turns the cause into the error for `function`.
    pub(crate) fn detour_not_enabled<E: Debug>(
        function: impl Into<QuakeLiveFunction>,
    ) -> impl FnOnce(E) -> Self {
        let function = function.into();
        move |cause| {
            cold_path();
            error!(target: "shinqlx", func = "hook"; "enabling the detour of {function:?} failed: {cause:?}");
            Self::DetourCouldNotBeEnabled(function)
        }
    }
}

#[cfg(test)]
mod error_tests {
    use pretty_assertions::assert_eq;

    use super::InitError;
    use crate::engine::patterns::{EngineFunction, GameFunction};

    #[test]
    fn a_detour_that_cannot_be_created_names_the_function() {
        let result: Result<(), _> = Err("not executable")
            .map_err(InitError::detour_not_created(EngineFunction::Com_Printf));

        assert_eq!(
            result,
            Err(InitError::DetourCouldNotBeCreated(
                EngineFunction::Com_Printf.into()
            ))
        );
    }

    #[test]
    fn a_detour_that_cannot_be_enabled_names_the_function() {
        let result: Result<(), _> =
            Err("already patched").map_err(InitError::detour_not_enabled(GameFunction::Touch_Item));

        assert_eq!(
            result,
            Err(InitError::DetourCouldNotBeEnabled(
                GameFunction::Touch_Item.into()
            ))
        );
    }
}

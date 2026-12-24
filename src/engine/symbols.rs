use core::fmt::Display;
use core::hint::cold_path;
use core::{mem, ptr};

use log::{debug, error};
#[cfg(target_os = "linux")]
use {crate::engine::modules::CodeSegment, crate::engine::patterns};

use crate::engine::InitError;
use crate::engine::patterns::{FunctionPattern, QuakeLiveSymbol};

#[cfg(target_os = "linux")]
/// # Safety
/// `address` must be the address of a function with the signature `FuncType`.
pub(super) unsafe fn function_at<FuncType: Copy>(address: usize) -> FuncType {
    const { assert!(size_of::<FuncType>() == size_of::<*const ()>()) };
    let function_pointer = ptr::with_exposed_provenance::<()>(address);
    // SAFETY: the pointer is a function address with the signature of FuncType.
    unsafe { mem::transmute_copy::<*const (), FuncType>(&function_pointer) }
}

pub(super) fn try_find_static_function<FuncType: Copy>(
    maps: &[CodeSegment],
    func: impl FunctionPattern + QuakeLiveSymbol + Display,
) -> Result<FuncType, InitError> {
    patterns::pattern_search_module(maps, func).map_or_else(
        |err| {
            cold_path();
            error!(target: "shinqlx", func = "try_find_static_function"; "Function {} not found: {}", func, err);
            Err(err.for_function(func))
        },
        |result| {
            debug!(target: "shinqlx", func = "try_find_static_function"; "{}: {:#X}", func, result);
            // SAFETY: the address was found in the engine and has the signature of the function type.
            Ok(unsafe { function_at::<FuncType>(result) })
        },
    )
}

#[cfg(all(test, target_os = "linux"))]
mod symbols_tests {
    use pretty_assertions::assert_eq;

    use super::{function_at, try_find_static_function};
    use crate::engine::InitError;
    use crate::engine::modules::CodeSegment;
    use crate::engine::patterns::EngineFunction;

    const CMD_ARGC_BYTES: [u8; 7] = [0x8b, 0x05, 0x01, 0x02, 0x03, 0x04, 0xc3];

    extern "C" fn answer() -> i32 {
        42
    }

    fn segment_of(bytes: &[u8]) -> CodeSegment {
        CodeSegment {
            start: bytes.as_ptr() as usize,
            len: bytes.len(),
        }
    }

    #[test]
    fn a_function_address_becomes_a_callable_function() {
        let address = answer as extern "C" fn() -> i32 as usize;

        // SAFETY: the address is that of a function with exactly this signature.
        let function = unsafe { function_at::<extern "C" fn() -> i32>(address) };

        assert_eq!(function(), 42);
    }

    #[test]
    fn a_function_is_found_at_the_address_of_its_pattern() {
        let mut code = vec![0x90_u8; 16];
        code[5..12].copy_from_slice(&CMD_ARGC_BYTES);
        let segments = [segment_of(&code)];

        let found =
            try_find_static_function::<usize>(&segments, EngineFunction::Cmd_Argc).expect("found");

        assert_eq!(found, code.as_ptr() as usize + 5);
    }

    #[test]
    fn a_function_missing_from_the_segments_is_reported_by_name() {
        let code = vec![0x90_u8; 16];
        let segments = [segment_of(&code)];

        let result = try_find_static_function::<usize>(&segments, EngineFunction::Cmd_Argc);

        assert!(matches!(result, Err(InitError::StaticFunctionNotFound(_))));
    }

    #[test]
    fn without_segments_no_function_is_found() {
        let result = try_find_static_function::<usize>(&[], EngineFunction::Cmd_Argc);

        assert!(matches!(result, Err(InitError::StaticFunctionNotFound(_))));
    }
}

use core::{fmt::Display, hint::cold_path, mem, ptr};

use log::{debug, error};
#[cfg(target_os = "linux")]
use {crate::engine::modules::CodeSegment, crate::engine::patterns};

use crate::engine::{
    InitError,
    patterns::{FunctionPattern, QuakeLiveSymbol},
};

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

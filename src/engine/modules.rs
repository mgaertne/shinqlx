//! The modules loaded into the process and their executable code, as the dynamic loader lists them.

use std::path::PathBuf;

#[cfg(target_os = "linux")]
use {
    core::{
        ffi::{CStr, c_int, c_void},
        slice,
    },
    std::{env, path::Path},
};

/// A range of executable memory of a loaded module.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct CodeSegment {
    pub(crate) start: usize,
    pub(crate) len: usize,
}

/// A module of the process, with the path it was loaded from and its executable segments.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct LoadedModule {
    pub(crate) path: PathBuf,
    pub(crate) segments: Vec<CodeSegment>,
}

#[cfg(target_os = "linux")]
struct Search<'a> {
    file_name: &'a str,
    visited: usize,
    found: Option<LoadedModule>,
}

/// Finds the module whose file has the given name: the program itself or a shared object.
///
/// The loader lists the program first and without a name, so its path comes from the system.
#[cfg(target_os = "linux")]
pub(crate) fn find_module(file_name: &str) -> Option<LoadedModule> {
    // Miri has no `dl_iterate_phdr`, and there is no engine to find under it.
    if cfg!(miri) {
        return None;
    }
    let mut search = Search {
        file_name,
        visited: 0,
        found: None,
    };
    // SAFETY: `visit` only reads what the loader passes and the `Search` behind `data` outlives the call.
    unsafe { libc::dl_iterate_phdr(Some(visit), (&raw mut search).cast::<c_void>()) };
    search.found
}

/// # Safety
///
/// `info` must be the description of a loaded object as `dl_iterate_phdr` passes it, `data` the
/// `Search` that `find_module` handed over.
#[cfg(target_os = "linux")]
unsafe extern "C" fn visit(
    info: *mut libc::dl_phdr_info,
    _size: libc::size_t,
    data: *mut c_void,
) -> c_int {
    // SAFETY: `data` is the `Search` of `find_module`, which nothing else uses during the call.
    let search = unsafe { &mut *data.cast::<Search<'_>>() };
    // SAFETY: the loader passes a valid description for the duration of the call.
    let info = unsafe { &*info };
    let is_program = search.visited == 0;
    search.visited += 1;

    let path = if is_program {
        env::current_exe().ok()
    } else if info.dlpi_name.is_null() {
        None
    } else {
        // SAFETY: the name of a loaded object is a NUL-terminated string.
        let name = unsafe { CStr::from_ptr(info.dlpi_name) };
        Some(Path::new(&*name.to_string_lossy()).to_path_buf())
    };
    let Some(path) = path.filter(|path| {
        path.file_name()
            .is_some_and(|name| name.to_string_lossy() == search.file_name)
    }) else {
        return 0;
    };

    // SAFETY: `info` is the description of a loaded object.
    let segments = unsafe { load_segments(info) }
        .filter(|(_, _, flags)| flags & libc::PF_R != 0 && flags & libc::PF_X != 0)
        .map(|(start, len, _)| CodeSegment { start, len })
        .collect();
    search.found = Some(LoadedModule { path, segments });
    1
}

/// The loadable segments of an object as start, length and `PF_*` flags.
///
/// # Safety
///
/// `info` must be the description of a loaded object as `dl_iterate_phdr` passes it.
#[cfg(target_os = "linux")]
unsafe fn load_segments(
    info: &libc::dl_phdr_info,
) -> impl Iterator<Item = (usize, usize, u32)> + '_ {
    let headers = if info.dlpi_phdr.is_null() {
        &[]
    } else {
        // SAFETY: the loader lists `dlpi_phnum` program headers at `dlpi_phdr`.
        unsafe { slice::from_raw_parts(info.dlpi_phdr, usize::from(info.dlpi_phnum)) }
    };
    headers
        .iter()
        .filter(|header| header.p_type == libc::PT_LOAD)
        .map(|header| {
            (
                info.dlpi_addr as usize + header.p_vaddr as usize,
                header.p_memsz as usize,
                header.p_flags,
            )
        })
}

#[cfg(any(all(target_os = "linux", feature = "clientkick-fix"), test))]
struct Query {
    start: usize,
    end: usize,
    found: Option<c_int>,
}

/// The memory protection (`PROT_*`) the loader gave to the segment that holds the whole range
/// `start..start + len`, or `None` if no loaded module has one.
///
/// This is the protection of the file as mapped. It is meant for code, which nothing changes
/// afterwards; data that the loader protects later (relocation read-only) is reported as writable.
#[cfg(any(all(target_os = "linux", feature = "clientkick-fix"), test))]
pub(crate) fn segment_protection(start: usize, len: usize) -> Option<c_int> {
    let mut query = Query {
        start,
        end: start.checked_add(len)?,
        found: None,
    };
    // SAFETY: `visit_protection` only reads what the loader passes and the `Query` outlives the call.
    unsafe { libc::dl_iterate_phdr(Some(visit_protection), (&raw mut query).cast::<c_void>()) };
    query.found
}

/// # Safety
///
/// `info` must be the description of a loaded object as `dl_iterate_phdr` passes it, `data` the
/// `Query` that `segment_protection` handed over.
#[cfg(any(all(target_os = "linux", feature = "clientkick-fix"), test))]
unsafe extern "C" fn visit_protection(
    info: *mut libc::dl_phdr_info,
    _size: libc::size_t,
    data: *mut c_void,
) -> c_int {
    // SAFETY: `data` is the `Query` of `segment_protection`, which nothing else uses during the call.
    let query = unsafe { &mut *data.cast::<Query>() };
    // SAFETY: the loader passes a valid description for the duration of the call.
    let info = unsafe { &*info };
    // SAFETY: `info` is the description of a loaded object.
    let holder = unsafe { load_segments(info) }
        .find(|(start, len, _)| *start <= query.start && query.end <= start + len);
    let Some((_, _, flags)) = holder else {
        return 0;
    };
    query.found = Some(
        [
            (libc::PF_R, libc::PROT_READ),
            (libc::PF_W, libc::PROT_WRITE),
            (libc::PF_X, libc::PROT_EXEC),
        ]
        .into_iter()
        .filter(|(flag, _)| flags & flag != 0)
        .fold(libc::PROT_NONE, |protection, (_, prot)| protection | prot),
    );
    1
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use core::sync::atomic::AtomicUsize;
    use std::env;

    use pretty_assertions::assert_eq;

    use super::{find_module, segment_protection};

    fn code_marker() {}

    #[test]
    #[cfg_attr(miri, ignore)]
    fn find_module_finds_the_program_by_its_file_name() {
        let exe = env::current_exe().expect("the test binary has a path");
        let name = exe.file_name().expect("the path has a file name");

        let module = find_module(&name.to_string_lossy()).expect("the program is loaded");

        assert_eq!(module.path, exe);
        let address = code_marker as fn() as usize;
        assert!(
            module
                .segments
                .iter()
                .any(|segment| (segment.start..segment.start + segment.len).contains(&address))
        );
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn find_module_finds_a_shared_object_by_its_file_name() {
        let module = find_module("libc.so.6").expect("libc is loaded");

        assert!(module.path.ends_with("libc.so.6"));
        assert!(!module.segments.is_empty());
        assert!(module.segments.iter().all(|segment| segment.len > 0));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn segment_protection_of_code_is_readable_and_executable() {
        let address = code_marker as fn() as usize;

        assert_eq!(
            segment_protection(address, 1),
            Some(libc::PROT_READ | libc::PROT_EXEC)
        );
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn segment_protection_of_a_static_is_writable() {
        static DATA: AtomicUsize = AtomicUsize::new(1);
        let address = (&raw const DATA) as usize;

        assert!(
            segment_protection(address, 1)
                .is_some_and(|protection| protection & libc::PROT_WRITE != 0)
        );
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn segment_protection_of_the_heap_or_null_is_unknown() {
        let boxed = Box::new(0u8);

        assert_eq!(segment_protection(&raw const *boxed as usize, 1), None);
        assert_eq!(segment_protection(0, 1), None);
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn segment_protection_needs_the_whole_range_in_one_segment() {
        let address = code_marker as fn() as usize;

        assert_eq!(segment_protection(address, usize::MAX), None);
        assert_eq!(segment_protection(usize::MAX, 2), None);
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn find_module_finds_nothing_for_an_unknown_name() {
        assert_eq!(find_module("qzeroded.invalid"), None);
    }
}

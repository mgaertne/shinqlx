use core::{
    ffi::{c_int, c_void},
    ptr,
};
use std::io;

use log::{debug, error};

use super::{PatchError, PatchOutcome};
use crate::engine::modules;

#[cfg_attr(
    test,
    allow(
        dead_code,
        reason = "only called from the running game process, not from tests"
    )
)]
const OFFSET_VOTE_CLIENTKICK_FIX: usize = 0x11C8;
#[cfg_attr(
    test,
    allow(
        dead_code,
        reason = "only called from the running game process, not from tests"
    )
)]
const PTRN_VOTE_CLIENTKICK_ORIG: &[u8; 38] = b"\x31\xd2\xeb\x09\x83\xc2\x01\x48\x05\xf8\x0b\x00\x00\x39\xfa\x0f\x8d\x83\x00\x00\x00\x83\xb8\x50\x02\x00\x00\x02\x75\xe6\x3b\xb0\x88\x00\x00\x00\x75\xde";
#[cfg_attr(
    test,
    allow(
        dead_code,
        reason = "only called from the running game process, not from tests"
    )
)]
const PTRN_VOTE_CLIENTKICK_FIX: &[u8; 38] = b"\x39\xFE\x0F\x8D\x90\x00\x00\x00\x48\x69\xD6\xF8\x0B\x00\x00\x48\x01\xD0\x90\x90\x90\x00\x00\x00\x00\x00\x00\x00\x0f\x85\x76\x00\x00\x00\x90\x90\x90\x90";
#[cfg_attr(
    test,
    allow(
        dead_code,
        reason = "only called from the running game process, not from tests"
    )
)]
const MASK_VOTE_CLIENTKICK_FIX: &[u8; 38] = b"XXXXXXXXXXXXXXXXXXXXX-------XXXXXXXXXX";

fn masked_bytes_equal(actual: &[u8], expected: &[u8], mask: &[u8]) -> bool {
    actual
        .iter()
        .zip(expected)
        .zip(mask)
        .all(|((actual, expected), mask)| *mask != b'X' || actual == expected)
}

/// Makes the pages of a range writable and gives them their old protection back when dropped.
struct ProtectGuard {
    start: *mut c_void,
    len: usize,
    restore: c_int,
}

impl ProtectGuard {
    /// # Safety
    ///
    /// The range must lie in pages that belong to the process and that currently have the protection `restore`.
    unsafe fn open(address: usize, len: usize, restore: c_int) -> Result<Self, PatchError> {
        // SAFETY: querying the page size has no preconditions.
        let page_size = usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) })
            .map_err(|_| PatchError::Protect(io::Error::last_os_error()))?;
        let start = address & !(page_size - 1);
        let len = (address + len).next_multiple_of(page_size) - start;
        let start = ptr::with_exposed_provenance_mut::<c_void>(start);
        // SAFETY: the caller guarantees that the pages belong to the process.
        let result = unsafe {
            libc::mprotect(
                start,
                len,
                libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC,
            )
        };
        if result != 0 {
            return Err(PatchError::Protect(io::Error::last_os_error()));
        }
        Ok(Self {
            start,
            len,
            restore,
        })
    }
}

impl Drop for ProtectGuard {
    fn drop(&mut self) {
        // SAFETY: the pages were made writable by `open`, which is undone here.
        if unsafe { libc::mprotect(self.start, self.len, self.restore) } != 0 {
            error!(target: "shinqlx", func = "patch"; "could not restore the memory protection: {}", io::Error::last_os_error());
        }
    }
}

/// Overwrites the bytes marked `X` in `mask` with `pattern`, but only if the code there still
/// consists of the `original` bytes. Code that already carries the patch is left untouched.
///
/// `protection_of` tells the protection of the pages at an address and length, which is restored
/// afterwards; the game uses that of the segment of the loaded module.
fn patch_by_mask_with(
    protection_of: impl Fn(usize, usize) -> Option<c_int>,
    address: usize,
    original: &[u8],
    pattern: &[u8],
    mask: &[u8],
) -> Result<PatchOutcome, PatchError> {
    if mask.is_empty() {
        return Err(PatchError::EmptyMask);
    }
    if original.len() != mask.len() || pattern.len() != mask.len() {
        return Err(PatchError::LengthMismatch);
    }
    let restore = protection_of(address, mask.len()).ok_or(PatchError::NotInModule)?;

    let target = ptr::with_exposed_provenance_mut::<u8>(address);

    let _protect_guard =
        // SAFETY: the loader reports the pages of the target as part of a segment of a loaded module.
        unsafe { ProtectGuard::open(address, mask.len(), restore) }?;
    // SAFETY: the range is readable and was made writable before.
    let current = unsafe { core::slice::from_raw_parts(target.cast_const(), mask.len()) };

    if masked_bytes_equal(current, pattern, mask) {
        return Ok(PatchOutcome::AlreadyApplied);
    }
    if !masked_bytes_equal(current, original, mask) {
        return Err(PatchError::UnexpectedCode);
    }

    for i in (0..mask.len()).filter(|i| mask[*i] == b'X') {
        // SAFETY: the range is writable and the index lies within the mask.
        unsafe { ptr::write_unaligned(target.wrapping_add(i), pattern[i]) };
    }
    Ok(PatchOutcome::Applied)
}

#[cfg_attr(
    test,
    allow(
        dead_code,
        reason = "only called from the running game process, not from tests"
    )
)]
pub(crate) fn patch_callvote_f(orig_addr: usize) -> Result<PatchOutcome, PatchError> {
    patch_callvote_f_with(modules::segment_protection, orig_addr)
}

fn patch_callvote_f_with(
    protection_of: impl Fn(usize, usize) -> Option<c_int>,
    orig_addr: usize,
) -> Result<PatchOutcome, PatchError> {
    patch_by_mask_with(
        protection_of,
        orig_addr + OFFSET_VOTE_CLIENTKICK_FIX,
        PTRN_VOTE_CLIENTKICK_ORIG,
        PTRN_VOTE_CLIENTKICK_FIX,
        MASK_VOTE_CLIENTKICK_FIX,
    )
}

/// Patches the callvote command of the game module and logs the result.
pub(crate) fn patch_callvote_command(address: usize) {
    match patch_callvote_f(address) {
        Ok(outcome) => {
            debug!(target: "shinqlx", func = "patch"; "callvote command patch at {address:#x}: {outcome:?}");
        }
        Err(e) => {
            error!(target: "shinqlx", func = "patch"; "could not patch the callvote command at {address:#x}: {e}");
        }
    }
}

#[cfg(test)]
mod patches_tests {
    use core::ffi::c_int;

    use pretty_assertions::assert_eq;

    use super::{
        MASK_VOTE_CLIENTKICK_FIX, OFFSET_VOTE_CLIENTKICK_FIX, PTRN_VOTE_CLIENTKICK_FIX,
        PTRN_VOTE_CLIENTKICK_ORIG, PatchError, PatchOutcome, patch_by_mask_with, patch_callvote_f,
        patch_callvote_f_with,
    };
    use crate::engine::modules;

    const PAGE_SIZE: usize = 4096;

    #[repr(align(4096))]
    struct Page([u8; 2 * PAGE_SIZE]);

    fn filled_pages() -> &'static mut Page {
        Box::leak(Box::new(Page([0xAA; 2 * PAGE_SIZE])))
    }

    fn heap(_address: usize, _len: usize) -> Option<c_int> {
        Some(libc::PROT_READ | libc::PROT_WRITE)
    }

    fn permissions_of(address: usize) -> String {
        std::fs::read_to_string("/proc/self/maps")
            .expect("the process can read its own maps")
            .lines()
            .find_map(|line| {
                let mut fields = line.split_whitespace();
                let (start, end) = fields.next()?.split_once('-')?;
                let (start, end) = (
                    usize::from_str_radix(start, 16).ok()?,
                    usize::from_str_radix(end, 16).ok()?,
                );
                (start..end)
                    .contains(&address)
                    .then(|| fields.next().unwrap_or_default().to_owned())
            })
            .expect("the address is mapped")
    }

    #[test]
    fn the_shipped_patch_has_consistent_lengths() {
        assert_eq!(
            PTRN_VOTE_CLIENTKICK_ORIG.len(),
            MASK_VOTE_CLIENTKICK_FIX.len()
        );
        assert_eq!(
            PTRN_VOTE_CLIENTKICK_FIX.len(),
            MASK_VOTE_CLIENTKICK_FIX.len()
        );
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn patch_by_mask_overwrites_only_the_masked_bytes() {
        let page = filled_pages();
        let base = page.0.as_ptr().addr();

        let result = patch_by_mask_with(heap, base + 4, &[0xAA; 4], &[1, 2, 3, 4], b"X-X-");

        assert!(matches!(result, Ok(PatchOutcome::Applied)));
        assert_eq!(page.0[2..10], [0xAA, 0xAA, 1, 0xAA, 3, 0xAA, 0xAA, 0xAA]);
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn patch_by_mask_ignores_unmasked_bytes_when_comparing() {
        let page = filled_pages();
        let base = page.0.as_ptr().addr();

        let result = patch_by_mask_with(
            heap,
            base + 4,
            &[0xAA, 0x55, 0xAA, 0x55],
            &[1, 2, 3, 4],
            b"X-X-",
        );

        assert!(matches!(result, Ok(PatchOutcome::Applied)));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn patch_by_mask_refuses_unexpected_code() {
        let page = filled_pages();
        let base = page.0.as_ptr().addr();

        let result = patch_by_mask_with(
            heap,
            base + 4,
            &[0xAA, 0xAA, 0x77, 0xAA],
            &[1, 2, 3, 4],
            b"XXXX",
        );

        assert!(matches!(result, Err(PatchError::UnexpectedCode)));
        assert_eq!(page.0[2..10], [0xAA; 8]);
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn patch_by_mask_leaves_already_patched_code_alone() {
        let page = filled_pages();
        let base = page.0.as_ptr().addr();
        patch_by_mask_with(heap, base + 4, &[0xAA; 4], &[1, 2, 3, 4], b"XXXX").unwrap();

        let result = patch_by_mask_with(heap, base + 4, &[0xAA; 4], &[1, 2, 3, 4], b"XXXX");

        assert!(matches!(result, Ok(PatchOutcome::AlreadyApplied)));
        assert_eq!(page.0[2..10], [0xAA, 0xAA, 1, 2, 3, 4, 0xAA, 0xAA]);
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn patch_by_mask_rejects_lengths_that_differ() {
        let page = filled_pages();
        let base = page.0.as_ptr().addr();

        assert!(matches!(
            patch_by_mask_with(heap, base, &[0xAA; 2], &[1, 2, 3], b"XXX"),
            Err(PatchError::LengthMismatch)
        ));
        assert!(matches!(
            patch_by_mask_with(heap, base, &[0xAA; 3], &[1, 2], b"XXX"),
            Err(PatchError::LengthMismatch)
        ));
        assert_eq!(page.0[0..4], [0xAA; 4]);
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn patch_by_mask_restores_the_original_protection() {
        let page = filled_pages();
        let base = page.0.as_ptr().addr();
        let permissions_before = permissions_of(base);

        patch_by_mask_with(heap, base, &[0xAA], &[1], b"X").unwrap();

        assert_eq!(permissions_of(base), permissions_before);
        assert!(permissions_before.starts_with("rw-"));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn patch_by_mask_restores_the_protection_the_loader_reported() {
        let page = filled_pages();
        let base = page.0.as_ptr().addr();

        patch_by_mask_with(|_, _| Some(libc::PROT_READ), base, &[0xAA], &[1], b"X").unwrap();

        assert_eq!(permissions_of(base), "r--p");
        // SAFETY: the page belongs to the test and is made writable again for its owner.
        unsafe {
            libc::mprotect(
                page.0.as_mut_ptr().cast(),
                PAGE_SIZE,
                libc::PROT_READ | libc::PROT_WRITE,
            )
        };
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn patch_by_mask_protects_both_pages_of_a_pattern_crossing_the_page_boundary() {
        let page = filled_pages();
        let base = page.0.as_ptr().addr();

        let result = patch_by_mask_with(
            heap,
            base + PAGE_SIZE - 2,
            &[0xAA; 4],
            &[1, 2, 3, 4],
            b"XXXX",
        );

        assert!(result.is_ok());
        assert_eq!(
            page.0[PAGE_SIZE - 3..PAGE_SIZE + 3],
            [0xAA, 1, 2, 3, 4, 0xAA]
        );
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn patch_by_mask_refuses_an_address_outside_of_every_module() {
        assert!(matches!(
            patch_by_mask_with(modules::segment_protection, 0, &[0xAA], &[1], b"X"),
            Err(PatchError::NotInModule)
        ));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn patch_by_mask_reports_an_address_that_cannot_be_protected() {
        assert!(matches!(
            patch_by_mask_with(heap, 0, &[0xAA], &[1], b"X"),
            Err(PatchError::Protect(_))
        ));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn patch_by_mask_reports_an_empty_mask() {
        let page = filled_pages();

        assert!(matches!(
            patch_by_mask_with(heap, page.0.as_ptr().addr(), &[], &[], b""),
            Err(PatchError::EmptyMask)
        ));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn patch_callvote_f_reports_an_unmapped_address() {
        assert!(patch_callvote_f(0).is_err());
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn patch_callvote_f_patches_the_original_code_once() {
        let page = filled_pages();
        let base = page.0.as_ptr().addr();
        let target = OFFSET_VOTE_CLIENTKICK_FIX;
        page.0[target..target + PTRN_VOTE_CLIENTKICK_ORIG.len()]
            .copy_from_slice(PTRN_VOTE_CLIENTKICK_ORIG);

        assert!(matches!(
            patch_callvote_f_with(heap, base),
            Ok(PatchOutcome::Applied)
        ));
        assert!(matches!(
            patch_callvote_f_with(heap, base),
            Ok(PatchOutcome::AlreadyApplied)
        ));
        assert_eq!(page.0[target..target + 4], PTRN_VOTE_CLIENTKICK_FIX[..4]);
        assert_eq!(
            page.0[target + 21..target + 28],
            PTRN_VOTE_CLIENTKICK_ORIG[21..28]
        );
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn patch_callvote_f_refuses_foreign_code() {
        let page = filled_pages();
        let base = page.0.as_ptr().addr();

        assert!(matches!(
            patch_callvote_f_with(heap, base),
            Err(PatchError::UnexpectedCode)
        ));
        assert_eq!(page.0[..64], [0xAA; 64]);
    }

    #[test]
    fn patch_errors_describe_themselves() {
        assert_eq!(
            PatchError::LengthMismatch.to_string(),
            "original bytes, patch and mask differ in length"
        );
        assert_eq!(
            PatchError::UnexpectedCode.to_string(),
            "the code at the target is not the expected one"
        );
    }
}

//! Runs the scan of the installed maps in a thread of its own and publishes the result.
//!
//! The engine's search path list is frozen once, on the main thread, with [`configure`]. Every later scan, from
//! `late_init` or from a reload, reads the archives and directories of that list itself and needs nothing from the
//! engine. A workshop item that the engine mounts later is therefore seen after the next server start.

use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::path::Path;
use std::thread::JoinHandle;
use std::time::Instant;

use arc_swap::ArcSwapOption;
use derive_more::Display;
use log::{error, info, warn};

use super::archive::ArchiveFileSystem;
use super::scan::Snapshot;
use super::sources::SourceIndex;
use super::{catalog, scan, store};

const MAX_WORKERS: usize = 4;
const PROBLEMS_LOGGED: usize = 50;
const IDLE_POLL: Duration = Duration::from_millis(10);
#[cfg(target_os = "linux")]
const LOWEST_PRIORITY: libc::c_int = 19;

#[derive(Debug)]
struct ScanSetup {
    index: SourceIndex,
    homepath: String,
}

static SETUP: ArcSwapOption<ScanSetup> = ArcSwapOption::const_empty();
static BASEPATH: ArcSwapOption<String> = ArcSwapOption::const_empty();
static RUNNING: AtomicBool = AtomicBool::new(false);
static REFRESH_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Why a scan could not be started.
#[derive(Debug, Display, PartialEq, Eq)]
pub(crate) enum StartError {
    /// [`configure`] has not been called.
    #[display("the search paths of the engine are not known yet")]
    NotConfigured,
    /// The previous scan has not finished.
    #[display("a scan is already running")]
    AlreadyRunning,
    /// The operating system refused the thread.
    #[display("cannot start the scan thread: {_0}")]
    Thread(String),
}

/// Remembers the frozen search path list and the home path for all later scans.
pub(crate) fn configure(index: SourceIndex, homepath: &str) {
    SETUP.store(Some(Arc::new(ScanSetup {
        index,
        homepath: homepath.to_owned(),
    })));
}

/// Remembers the base path of the server (`fs_basepath`), below which the workshop items lie when none is mounted yet.
pub(crate) fn set_basepath(basepath: &str) {
    BASEPATH.store((!basepath.is_empty()).then(|| Arc::new(basepath.to_owned())));
}

/// Replaces the frozen search path list and keeps the home path; returns whether there was a setup to update.
pub(crate) fn reconfigure(index: SourceIndex) -> bool {
    let Some(setup) = SETUP.load_full() else {
        return false;
    };
    SETUP.store(Some(Arc::new(ScanSetup {
        index,
        homepath: setup.homepath.clone(),
    })));
    true
}

/// Asks for a new scan with a freshly read search path list, which only the main thread can read.
pub(crate) fn request_refresh() -> bool {
    if !is_configured() {
        return false;
    }
    REFRESH_REQUESTED.store(true, Ordering::Release);
    true
}

/// Whether [`request_refresh`] was called and not answered yet.
pub(crate) fn refresh_requested() -> bool {
    REFRESH_REQUESTED.load(Ordering::Acquire)
}

pub(crate) fn clear_refresh_request() {
    REFRESH_REQUESTED.store(false, Ordering::Release);
}

#[cfg(test)]
pub(crate) fn unconfigure() {
    SETUP.store(None);
    clear_refresh_request();
}

/// Whether [`configure`] has been called.
pub(crate) fn is_configured() -> bool {
    SETUP.load().is_some()
}

/// Whether a scan is running.
pub(crate) fn is_running() -> bool {
    RUNNING.load(Ordering::Acquire)
}

fn worker_count() -> usize {
    std::thread::available_parallelism().map_or(1, |cores| (cores.get() / 2).clamp(1, MAX_WORKERS))
}

/// Gives the calling thread the lowest priority, so the scan only uses the CPU time the game leaves over. This
/// matters on a server with a single core.
#[cfg(target_os = "linux")]
fn lower_priority_of_this_thread() {
    // SAFETY: `gettid` takes no arguments and cannot fail.
    let thread_id = unsafe { libc::syscall(libc::SYS_gettid) };
    let Ok(thread_id) = libc::id_t::try_from(thread_id) else {
        return;
    };
    // SAFETY: plain system call; a thread id selects exactly that thread on Linux, and a failure is harmless.
    unsafe { libc::setpriority(libc::PRIO_PROCESS, thread_id, LOWEST_PRIORITY) };
}

#[cfg(not(target_os = "linux"))]
fn lower_priority_of_this_thread() {}

fn scan_index(index: &SourceIndex, homepath: &str) -> Snapshot {
    let workers = worker_count();
    let reader = || ArchiveFileSystem::new(index.clone());
    if workers == 1 {
        return scan::scan(&reader(), homepath);
    }
    match rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .start_handler(|_| lower_priority_of_this_thread())
        .build()
    {
        Ok(pool) => scan::scan_parallel(&reader(), homepath, &pool, reader),
        Err(error) => {
            warn!(target: "shinqlx", func = "run"; "No pool of {workers} threads ({error}), scanning in this thread");
            scan::scan(&reader(), homepath)
        }
    }
}

/// The directory of the workshop items: the one the mounted items already sit in, else the one below the base path.
fn content_root(setup: &ScanSetup) -> Option<String> {
    setup
        .index
        .pack_paths()
        .find_map(catalog::content_root_of)
        .or_else(|| {
            BASEPATH
                .load_full()
                .map(|basepath| catalog::content_root_below(&basepath))
        })
}

fn run(setup: &ScanSetup) -> Snapshot {
    let mut snapshot = scan_index(&setup.index, &setup.homepath);
    let Some(root) = content_root(setup) else {
        return snapshot;
    };
    let (archives, problems) = catalog::item_archives(Path::new(&root));
    if !archives.is_empty() {
        let index = SourceIndex::new(archives);
        let mut found = scan_index(&index, &setup.homepath);
        scan::add_shadowed_sources(&mut found.maps, &index, &setup.homepath);
        snapshot.catalog = found.maps;
        snapshot.problems.extend(found.problems);
    }
    snapshot.problems.extend(problems);
    snapshot
}

struct RunningGuard;

impl Drop for RunningGuard {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::Release);
    }
}

/// Starts a scan in a thread of its own; its result replaces the stored snapshot when it is complete.
pub(crate) fn start_scan() -> Result<JoinHandle<()>, StartError> {
    let setup = SETUP.load_full().ok_or(StartError::NotConfigured)?;
    RUNNING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .map_err(|_| StartError::AlreadyRunning)?;
    std::thread::Builder::new()
        .name("shinqlx-maps".to_owned())
        .spawn(move || {
            let _running = RunningGuard;
            lower_priority_of_this_thread();
            let started = Instant::now();
            let snapshot = run(&setup);
            info!(
                target: "shinqlx", func = "start_scan";
                "Scanned {} maps and {} factories in {} ms",
                snapshot.maps.len(), snapshot.factories.len(), started.elapsed().as_millis()
            );
            for problem in snapshot.problems.iter().take(PROBLEMS_LOGGED) {
                warn!(target: "shinqlx", func = "start_scan"; "{problem}");
            }
            store::publish(snapshot);
        })
        .map_err(|error| {
            RUNNING.store(false, Ordering::Release);
            error!(target: "shinqlx", func = "start_scan"; "Cannot start the scan thread: {error}");
            StartError::Thread(error.to_string())
        })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serial_test::serial;

    use super::*;
    use crate::maps::bsp;
    use crate::maps::sources::SearchEntry;

    fn index_with_one_loose_map(root: &Path) -> SourceIndex {
        std::fs::create_dir_all(root.join("baseq3/maps")).expect("dirs");
        std::fs::write(
            root.join("baseq3/maps/sample.bsp"),
            bsp::mini_bsp(r#"{ "classname" "worldspawn" "message" "Sample" }"#),
        )
        .expect("bsp");
        SourceIndex::new(vec![SearchEntry::Directory {
            path: root.to_string_lossy().into_owned(),
            gamedir: "baseq3".into(),
        }])
    }

    fn write_item_pack(content_root: &Path, id: &str, map: &str) {
        use std::io::Write;

        let item = content_root.join(id);
        std::fs::create_dir_all(&item).expect("item dir");
        let mut writer = zip::ZipWriter::new(
            std::fs::File::create(item.join("map.pk3")).expect("pack can be created"),
        );
        writer
            .start_file(
                format!("maps/{map}.bsp"),
                zip::write::SimpleFileOptions::default(),
            )
            .expect("entry can start");
        writer
            .write_all(&bsp::mini_bsp(
                r#"{ "classname" "worldspawn" "message" "Cold Map" }"#,
            ))
            .expect("entry can be written");
        writer.finish().expect("pack can be finished");
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "starts threads and reads real files")]
    fn a_scan_finds_the_maps_of_items_below_the_base_path_that_are_not_mounted() {
        let dir = tempfile::tempdir().expect("temp dir");
        let content = dir.path().join("steamapps/workshop/content/282440");
        write_item_pack(&content, "200", "coldmap");
        configure(index_with_one_loose_map(dir.path()), "/nowhere");
        set_basepath(&dir.path().to_string_lossy());

        let handle = start_scan().expect("the scan starts");
        handle.join().expect("the scan thread ends");
        set_basepath("");

        let snapshot = store::current().expect("a snapshot was published");
        assert!(!snapshot.maps.contains_key("coldmap"));
        assert_eq!(snapshot.catalog["coldmap"].longname, "Cold Map");
        assert_eq!(snapshot.catalog["coldmap"].workshop_ids(), vec![200]);
        assert!(snapshot.catalog_maps().contains_key("sample"));
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "starts threads and reads real files")]
    fn a_scan_without_any_item_directory_leaves_the_catalog_empty() {
        let dir = tempfile::tempdir().expect("temp dir");
        configure(index_with_one_loose_map(dir.path()), "/nowhere");
        set_basepath(&dir.path().to_string_lossy());

        let handle = start_scan().expect("the scan starts");
        handle.join().expect("the scan thread ends");
        set_basepath("");

        let snapshot = store::current().expect("a snapshot was published");
        assert!(snapshot.catalog.is_empty());
        assert!(snapshot.maps.contains_key("sample"));
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "starts threads and reads real files")]
    fn a_scan_in_its_thread_publishes_the_snapshot_and_frees_the_slot() {
        let dir = tempfile::tempdir().expect("temp dir");
        configure(index_with_one_loose_map(dir.path()), "/nowhere");

        let handle = start_scan().expect("the scan starts");
        handle.join().expect("the scan thread ends");

        let snapshot = store::current().expect("a snapshot was published");
        assert_eq!(snapshot.maps["sample"].name, "sample");
        assert_eq!(snapshot.maps["sample"].longname, "Sample");
        assert!(!is_running());
        assert!(is_configured());
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[cfg_attr(miri, ignore = "makes system calls")]
    fn the_scan_thread_gets_the_lowest_priority_and_the_caller_keeps_its_own() {
        let own = |thread_id: libc::id_t| {
            // SAFETY: plain system call without pointers.
            unsafe { libc::getpriority(libc::PRIO_PROCESS, thread_id) }
        };
        let caller = own(0);

        let lowered = std::thread::spawn(move || {
            lower_priority_of_this_thread();
            own(0)
        })
        .join()
        .expect("the thread ends");

        assert_eq!(lowered, LOWEST_PRIORITY);
        assert_eq!(own(0), caller);
    }

    #[test]
    #[serial]
    fn a_refresh_is_only_requested_after_the_setup_and_replaces_the_index_but_keeps_the_home_path()
    {
        SETUP.store(None);
        clear_refresh_request();
        assert!(!request_refresh());
        assert!(!reconfigure(SourceIndex::default()));
        assert!(!refresh_requested());

        configure(SourceIndex::default(), "/home/path");
        assert!(request_refresh());
        assert!(refresh_requested());
        assert!(reconfigure(SourceIndex::default()));
        assert_eq!(
            SETUP.load().as_ref().map(|setup| setup.homepath.clone()),
            Some("/home/path".to_owned())
        );

        clear_refresh_request();
        assert!(!refresh_requested());
    }

    #[test]
    #[serial]
    fn a_second_scan_is_refused_while_one_is_running() {
        RUNNING.store(true, Ordering::Release);
        configure(SourceIndex::default(), "/nowhere");

        let result = start_scan();
        RUNNING.store(false, Ordering::Release);

        assert_eq!(result.err(), Some(StartError::AlreadyRunning));
    }
}

//! The workshop items of the server, the plugin `workshop`.
//!
//! It adds the workshop items of the cvar `qlx_workshopReferences` to every map, and to the running
//! one when it starts. With the command `!workshop <add|remove|list> [id] [purge|keep|all]` admins
//! install and remove items while the server runs. A download takes minutes, so the command keeps
//! the channel it was typed in and tells there when the item is installed or the download failed.
//!
//! The cvars `qlx_workshopReferences`, `qlx_workshopFile`, `qlx_workshopPurge`,
//! `qlx_workshopWarnPk3` and `qlx_workshopPermission` are the ones of the Python plugin.

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use core::time::Duration;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::{fs, io};

use log::{error, warn};
use shinqlx_plugin_api::{
    CommandContext, CommandOutcome, CommandSpec, ConsolePrintEvent, Host, MapEvent, Plugin,
    ReplyId, TextVerdict, Timers,
};

use super::cvars;
use crate::composition;
use crate::maps::loader;
use crate::workshop::item::{self, ListFiles, Pk3Maps};
use crate::workshop::limits;
use crate::workshop::list::WorkshopList;
use crate::workshop::steam::{self, SteamLibrary, SteamWorkshop};

const POLL_DELAY: Duration = Duration::from_secs(3);
const POLL_ATTEMPTS: u32 = 200;
const GAME_DIR: &str = "baseq3";
const USAGE: &str = "<add|remove|list> [id] [purge|keep|all]";
const DEFAULT_PERMISSION: i32 = 5;
const NO_DIRECTORY: &str = "The workshop directory was not found.";

type Say<'a> = &'a dyn Fn(&str);

/// Where the answer of a download goes when it is done: the channel the command was typed in, or
/// the console of the server if that channel could not be kept.
#[derive(Debug, Clone, Copy)]
struct Later(Option<ReplyId>);

impl Later {
    fn say(self, host: &dyn Host, text: &str) {
        match self.0 {
            Some(id) => {
                let _ = host.reply_to(id, text);
            }
            None => {
                let _ = host.print(&format!("workshop: {text}\n"));
            }
        }
    }

    fn close(self, host: &dyn Host) {
        if let Some(id) = self.0 {
            host.drop_reply(id);
        }
    }
}

enum Progress {
    Waiting,
    Done,
}

/// What the command and the polls of the downloads share.
struct Shared {
    /// The items that are being downloaded, with the code of the failure once the engine reported
    /// one.
    downloading: Mutex<BTreeMap<u64, Option<u32>>>,
    steam: Box<dyn SteamWorkshop>,
    timers: Timers,
    poll_delay: Duration,
}

impl Shared {
    fn downloading(&self) -> MutexGuard<'_, BTreeMap<u64, Option<u32>>> {
        self.downloading
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn is_downloading(&self, id: u64) -> bool {
        self.downloading().contains_key(&id)
    }

    fn mark_downloading(&self, id: u64) {
        self.downloading().insert(id, None);
    }

    /// Ends the download of the item and returns the code of the failure, if the engine reported
    /// one.
    fn take_download(&self, id: u64) -> Option<u32> {
        self.downloading().remove(&id).flatten()
    }

    fn record_failure(&self, id: u64, code: u32) {
        if let Some(failure) = self.downloading().get_mut(&id) {
            *failure = Some(code);
        }
    }

    fn still_downloading(&self, id: u64) -> String {
        if self.steam.state(id).is_some_and(|state| state.is_queued()) {
            return format!("Item {id} is still downloading, Steam has queued it.");
        }
        self.steam
            .progress(id)
            .and_then(|progress| progress.describe())
            .map_or_else(
                || format!("Item {id} is still downloading."),
                |progress| format!("Item {id} is still downloading: {progress}."),
            )
    }
}

fn list_files(host: &dyn Host) -> ListFiles {
    let homepath = cvars::text(host, "fs_homepath", "");
    let basepath = cvars::text(host, "fs_basepath", "");
    let gamedir = cvars::text(host, "fs_game", GAME_DIR);
    let file_name = cvars::text(host, "sv_workshopFile", "workshop.txt");
    item::locate_list(
        &cvars::text(host, "qlx_workshopFile", ""),
        Path::new(&homepath),
        Path::new(&basepath),
        &gamedir,
        &file_name,
    )
}

fn content_root(host: &dyn Host) -> Option<PathBuf> {
    let homepath = PathBuf::from(cvars::text(host, "fs_homepath", ""));
    let basepath = PathBuf::from(cvars::text(host, "fs_basepath", ""));
    let working_directory = std::env::current_dir().unwrap_or_default();
    item::content_root(&[&basepath, &working_directory, &homepath])
}

fn read_list(files: &ListFiles) -> io::Result<WorkshopList> {
    files
        .read
        .as_ref()
        .map_or_else(|| Ok(String::new()), fs::read_to_string)
        .map(|content| WorkshopList::parse(&content))
}

fn write_list(files: &ListFiles, list: &WorkshopList) -> io::Result<()> {
    if let Some(parent) = files.write.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&files.write, list.render())
}

/// Applies `change` to the list and writes it back when it changed; returns whether it did.
fn update_list(
    host: &dyn Host,
    change: impl FnOnce(&mut WorkshopList) -> bool,
) -> io::Result<bool> {
    let files = list_files(host);
    let mut list = read_list(&files)?;
    let changed = change(&mut list);
    if changed {
        write_list(&files, &list)?;
    }
    Ok(changed)
}

fn installed_pk3s(root: &Path, id: u64) -> Option<Vec<Pk3Maps>> {
    item::pk3_maps(root, id)
        .ok()
        .filter(|pk3s| !pk3s.is_empty())
}

/// The limits of the engine that the mounted items are close to, judged by what the engine holds
/// now.
fn limit_findings(host: &dyn Host) -> Vec<limits::Finding> {
    let paks = cvars::text(host, "sv_paks", "");
    let pak_names = cvars::text(host, "sv_pakNames", "");
    limits::info_string(&paks, &pak_names)
        .into_iter()
        .chain(limits::slots(
            composition::workshop_mounts().mounted().len(),
        ))
        .collect()
}

fn log_limit_findings(host: &dyn Host) {
    for finding in limit_findings(host) {
        match finding.severity {
            limits::Severity::Warning => {
                warn!(target: "shinqlx", func = "log_limit_findings"; "{}", finding.message);
            }
            limits::Severity::Critical => {
                error!(target: "shinqlx", func = "log_limit_findings"; "{}", finding.message);
            }
        }
    }
}

fn say_limit_findings(host: &dyn Host, say: Say<'_>) {
    for finding in limit_findings(host) {
        say(&format!("Warning: {}", finding.message));
    }
}

/// The warning for a server with so many `.pk3` files that the engine may become unstable, if the
/// limit is set.
fn pk3_warning(host: &dyn Host, root: &Path, list: &WorkshopList) -> Option<String> {
    let limit = cvars::number(host, "qlx_workshopWarnPk3", 350_usize);
    let total = list
        .entries()
        .map(|(id, _)| item::pk3_count(root, id))
        .sum::<usize>();
    (limit > 0 && total > limit).then(|| {
        format!(
            "Warning: the workshop items bring {total} pk3 files, more than {limit}. \
            From about 360 to 380 pk3 files the info strings of the engine \
            overflow, from about 850 to 900 it runs out of memory when a map loads; \
            a larger com_zoneMegs (64) helps with the memory."
        )
    })
}

fn parse_id(text: Option<&str>) -> Option<u64> {
    text?.parse().ok().filter(|id| *id != 0)
}

/// Lets the engine download the item, or mount it when it is on the disk already.
fn mount(host: &dyn Host, id: u64) {
    let _ = host.execute(&format!("steam_downloadugc {id}"));
}

fn finish_install(
    host: &dyn Host,
    say: Say<'_>,
    id: u64,
    root: &Path,
    pk3s: &[Pk3Maps],
) -> io::Result<()> {
    let description = item::describe(pk3s);
    update_list(host, |list| list.add(id, &description))?;
    loader::request_refresh();
    say(&format!("Item {id} is installed: {description}"));

    let files = list_files(host);
    if let Some(warning) = pk3_warning(host, root, &read_list(&files)?) {
        say(&warning);
    }
    say_limit_findings(host, say);
    Ok(())
}

/// Reports a failed download; an older version that is on the disk gets installed instead.
fn report_failure(
    host: &dyn Host,
    say: Say<'_>,
    id: u64,
    code: u32,
    root: &Path,
    installed: Option<&[Pk3Maps]>,
) -> io::Result<()> {
    say(&format!(
        "The download of item {id} failed with EResult code {code}."
    ));
    let Some(pk3s) = installed else {
        return Ok(());
    };
    mount(host, id);
    finish_install(host, say, id, root, pk3s)
}

fn check_download(
    shared: &Shared,
    host: &dyn Host,
    say: Say<'_>,
    id: u64,
    attempts_left: u32,
) -> io::Result<Progress> {
    let failure = shared.take_download(id);
    let Some(root) = content_root(host) else {
        say(NO_DIRECTORY);
        return Ok(Progress::Done);
    };
    let pk3s = installed_pk3s(&root, id);
    if let Some(code) = failure {
        let usable = shared
            .steam
            .state(id)
            .is_none_or(|state| state.is_installed());
        report_failure(
            host,
            say,
            id,
            code,
            &root,
            pk3s.filter(|_| usable).as_deref(),
        )?;
        return Ok(Progress::Done);
    }

    let state = shared.steam.state(id).unwrap_or_default();
    match pk3s {
        Some(pk3s) if !state.is_busy() && (!state.needs_update() || attempts_left == 0) => {
            finish_install(host, say, id, &root, &pk3s)?;
            Ok(Progress::Done)
        }
        None if !state.is_busy() && attempts_left == 0 => {
            say(&format!(
                "Item {id} did not arrive, see the server log for the download result."
            ));
            Ok(Progress::Done)
        }
        _ => Ok(Progress::Waiting),
    }
}

fn poll(shared: &Arc<Shared>, host: &dyn Host, later: Later, id: u64, attempts_left: u32) {
    let say = |text: &str| later.say(host, text);
    match check_download(shared, host, &say, id, attempts_left) {
        Ok(Progress::Waiting) => {
            wait_for_download(shared, later, id, attempts_left.saturating_sub(1))
        }
        Ok(Progress::Done) => later.close(host),
        Err(error) => {
            say(&format!("The workshop list could not be changed: {error}"));
            later.close(host);
        }
    }
}

fn wait_for_download(shared: &Arc<Shared>, later: Later, id: u64, attempts_left: u32) {
    shared.mark_downloading(id);
    let poller = Arc::clone(shared);
    shared.timers.after(shared.poll_delay, move |host| {
        poll(&poller, host, later, id, attempts_left);
    });
}

fn add_item(shared: &Arc<Shared>, context: &CommandContext<'_>) -> io::Result<CommandOutcome> {
    let host = context.host();
    let Some(id) = parse_id(context.words().get(2).copied()) else {
        return Ok(CommandOutcome::Usage);
    };
    if shared.is_downloading(id) {
        context.reply(&shared.still_downloading(id));
        return Ok(CommandOutcome::Done);
    }
    let Some(root) = content_root(host) else {
        context.reply(NO_DIRECTORY);
        return Ok(CommandOutcome::Done);
    };
    if limits::slots_are_full(composition::workshop_mounts().mounted().len()) {
        context.reply(
            "The engine has no free slot for another workshop item, so the item is not added.",
        );
        return Ok(CommandOutcome::Done);
    }

    let cached = installed_pk3s(&root, id);
    // Steam is asked directly: the engine neither updates an installed item nor fetches a deleted
    // one again
    if !shared.steam.download(id) {
        mount(host, id);
        if let Some(pk3s) = &cached {
            finish_install(host, &|text| context.reply(text), id, &root, pk3s)?;
            return Ok(CommandOutcome::Done);
        }
    }
    context.reply(&if cached.is_some() {
        format!("Item {id} is on the disk, checking for an update...")
    } else {
        format!("Downloading item {id}...")
    });
    wait_for_download(shared, Later(context.keep_reply()), id, POLL_ATTEMPTS);
    Ok(CommandOutcome::Done)
}

/// Whether the running game tells its players to have the item.
fn is_in_use(host: &dyn Host, id: u64) -> bool {
    host.game().is_some() && host.workshop_items().is_ok_and(|items| items.contains(&id))
}

fn purge_item(shared: &Shared, host: &dyn Host, id: u64) -> String {
    let Some(root) = content_root(host) else {
        return "The workshop directory was not found, so no files were deleted.".to_owned();
    };
    let report = match item::purge(&root, id) {
        Ok(report) => report,
        Err(error) => return format!("The files could not be deleted: {error}"),
    };
    // a deleted pk3 that stays in the search path stops the server when one of its maps loads
    if shared
        .steam
        .state(id)
        .is_some_and(|state| state.is_installed())
    {
        mount(host, id);
    }
    loader::request_refresh();
    format!(
        "Deleted its files ({} manifest entries).",
        report.manifest_blocks
    )
}

fn remove_item(shared: &Shared, context: &CommandContext<'_>) -> io::Result<CommandOutcome> {
    let host = context.host();
    let words = context.words();
    let Some(id) = parse_id(words.get(2).copied()) else {
        return Ok(CommandOutcome::Usage);
    };
    let purge = match words
        .get(3)
        .map(|word| word.to_ascii_lowercase())
        .as_deref()
    {
        Some("purge") => true,
        Some("keep") => false,
        Some(_) => return Ok(CommandOutcome::Usage),
        None => cvars::text(host, "qlx_workshopPurge", "0") == "1",
    };
    if shared.is_downloading(id) {
        context.reply(&format!(
            "Item {id} is still downloading, remove it afterwards."
        ));
        return Ok(CommandOutcome::Done);
    }
    // players could not connect any more once the files they are checked against are gone
    if is_in_use(host, id) {
        context.reply(&format!(
            "Item {id} is in use by the running game and cannot be removed."
        ));
        return Ok(CommandOutcome::Done);
    }

    let listed = update_list(host, |list| list.remove(id))?;
    let mut text = match (listed, purge) {
        (false, _) => format!("Item {id} is not in the list."),
        (true, true) => format!("Item {id} is removed from the list."),
        (true, false) => format!(
            "Item {id} is removed from the list and leaves the server with the next restart."
        ),
    };
    if purge {
        text.push(' ');
        text.push_str(&purge_item(shared, host, id));
    }
    context.reply(&text);
    Ok(CommandOutcome::Done)
}

fn list_items(context: &CommandContext<'_>) -> io::Result<CommandOutcome> {
    let host = context.host();
    let files = list_files(host);
    let list = read_list(&files)?;
    let Some(root) = content_root(host) else {
        context.reply(NO_DIRECTORY);
        return Ok(CommandOutcome::Done);
    };

    let (installed, missing): (Vec<_>, Vec<_>) = list
        .entries()
        .partition(|(id, _)| item::pk3_count(&root, *id) > 0);
    let pk3_total = installed
        .iter()
        .map(|(id, _)| item::pk3_count(&root, *id))
        .sum::<usize>();
    context.reply(&format!(
        "{} items in {}: {} installed with {pk3_total} pk3 files, {} missing.",
        installed.len() + missing.len(),
        files.write.display(),
        installed.len(),
        missing.len()
    ));

    let show_all = context
        .words()
        .get(2)
        .is_some_and(|word| word.eq_ignore_ascii_case("all"));
    let shown = if show_all { &installed } else { &Vec::new() };
    for (id, comment) in shown.iter().chain(&missing) {
        let state = if missing.contains(&(*id, *comment)) {
            " (missing)"
        } else {
            ""
        };
        context.reply(&format!("{id}{state} {comment}"));
    }
    if let Some(warning) = pk3_warning(host, &root, &list) {
        context.reply(&warning);
    }
    say_limit_findings(host, &|text| context.reply(text));
    Ok(CommandOutcome::Done)
}

fn run_command(shared: &Arc<Shared>, context: &CommandContext<'_>) -> CommandOutcome {
    let outcome = match context
        .words()
        .get(1)
        .map(|word| word.to_ascii_lowercase())
        .as_deref()
    {
        Some("add") => add_item(shared, context),
        Some("remove") => remove_item(shared, context),
        Some("list") => list_items(context),
        _ => Ok(CommandOutcome::Usage),
    };
    outcome.unwrap_or_else(|error| {
        context.reply(&format!("The workshop list could not be changed: {error}"));
        CommandOutcome::Done
    })
}

/// The ids in the cvar `qlx_workshopReferences`, which is a list separated by commas; what is no id
/// is left out.
fn references(host: &dyn Host) -> Vec<u64> {
    cvars::text(host, "qlx_workshopReferences", "")
        .split(',')
        .filter_map(|item| item.trim().parse().ok())
        .collect()
}

/// Adds the items of the references that the game does not tell its players to have yet.
fn add_references(host: &dyn Host) {
    if host.game().is_none() {
        return;
    }
    let Ok(present) = host.workshop_items() else {
        return;
    };
    let missing = references(host)
        .into_iter()
        .filter(|id| !present.contains(id))
        .collect::<Vec<_>>();
    if missing.is_empty() {
        return;
    }
    let items = present.into_iter().chain(missing).collect::<Vec<_>>();
    let _ = host.set_workshop_items(&items);
}

/// Installs and removes the workshop items of the server and adds the referenced ones to the maps.
pub struct Workshop {
    shared: Arc<Shared>,
}

impl Workshop {
    fn polling_every(steam: Box<dyn SteamWorkshop>, poll_delay: Duration) -> Self {
        Self {
            shared: Arc::new(Shared {
                downloading: Mutex::new(BTreeMap::new()),
                steam,
                timers: Timers::default(),
                poll_delay,
            }),
        }
    }
}

impl Default for Workshop {
    fn default() -> Self {
        Self::polling_every(Box::new(SteamLibrary), POLL_DELAY)
    }
}

impl core::fmt::Debug for Workshop {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Workshop")
            .field("downloading", &self.shared.downloading().len())
            .finish_non_exhaustive()
    }
}

impl Plugin for Workshop {
    fn name(&self) -> &str {
        "workshop"
    }

    fn init(&self, host: &dyn Host) {
        cvars::create(host, "qlx_workshopReferences", "");
        cvars::create(host, "qlx_workshopFile", "");
        cvars::create(host, "qlx_workshopPurge", "0");
        cvars::create(host, "qlx_workshopWarnPk3", "350");
        cvars::create(
            host,
            "qlx_workshopPermission",
            &DEFAULT_PERMISSION.to_string(),
        );
        let permission = cvars::number(host, "qlx_workshopPermission", DEFAULT_PERMISSION);

        let shared = Arc::clone(&self.shared);
        let spec = CommandSpec::new(["workshop"])
            .with_permission(permission)
            .with_usage(USAGE);
        let handler = move |context: &CommandContext<'_>| run_command(&shared, context);
        if let Err(error) = host.register_command(spec, Arc::new(handler)) {
            let _ = host.print(&format!("workshop: {error}\n"));
        }
        add_references(host);
    }

    fn map(&self, host: &dyn Host, _event: &MapEvent<'_>) {
        log_limit_findings(host);
        add_references(host);
    }

    fn console_print(&self, _host: &dyn Host, event: &ConsolePrintEvent<'_>) -> TextVerdict {
        if let Some((id, code)) = steam::download_failure(event.text) {
            self.shared.record_failure(id, code);
        }
        TextVerdict::Pass
    }

    fn frame(&self, host: &dyn Host) {
        self.shared.timers.run(host);
    }
}

#[cfg(test)]
mod workshop_tests {
    use alloc::sync::Arc;
    use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use core::time::Duration;
    use std::path::PathBuf;

    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use shinqlx_plugin_api::testing::MemoryHost;
    use shinqlx_plugin_api::{
        Channel, ClientId, CommandOutcome, ConsolePrintEvent, GameInfo, Host, MapEvent, Plugin,
        TextVerdict,
    };

    use super::{Workshop, parse_id, pk3_warning, purge_item, references, update_list};
    use crate::composition::replace_workshop_mounts;
    use crate::domain::workshop_mounts::memory::MemoryWorkshopMounts;
    use crate::test_prelude::serial;
    use crate::workshop::list::WorkshopList;
    use crate::workshop::steam::{ItemState, Progress, SteamWorkshop};

    const ADMIN: ClientId = ClientId::new(1);
    const INSTALLED: u32 = 4;
    const NEEDS_UPDATE: u32 = 8;
    const DOWNLOADING: u32 = 16;
    const QUEUED: u32 = 32;

    #[derive(Clone, Default)]
    struct FakeSteam {
        state: Arc<AtomicU32>,
        downloads: Arc<AtomicU32>,
        refuses: Arc<AtomicBool>,
    }

    impl SteamWorkshop for FakeSteam {
        fn state(&self, _id: u64) -> Option<ItemState> {
            Some(ItemState(self.state.load(Ordering::Relaxed)))
        }

        fn progress(&self, _id: u64) -> Option<Progress> {
            Some(Progress {
                downloaded: 1024 * 1024,
                total: 4 * 1024 * 1024,
            })
        }

        fn download(&self, _id: u64) -> bool {
            self.downloads.fetch_add(1, Ordering::Relaxed);
            !self.refuses.load(Ordering::Relaxed)
        }
    }

    fn plugin(steam: &FakeSteam) -> Workshop {
        Workshop::polling_every(Box::new(steam.clone()), Duration::ZERO)
    }

    fn directories(home: &tempfile::TempDir, base: &tempfile::TempDir) -> MemoryHost {
        MemoryHost::default()
            .with_cvar("fs_homepath", &home.path().to_string_lossy())
            .with_cvar("fs_basepath", &base.path().to_string_lossy())
    }

    fn started(host: &MemoryHost, workshop: &Workshop) {
        workshop.init(host);
    }

    fn run(host: &MemoryHost, message: &str) -> (CommandOutcome, Vec<String>) {
        let run = host
            .run_command(ADMIN, Channel::Chat, message)
            .expect("the command should run");
        (run.outcome, run.replies)
    }

    fn texts(host: &MemoryHost) -> Vec<String> {
        host.later_replies()
            .into_iter()
            .map(|(_, text)| text)
            .collect()
    }

    fn write_list_file(home: &tempfile::TempDir, content: &str) -> PathBuf {
        let path = home.path().join("baseq3/workshop.txt");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
        std::fs::write(&path, content).expect("list file");
        path
    }

    fn install_item(base: &tempfile::TempDir, id: u64, pk3s: &[&str]) -> PathBuf {
        let dir = base
            .path()
            .join("steamapps/workshop/content/282440")
            .join(id.to_string());
        std::fs::create_dir_all(&dir).expect("item dir");
        for name in pk3s {
            let mut writer = zip::ZipWriter::new(
                std::fs::File::create(dir.join(name)).expect("pk3 can be created"),
            );
            writer
                .start_file("maps/x.bsp", zip::write::SimpleFileOptions::default())
                .expect("entry");
            writer.finish().expect("pk3");
        }
        base.path().join("steamapps/workshop/content/282440")
    }

    fn temp_dirs() -> (tempfile::TempDir, tempfile::TempDir) {
        (
            tempfile::tempdir().expect("temp dir"),
            tempfile::tempdir().expect("temp dir"),
        )
    }

    #[test]
    fn the_plugin_has_its_name_and_the_cvars_of_the_python_plugin() {
        let host = MemoryHost::default();
        let workshop = Workshop::default();

        started(&host, &workshop);

        assert_eq!(workshop.name(), "workshop");
        for (name, value) in [
            ("qlx_workshopReferences", ""),
            ("qlx_workshopFile", ""),
            ("qlx_workshopPurge", "0"),
            ("qlx_workshopWarnPk3", "350"),
            ("qlx_workshopPermission", "5"),
        ] {
            assert_eq!(host.cvar(name), Ok(Some(value.to_owned())), "{name}");
        }
        let commands = host.registered_commands();
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].names, ["workshop"]);
        assert_eq!(commands[0].permission, 5);
    }

    #[test]
    fn the_permission_follows_the_cvar() {
        let host = MemoryHost::default().with_cvar("qlx_workshopPermission", "3");

        started(&host, &Workshop::default());

        assert_eq!(host.registered_commands()[0].permission, 3);
    }

    #[rstest]
    #[case(Some("42"), Some(42))]
    #[case(Some("0"), None)]
    #[case(Some("abc"), None)]
    #[case(Some("-5"), None)]
    #[case(None, None)]
    fn ids_are_positive_numbers(#[case] text: Option<&str>, #[case] expected: Option<u64>) {
        assert_eq!(parse_id(text), expected);
    }

    #[rstest]
    #[case("9999,8888", vec![9999, 8888])]
    #[case("5678, 9999", vec![5678, 9999])]
    #[case(" 7 ,x, ,8", vec![7, 8])]
    #[case("", vec![])]
    fn the_references_are_the_ids_in_the_cvar(#[case] value: &str, #[case] expected: Vec<u64>) {
        let host = MemoryHost::default().with_cvar("qlx_workshopReferences", value);

        assert_eq!(references(&host), expected);
    }

    #[test]
    fn a_map_appends_the_referenced_workshop_items() {
        let host = MemoryHost::default()
            .with_game(GameInfo::new("campgrounds", "ca"))
            .with_workshop_items(&[1234, 5678])
            .with_cvar("qlx_workshopReferences", "5678, 9999,8888");
        let workshop = Workshop::default();

        workshop.map(&host, &MapEvent::new("campgrounds", "ca"));

        assert_eq!(host.workshop_items(), Ok(vec![1234, 5678, 9999, 8888]));
    }

    #[test]
    fn a_map_without_news_leaves_the_items_alone() {
        let host = MemoryHost::default()
            .with_game(GameInfo::new("campgrounds", "ca"))
            .with_workshop_items(&[1234, 5678])
            .with_cvar("qlx_workshopReferences", "5678");

        Workshop::default().map(&host, &MapEvent::new("campgrounds", "ca"));

        assert_eq!(host.workshop_items(), Ok(vec![1234, 5678]));
    }

    #[test]
    fn without_a_game_no_items_are_added() {
        let host = MemoryHost::default()
            .with_workshop_items(&[1234])
            .with_cvar("qlx_workshopReferences", "9999");

        Workshop::default().map(&host, &MapEvent::new("campgrounds", "ca"));

        assert_eq!(host.workshop_items(), Ok(vec![1234]));
    }

    #[test]
    fn the_items_are_added_when_the_plugin_starts_in_a_running_game() {
        let host = MemoryHost::default()
            .with_game(GameInfo::new("campgrounds", "ca"))
            .with_cvar("qlx_workshopReferences", "9999");

        started(&host, &Workshop::default());

        assert_eq!(host.workshop_items(), Ok(vec![9999]));
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn update_list_copies_the_list_of_the_base_path_into_the_home_path() {
        let (home, base) = temp_dirs();
        std::fs::create_dir_all(base.path().join("baseq3")).expect("dirs");
        std::fs::write(
            base.path().join("baseq3/workshop.txt"),
            "# list\n1 # a.pk3 (a)\n",
        )
        .expect("file");
        let host = directories(&home, &base);

        let changed = update_list(&host, |list| list.add(2, "b.pk3 (b)"));

        assert!(changed.is_ok_and(|changed| changed));
        assert_eq!(
            std::fs::read_to_string(home.path().join("baseq3/workshop.txt")).expect("written"),
            "# list\n1 # a.pk3 (a)\n2 # b.pk3 (b)\n"
        );
        assert_eq!(
            std::fs::read_to_string(base.path().join("baseq3/workshop.txt")).expect("untouched"),
            "# list\n1 # a.pk3 (a)\n"
        );
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn update_list_writes_nothing_when_the_list_does_not_change() {
        let (home, base) = temp_dirs();
        let host = directories(&home, &base);

        let changed = update_list(&host, |list| list.remove(7));

        assert!(changed.is_ok_and(|changed| !changed));
        assert!(!home.path().join("baseq3/workshop.txt").exists());
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn an_override_file_is_used_instead_of_the_home_path() {
        let (home, base) = temp_dirs();
        let shared = base.path().join("shared.txt");
        let host =
            directories(&home, &base).with_cvar("qlx_workshopFile", &shared.to_string_lossy());

        assert!(update_list(&host, |list| list.add(5, "")).is_ok_and(|changed| changed));

        assert_eq!(std::fs::read_to_string(&shared).expect("written"), "5\n");
        assert!(!home.path().join("baseq3/workshop.txt").exists());
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn the_pk3_warning_appears_only_above_the_limit() {
        let base = tempfile::tempdir().expect("temp dir");
        let root = install_item(&base, 1, &["a.pk3", "b.pk3"]);
        install_item(&base, 2, &["c.pk3"]);
        let list = WorkshopList::parse("1\n2\n");

        for (limit, warned) in [("0", false), ("3", false), ("2", true)] {
            let host = MemoryHost::default().with_cvar("qlx_workshopWarnPk3", limit);
            let warning = pk3_warning(&host, &root, &list);
            assert_eq!(warning.is_some(), warned, "limit {limit}");
            if let Some(text) = warning {
                assert!(text.contains("3 pk3 files, more than 2"));
            }
        }
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn purge_item_deletes_the_files() {
        let (home, base) = temp_dirs();
        let root = install_item(&base, 42, &["a.pk3"]);
        let host = directories(&home, &base);
        let workshop = plugin(&FakeSteam::default());

        let text = purge_item(&workshop.shared, &host, 42);

        assert!(text.starts_with("Deleted its files"), "{text}");
        assert!(!root.join("42").exists());
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn purge_item_without_a_content_directory_says_so() {
        let (home, base) = temp_dirs();
        let host = directories(&home, &base);
        let workshop = plugin(&FakeSteam::default());

        let text = purge_item(&workshop.shared, &host, 42);

        assert!(text.contains("no files were deleted"), "{text}");
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn purging_an_item_that_steam_regards_as_installed_mounts_it_anew() {
        let (home, base) = temp_dirs();
        let root = install_item(&base, 42, &["a.pk3"]);
        let host = directories(&home, &base);
        let steam = FakeSteam::default();
        steam.state.store(INSTALLED, Ordering::Relaxed);

        purge_item(&plugin(&steam).shared, &host, 42);

        assert_eq!(host.executed(), ["steam_downloadugc 42"]);
        assert!(!root.join("42").exists());
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn add_mounts_and_lists_an_item_that_is_already_downloaded() {
        let (home, base) = temp_dirs();
        install_item(&base, 7, &["a.pk3"]);
        let host = directories(&home, &base);
        let steam = FakeSteam::default();
        steam.refuses.store(true, Ordering::Relaxed);
        started(&host, &plugin(&steam));

        let (outcome, replies) = run(&host, "!workshop add 7");

        assert_eq!(outcome, CommandOutcome::Done);
        assert!(
            replies[0].starts_with("Item 7 is installed: "),
            "{replies:?}"
        );
        assert_eq!(replies.len(), 1);
        assert_eq!(host.executed(), ["steam_downloadugc 7"]);
        assert_eq!(host.kept_replies(), Vec::new());
        let list = std::fs::read_to_string(home.path().join("baseq3/workshop.txt")).expect("list");
        assert!(list.starts_with("7 # "), "{list}");
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn add_refuses_an_item_when_the_engine_has_no_free_slot() {
        let (home, base) = temp_dirs();
        install_item(&base, 7, &["a.pk3"]);
        let items = (1..=255).collect::<Vec<u64>>();
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&items));
        let host = directories(&home, &base);
        started(&host, &plugin(&FakeSteam::default()));

        let (_, replies) = run(&host, "!workshop add 7");

        assert_eq!(
            replies,
            ["The engine has no free slot for another workshop item, so the item is not added."]
        );
        assert_eq!(host.executed(), Vec::<String>::new());
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn list_warns_when_the_info_string_is_nearly_full_and_when_the_slots_are() {
        let (home, base) = temp_dirs();
        write_list_file(&home, "7 # a\n");
        install_item(&base, 7, &["a.pk3"]);
        let items = (1..=250).collect::<Vec<u64>>();
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&items));
        let host = directories(&home, &base)
            .with_cvar("sv_paks", &"1".repeat(3400))
            .with_cvar("sv_pakNames", &"a".repeat(3300));
        started(&host, &plugin(&FakeSteam::default()));

        let (_, replies) = run(&host, "!workshop list");

        assert!(
            replies
                .iter()
                .any(|reply| reply.starts_with("Warning: The archives fill")),
            "{replies:?}"
        );
        assert!(
            replies
                .iter()
                .any(|reply| reply.contains("250 of the 256 slots")),
            "{replies:?}"
        );
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn list_does_not_warn_while_there_is_room() {
        let (home, base) = temp_dirs();
        write_list_file(&home, "7 # a\n");
        install_item(&base, 7, &["a.pk3"]);
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&[7]));
        let host = directories(&home, &base)
            .with_cvar("sv_paks", &"1".repeat(300))
            .with_cvar("sv_pakNames", &"a".repeat(300));
        started(&host, &plugin(&FakeSteam::default()));

        let (_, replies) = run(&host, "!workshop list");

        assert!(
            replies.iter().all(|reply| !reply.starts_with("Warning")),
            "{replies:?}"
        );
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn add_downloads_an_item_that_is_missing_and_waits_for_it() {
        let (home, base) = temp_dirs();
        install_item(&base, 7, &["a.pk3"]);
        let host = directories(&home, &base);
        let steam = FakeSteam::default();
        started(&host, &plugin(&steam));

        let (_, replies) = run(&host, "!workshop add 99");

        assert_eq!(replies, ["Downloading item 99..."]);
        assert_eq!(steam.downloads.load(Ordering::Relaxed), 1);
        assert_eq!(host.kept_replies().len(), 1);
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn an_item_that_steam_does_not_take_is_left_to_the_engine_and_awaited() {
        let (home, base) = temp_dirs();
        install_item(&base, 7, &["a.pk3"]);
        let host = directories(&home, &base);
        let steam = FakeSteam::default();
        steam.refuses.store(true, Ordering::Relaxed);
        started(&host, &plugin(&steam));

        let (_, replies) = run(&host, "!workshop add 99");

        assert_eq!(replies, ["Downloading item 99..."]);
        assert_eq!(host.executed(), ["steam_downloadugc 99"]);
        assert_eq!(host.kept_replies().len(), 1);
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn a_running_download_is_described_and_not_given_up() {
        let (home, base) = temp_dirs();
        install_item(&base, 7, &["a.pk3"]);
        let host = directories(&home, &base);
        let steam = FakeSteam::default();
        let workshop = plugin(&steam);
        started(&host, &workshop);

        let mut replies = run(&host, "!workshop add 99").1;
        steam.state.store(DOWNLOADING, Ordering::Relaxed);
        workshop.frame(&host);
        replies.extend(run(&host, "!workshop add 99").1);
        steam.state.store(QUEUED, Ordering::Relaxed);
        replies.extend(run(&host, "!workshop add 99").1);
        replies.extend(run(&host, "!workshop remove 99").1);

        assert_eq!(steam.downloads.load(Ordering::Relaxed), 1);
        assert_eq!(
            replies,
            [
                "Downloading item 99...",
                "Item 99 is still downloading: 25 % (1 of 4 MB).",
                "Item 99 is still downloading, Steam has queued it.",
                "Item 99 is still downloading, remove it afterwards.",
            ]
        );
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn add_does_not_restart_a_running_download_until_it_is_given_up() {
        let (home, base) = temp_dirs();
        install_item(&base, 7, &["a.pk3"]);
        let host = directories(&home, &base);
        let steam = FakeSteam::default();
        steam.state.store(DOWNLOADING, Ordering::Relaxed);
        let workshop = plugin(&steam);
        started(&host, &workshop);

        let mut replies = run(&host, "!workshop add 99").1;
        replies.extend(run(&host, "!workshop add 99").1);
        replies.extend(run(&host, "!workshop add 100").1);

        assert_eq!(
            replies,
            [
                "Downloading item 99...",
                "Item 99 is still downloading: 25 % (1 of 4 MB).",
                "Downloading item 100...",
            ]
        );
        assert_eq!(steam.downloads.load(Ordering::Relaxed), 2);
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn add_says_when_the_workshop_directory_is_missing() {
        let (home, base) = temp_dirs();
        let host = directories(&home, &base);
        started(&host, &plugin(&FakeSteam::default()));

        let (_, replies) = run(&host, "!workshop add 5");

        assert_eq!(replies, ["The workshop directory was not found."]);
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn a_download_that_arrives_is_told_in_the_channel_and_the_channel_is_given_up() {
        let (home, base) = temp_dirs();
        install_item(&base, 99, &["a.pk3"]);
        let host = directories(&home, &base);
        let steam = FakeSteam::default();
        steam.state.store(DOWNLOADING, Ordering::Relaxed);
        let workshop = plugin(&steam);
        started(&host, &workshop);

        run(&host, "!workshop add 99");
        workshop.frame(&host);
        assert_eq!(texts(&host), Vec::<String>::new());
        assert_eq!(host.kept_replies().len(), 1);

        steam.state.store(INSTALLED, Ordering::Relaxed);
        workshop.frame(&host);

        let told = texts(&host);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].starts_with("Item 99 is installed"), "{told:?}");
        assert_eq!(host.kept_replies(), Vec::new());
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn an_update_of_an_item_on_the_disk_is_awaited_and_installed_afterwards() {
        let (home, base) = temp_dirs();
        install_item(&base, 7, &["a.pk3"]);
        let host = directories(&home, &base);
        let steam = FakeSteam::default();
        steam.state.store(INSTALLED | QUEUED, Ordering::Relaxed);
        let workshop = plugin(&steam);
        started(&host, &workshop);

        let (_, replies) = run(&host, "!workshop add 7");
        workshop.frame(&host);
        assert_eq!(
            replies,
            ["Item 7 is on the disk, checking for an update..."]
        );
        assert_eq!(texts(&host), Vec::<String>::new());

        steam.state.store(INSTALLED, Ordering::Relaxed);
        workshop.frame(&host);

        assert_eq!(steam.downloads.load(Ordering::Relaxed), 1);
        let told = texts(&host);
        assert!(told[0].starts_with("Item 7 is installed"), "{told:?}");
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn an_item_that_does_not_arrive_is_given_up_after_the_attempts() {
        let (home, base) = temp_dirs();
        install_item(&base, 7, &["a.pk3"]);
        let host = directories(&home, &base);
        let workshop = plugin(&FakeSteam::default());
        started(&host, &workshop);
        run(&host, "!workshop add 99");

        for _ in 0..=super::POLL_ATTEMPTS {
            workshop.frame(&host);
        }

        assert_eq!(
            texts(&host),
            ["Item 99 did not arrive, see the server log for the download result."]
        );
        assert_eq!(host.kept_replies(), Vec::new());
        assert_eq!(run(&host, "!workshop add 99").1, ["Downloading item 99..."]);
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn a_failure_line_of_the_engine_ends_the_download_with_its_code() {
        let (home, base) = temp_dirs();
        install_item(&base, 7, &["a.pk3"]);
        let host = directories(&home, &base);
        let workshop = plugin(&FakeSteam::default());
        started(&host, &workshop);

        let (_, first) = run(&host, "!workshop add 99");
        let verdict = workshop.console_print(
            &host,
            &ConsolePrintEvent::new("Download item 99 failed with EResult code 9\n"),
        );
        workshop.frame(&host);
        let (_, second) = run(&host, "!workshop add 99");

        assert_eq!(verdict, TextVerdict::Pass);
        assert_eq!(first, ["Downloading item 99..."]);
        assert_eq!(second, ["Downloading item 99..."]);
        assert_eq!(
            texts(&host),
            ["The download of item 99 failed with EResult code 9."]
        );
    }

    #[rstest]
    #[case::the_old_version_is_complete(INSTALLED, 1, 2)]
    #[case::steam_dropped_the_old_version(NEEDS_UPDATE, 0, 1)]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn a_failed_update_installs_only_a_complete_version(
        #[case] state: u32,
        #[case] mounts: usize,
        #[case] expected_replies: usize,
    ) {
        let (home, base) = temp_dirs();
        install_item(&base, 7, &["a.pk3"]);
        let host = directories(&home, &base);
        let steam = FakeSteam::default();
        steam.state.store(state, Ordering::Relaxed);
        let workshop = plugin(&steam);
        started(&host, &workshop);

        run(&host, "!workshop add 7");
        workshop.console_print(
            &host,
            &ConsolePrintEvent::new("Download item 7 failed with EResult code 2"),
        );
        workshop.frame(&host);

        let told = texts(&host);
        assert_eq!(
            told[0],
            "The download of item 7 failed with EResult code 2."
        );
        assert_eq!(told.len(), expected_replies, "{told:?}");
        assert!(
            told[1..]
                .iter()
                .all(|reply| reply.starts_with("Item 7 is installed")),
            "{told:?}"
        );
        assert_eq!(host.executed().len(), mounts);
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn remove_takes_an_item_from_the_list_and_purges_only_when_asked() {
        let (home, base) = temp_dirs();
        let list = write_list_file(&home, "3 # c.pk3\n4 # d.pk3\n5\n");
        let root = install_item(&base, 4, &["d.pk3"]);
        let host = directories(&home, &base);
        started(&host, &plugin(&FakeSteam::default()));

        let first = run(&host, "!workshop remove 3").1;
        let second = run(&host, "!workshop remove 3 keep").1;
        let third = run(&host, "!workshop remove 4 PURGE").1;

        assert!(first[0].starts_with("Item 3 is removed"), "{first:?}");
        assert_eq!(second[0], "Item 3 is not in the list.");
        assert!(third[0].contains("Deleted its files"), "{third:?}");
        assert_eq!(std::fs::read_to_string(list).expect("list"), "5\n");
        assert!(!root.join("4").exists());
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn remove_follows_the_cvar_for_purging_and_refuses_unknown_words() {
        let (home, base) = temp_dirs();
        write_list_file(&home, "3\n");
        let root = install_item(&base, 3, &["c.pk3"]);
        let host = directories(&home, &base).with_cvar("qlx_workshopPurge", "1");
        started(&host, &plugin(&FakeSteam::default()));

        let unknown = run(&host, "!workshop remove 3 maybe").0;
        let no_id = run(&host, "!workshop remove").0;
        let replies = run(&host, "!workshop remove 3").1;

        assert_eq!(
            (unknown, no_id),
            (CommandOutcome::Usage, CommandOutcome::Usage)
        );
        assert!(replies[0].contains("Deleted its files"), "{replies:?}");
        assert!(!root.join("3").exists());
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn remove_refuses_an_item_that_the_running_game_uses() {
        let (home, base) = temp_dirs();
        let list = write_list_file(&home, "7\n");
        let root = install_item(&base, 7, &["a.pk3"]);
        let host = directories(&home, &base)
            .with_game(GameInfo::new("campgrounds", "ca"))
            .with_workshop_items(&[5, 7]);
        started(&host, &plugin(&FakeSteam::default()));

        let (_, replies) = run(&host, "!workshop remove 7");

        assert_eq!(
            replies,
            ["Item 7 is in use by the running game and cannot be removed."]
        );
        assert_eq!(std::fs::read_to_string(list).expect("list"), "7\n");
        assert!(root.join("7").exists());
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn list_counts_the_installed_and_missing_items_and_names_them_on_request() {
        let (home, base) = temp_dirs();
        write_list_file(&home, "1 # a.pk3\n2 # gone\n");
        install_item(&base, 1, &["a.pk3", "b.pk3"]);
        let host = directories(&home, &base).with_cvar("qlx_workshopWarnPk3", "1");
        started(&host, &plugin(&FakeSteam::default()));

        let short = run(&host, "!workshop list").1;
        let full = run(&host, "!workshop list ALL").1;

        assert!(
            short[0].contains("2 items in")
                && short[0].contains("1 installed with 2 pk3 files, 1 missing."),
            "{short:?}"
        );
        assert_eq!(short[1], "2 (missing) gone");
        assert!(short[2].contains("2 pk3 files, more than 1"), "{short:?}");
        assert_eq!(full[1], "1 a.pk3");
        assert_eq!(full[2], "2 (missing) gone");
    }

    #[test]
    #[serial]
    #[cfg_attr(miri, ignore = "reads and writes real files")]
    fn list_without_the_workshop_directory_says_so() {
        let (home, base) = temp_dirs();
        let host = directories(&home, &base);
        started(&host, &plugin(&FakeSteam::default()));

        let (_, replies) = run(&host, "!workshop list");

        assert_eq!(replies, ["The workshop directory was not found."]);
    }

    #[test]
    fn an_unknown_subcommand_answers_with_the_usage() {
        let host = MemoryHost::default();
        started(&host, &Workshop::default());

        for message in ["!workshop", "!workshop frobnicate", "!workshop add"] {
            let (outcome, replies) = run(&host, message);
            assert_eq!(outcome, CommandOutcome::Usage, "{message}");
            assert_eq!(
                replies,
                ["^7Usage: ^6!workshop <add|remove|list> [id] [purge|keep|all]"],
                "{message}"
            );
        }
    }

    #[test]
    fn an_answer_without_a_kept_channel_goes_to_the_console() {
        let host = MemoryHost::default();

        super::Later(None).say(&host, "Item 99 is installed");
        super::Later(None).close(&host);

        assert_eq!(host.printed(), ["workshop: Item 99 is installed\n"]);
        assert_eq!(host.later_replies(), Vec::new());
    }
}

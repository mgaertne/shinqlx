//! The view options of previews: all of them share these, and they are remembered for the next start.

use alloc::rc::Rc;
use alloc::string::{String, ToString};
use core::cell::RefCell;
use core::time::Duration;
use std::io;
use std::path::{Path, PathBuf};

use ql_zmq::servers;
use toml_edit::{Item, Table};

use super::audio::Announcer;
use super::follow;
use super::hud::{Hud, Style, WeaponBar};
use super::viewer::{Camera, Viewer};

const SECTION: &str = "preview";

/// One way between the options of a viewer and their table. What the table lacks or holds in a
/// form that makes no sense leaves the viewer as it is.
enum Exchange<'a> {
    Take(&'a Table),
    Keep(&'a mut Table),
}

impl Exchange<'_> {
    fn flag(&mut self, key: &str, option: &mut bool) {
        match self {
            Self::Take(table) => {
                if let Some(kept) = table.get(key).and_then(Item::as_bool) {
                    *option = kept;
                }
            }
            Self::Keep(table) => table[key] = toml_edit::value(*option),
        }
    }

    fn choice<T: Copy>(
        &mut self,
        key: &str,
        option: &mut T,
        all: &[T],
        title: impl Fn(T) -> String,
    ) {
        match self {
            Self::Take(table) => {
                let kept = table.get(key).and_then(Item::as_str);
                if let Some(&kept) = all.iter().find(|&&one| Some(title(one).as_str()) == kept) {
                    *option = kept;
                }
            }
            Self::Keep(table) => table[key] = toml_edit::value(title(*option)),
        }
    }

    fn part(&mut self, key: &str, option: &mut f32) {
        match self {
            Self::Take(table) => {
                if let Some(kept) = table.get(key).and_then(Item::as_float) {
                    *option = (kept as f32).clamp(0.0, 1.0);
                }
            }
            Self::Keep(table) => table[key] = toml_edit::value(f64::from(*option)),
        }
    }
}

fn exchange(viewer: &mut Viewer, with: &mut Exchange<'_>) {
    // A look around with the free camera is no wish to start there the next time.
    if viewer.camera != Camera::Free || matches!(with, Exchange::Take(_)) {
        let cameras = [Camera::Eyes, Camera::Chase];
        let mut camera = viewer.camera;
        with.choice("camera", &mut camera, &cameras, |one| {
            one.title().to_string()
        });
        if viewer.camera != Camera::Free {
            viewer.camera = camera;
        }
    }
    with.flag("skip-pauses", &mut viewer.skip_pauses);
    with.flag("follow-killer", &mut viewer.follow_killer);
    with.flag("follow-living", &mut viewer.follow_living);
    with.choice(
        "follow-delay",
        &mut viewer.follow_delay,
        &follow::DELAYS,
        follow::delay_title,
    );
    with.flag("textures", &mut viewer.look.textures);
    with.flag("see-through-walls", &mut viewer.look.glass_walls);
    with.flag("models", &mut viewer.look.models);
    with.flag(
        "players-through-walls",
        &mut viewer.look.players_through_walls,
    );
    with.flag("names", &mut viewer.names);
    with.flag("view-directions", &mut viewer.view_directions);
    with.flag("team-status", &mut viewer.team_status);
    with.flag("team-weapons", &mut viewer.team_weapons);
    with.flag("score-and-clock", &mut viewer.scoreboard);
    let hud = &mut viewer.hud;
    with.choice("head-up-display", &mut hud.style, &Style::ALL, |one| {
        one.title().to_string()
    });
    with.choice("weapon-bar", &mut hud.weapon_bar, &WeaponBar::ALL, |one| {
        one.title().to_string()
    });
    with.choice(
        "weapon-bar-stays",
        &mut hud.bar_stays,
        &Hud::STAYS,
        |one: Option<Duration>| Hud::stay_title(one),
    );
    with.flag("weapons-not-owned", &mut hud.every_weapon);
    with.flag("held-weapon", &mut hud.held_weapon);
    with.flag("sound", &mut viewer.sound);
    with.part("volume", &mut viewer.volume);
    with.choice("announcer", &mut viewer.announcer, &Announcer::ALL, |one| {
        one.title().to_string()
    });
    with.flag("players-by-team", &mut viewer.order.teams);
    with.flag("players-alive-first", &mut viewer.order.alive_first);
    with.flag("moments-rounds", &mut viewer.choice.rounds);
    with.flag("moments-kills", &mut viewer.choice.kills);
    with.flag("moments-captures", &mut viewer.choice.captures);
    with.flag("moments-requests", &mut viewer.choice.requests);
    with.flag("moments-findings", &mut viewer.choice.findings);
    with.flag("chat", &mut viewer.talk.chat);
    with.flag("team-chat", &mut viewer.talk.team_chat);
    with.flag("tells", &mut viewer.talk.tells);
    with.flag("console-lines", &mut viewer.talk.console);
    with.flag("center-prints", &mut viewer.talk.center);
    with.flag("only-followed-messages", &mut viewer.talk.own);
}

fn options_of(viewer: &Viewer) -> Table {
    let mut table = Table::new();
    exchange(&mut viewer.clone(), &mut Exchange::Keep(&mut table));
    table
}

fn stored(file: &Path) -> Option<Table> {
    servers::read_document(file)
        .ok()?
        .get(SECTION)?
        .as_table()
        .cloned()
}

#[derive(Debug, Default)]
struct Memory {
    file: Option<PathBuf>,
    options: Table,
    changes: u64,
}

impl Memory {
    fn save(&self) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let mut document = servers::read_document(file)?;
        document[SECTION] = Item::Table(self.options.clone());
        servers::write_private(file, &document.to_string())
    }
}

/// What a preview knows about the shared options.
#[derive(Debug, Default)]
pub(super) struct Known {
    changes: Option<u64>,
    options: String,
}

/// The view options all previews share.
#[derive(Debug, Clone, Default)]
pub(crate) struct Preferences(Rc<RefCell<Memory>>);

impl Preferences {
    /// Those kept in the settings file, if there are any.
    pub(crate) fn of(file: Option<PathBuf>) -> Self {
        let options = file.as_deref().and_then(stored).unwrap_or_default();
        Self(Rc::new(RefCell::new(Memory {
            file,
            options,
            changes: 0,
        })))
    }

    /// Gives the viewer the shared options if they changed since this preview looked at them.
    pub(super) fn apply(&self, viewer: &mut Viewer, known: &mut Known) {
        let memory = self.0.borrow();
        if known.changes == Some(memory.changes) {
            return;
        }
        exchange(viewer, &mut Exchange::Take(&memory.options));
        known.changes = Some(memory.changes);
        known.options = options_of(viewer).to_string();
    }

    /// Shares and saves the options of the viewer if the user changed them in this preview.
    pub(super) fn remember(&self, viewer: &Viewer, known: &mut Known) -> io::Result<()> {
        let options = options_of(viewer);
        let written = options.to_string();
        if written == known.options {
            return Ok(());
        }
        let mut memory = self.0.borrow_mut();
        for (key, item) in options.iter() {
            memory.options[key] = item.clone();
        }
        memory.changes += 1;
        *known = Known {
            changes: Some(memory.changes),
            options: written,
        };
        memory.save()
    }
}

#[cfg(test)]
mod preferences_tests {
    use std::fs;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::preview::test_scenes;

    fn changed() -> Viewer {
        let mut viewer = test_scenes::viewer();
        viewer.camera = Camera::Chase;
        viewer.follow_killer = true;
        viewer.follow_living = true;
        viewer.follow_delay = follow::DELAYS[4];
        viewer.look.textures = false;
        viewer.names = false;
        viewer.hud.style = Style::Large;
        viewer.hud.weapon_bar = WeaponBar::Bottom;
        viewer.hud.bar_stays = Hud::STAYS[2];
        viewer.volume = 0.25;
        viewer.announcer = Announcer::Evil;
        viewer.talk.team_chat = true;
        viewer.order.teams = false;
        viewer.choice.kills = false;
        viewer
    }

    fn applied(preferences: &Preferences) -> Viewer {
        let mut viewer = test_scenes::viewer();
        preferences.apply(&mut viewer, &mut Known::default());
        viewer
    }

    #[test]
    #[cfg_attr(miri, ignore = "reads and writes files")]
    fn the_options_are_there_again_at_the_next_start() {
        let directory = tempfile::tempdir().expect("a directory");
        let file = directory.path().join("settings.toml");
        fs::write(&file, "maps = \"/games/quake\"\n").expect("written");
        let preferences = Preferences::of(Some(file.clone()));
        let mut known = Known::default();
        preferences.apply(&mut test_scenes::viewer(), &mut known);

        preferences.remember(&changed(), &mut known).expect("saved");

        let next = applied(&Preferences::of(Some(file.clone())));
        assert_eq!(
            options_of(&next).to_string(),
            options_of(&changed()).to_string()
        );
        let written = fs::read_to_string(file).expect("read");
        assert!(written.contains("maps = \"/games/quake\""), "{written}");
    }

    #[test]
    fn a_change_reaches_the_other_previews_and_an_unchanged_one_does_not_undo_it() {
        let preferences = Preferences::default();
        let (mut first, mut second) = (test_scenes::viewer(), test_scenes::viewer());
        let (mut of_first, mut of_second) = (Known::default(), Known::default());
        preferences.apply(&mut first, &mut of_first);
        preferences.apply(&mut second, &mut of_second);

        first.names = false;
        preferences
            .remember(&first, &mut of_first)
            .expect("nothing to save");
        preferences
            .remember(&second, &mut of_second)
            .expect("nothing to save");
        preferences.apply(&mut second, &mut of_second);

        assert!(!second.names);
    }

    #[test]
    fn the_free_camera_is_neither_remembered_nor_left() {
        let preferences = Preferences::default();
        let mut known = Known::default();
        let mut chasing = test_scenes::viewer();
        chasing.camera = Camera::Chase;
        preferences
            .remember(&chasing, &mut known)
            .expect("nothing to save");
        let mut flying = test_scenes::viewer();
        flying.camera = Camera::Free;

        preferences
            .remember(&flying, &mut Known::default())
            .expect("nothing to save");

        assert_eq!(applied(&preferences).camera, Camera::Chase);
        preferences.apply(&mut flying, &mut Known::default());
        assert_eq!(flying.camera, Camera::Free);
    }

    #[test]
    #[cfg_attr(miri, ignore = "reads and writes files")]
    fn what_makes_no_sense_leaves_the_defaults() {
        let directory = tempfile::tempdir().expect("a directory");
        let file = directory.path().join("settings.toml");
        let broken =
            "[preview]\ncamera = \"Free\"\nnames = 3\nvolume = 7.5\nannouncer = \"Loud\"\n";
        fs::write(&file, broken).expect("written");

        let viewer = applied(&Preferences::of(Some(file)));

        assert_eq!(viewer.camera, Camera::Eyes);
        assert_eq!(viewer.announcer, Announcer::default());
        assert!(viewer.names);
        assert_eq!(viewer.volume, 1.0);
    }
}

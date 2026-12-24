//! The settings of picture and sound, of a preview as well as of a video.

use eframe::egui;

use super::audio::Announcer;
use super::follow;
use super::hud::{Hud, Style, WeaponBar};
use super::load::Loaded;
use super::viewer::{Camera, Viewer};
use crate::shortcuts::{self, Action};

/// The width of the left of the two columns, so that those of all groups stand in line.
const COLUMN: f32 = 130.0;

/// Where the settings are shown.
pub(super) enum Place<'a> {
    /// In the window of a preview, where keys change them as well and another map folder can be asked
    /// for.
    Preview(&'a mut bool),
    /// In the window of an export.
    Export,
}

impl Place<'_> {
    /// Tells the keys of an action where they work.
    fn hinted(&self, response: egui::Response, action: Action) {
        if matches!(self, Self::Preview(_)) {
            let keys = shortcuts::keys(&response.ctx, action);
            response.on_hover_text(keys);
        }
    }
}

fn group(ui: &mut egui::Ui, title: &str, rows: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(4.0);
    ui.weak(title);
    egui::Grid::new(title)
        .num_columns(2)
        .min_col_width(COLUMN)
        .show(ui, rows);
}

fn check(ui: &mut egui::Ui, enabled: bool, value: &mut bool, label: &str) -> egui::Response {
    ui.add_enabled(enabled, egui::Checkbox::new(value, label))
}

fn problem(ui: &mut egui::Ui, problem: Option<&str>) {
    if let Some(problem) = problem {
        ui.weak(problem);
    }
}

fn map(ui: &mut egui::Ui, loaded: &Loaded, viewer: &mut Viewer, place: &mut Place<'_>) {
    let textured = loaded.textures.iter().any(Option::is_some);
    group(ui, "Map", |ui| {
        let look = &mut viewer.look;
        let enabled = textured && !look.glass_walls;
        let textures = check(ui, enabled, &mut look.textures, "Textures");
        place.hinted(textures, Action::Textures);
        let glass = ui.checkbox(&mut look.glass_walls, "See-through walls");
        place.hinted(glass, Action::GlassWalls);
        ui.end_row();
    });
    problem(ui, loaded.texture_problem.as_deref());
    if let Place::Preview(wants_folder) = place {
        let folder = ui.button("Map folder…").on_hover_text(
            "A folder with the game, a server or .pk3 files, for previews opened from now on",
        );
        **wants_folder |= folder.clicked();
    }
}

fn players(ui: &mut egui::Ui, loaded: &Loaded, viewer: &mut Viewer, place: &Place<'_>) {
    group(ui, "Players", |ui| {
        let look = &mut viewer.look;
        let dressed = loaded.models.is_some();
        let models = check(ui, dressed, &mut look.models, "Models");
        place.hinted(models, Action::Models);
        let enabled = !look.glass_walls;
        let through = check(
            ui,
            enabled,
            &mut look.players_through_walls,
            "Through walls",
        );
        place.hinted(through, Action::PlayersThroughWalls);
        ui.end_row();
        let names = ui.checkbox(&mut viewer.names, "Names");
        place.hinted(names, Action::Names);
        let lines = ui.checkbox(&mut viewer.view_directions, "View directions");
        place.hinted(lines, Action::ViewDirections);
        ui.end_row();
        ui.checkbox(&mut viewer.scoreboard, "Score and clock");
        ui.end_row();
        if loaded.has_teams() {
            let status = ui.checkbox(&mut viewer.team_status, "Team status");
            place.hinted(status, Action::TeamStatus);
            let shown = viewer.team_status;
            let weapons = check(ui, shown, &mut viewer.team_weapons, "Weapons and ammo");
            place.hinted(weapons, Action::TeamWeapons);
            ui.end_row();
        }
    });
    problem(ui, loaded.model_problem.as_deref());
}

fn hud(ui: &mut egui::Ui, viewer: &mut Viewer, place: &Place<'_>) {
    group(ui, "Followed player", |ui| {
        let followed = viewer.camera != Camera::Free;
        let killer = check(ui, followed, &mut viewer.follow_killer, "Follow killer");
        let killer = killer.on_hover_text(
            "After a death the view goes to the killer, until the followed player is back",
        );
        place.hinted(killer, Action::FollowKiller);
        let enabled = followed && viewer.follow_killer;
        let living = check(ui, enabled, &mut viewer.follow_living, "Else anyone alive");
        let living = living.on_hover_text(
            "Without a killer to go to, such as after a fall, the view goes to a teammate who is \
             alive, else to anyone alive",
        );
        place.hinted(living, Action::FollowLiving);
        ui.end_row();
        let label = ui.label("Switch after");
        ui.add_enabled_ui(enabled, |ui| {
            let choice = egui::ComboBox::from_id_salt("follow delay")
                .selected_text(follow::delay_title(viewer.follow_delay))
                .show_ui(ui, |ui| {
                    for delay in follow::DELAYS {
                        let title = follow::delay_title(delay);
                        ui.selectable_value(&mut viewer.follow_delay, delay, title);
                    }
                });
            choice.response.labelled_by(label.id);
        });
        ui.end_row();
        let hud = &mut viewer.hud;
        let label = ui.label("Head-up display");
        let style = egui::ComboBox::from_id_salt("head-up display")
            .selected_text(hud.style.title())
            .show_ui(ui, |ui| {
                for style in Style::ALL {
                    ui.selectable_value(&mut hud.style, style, style.title());
                }
            });
        place.hinted(style.response.labelled_by(label.id), Action::Hud);
        ui.end_row();
        let shown = hud.style != Style::Off;
        let label = ui.label("Weapon bar");
        ui.add_enabled_ui(shown, |ui| {
            let choice = egui::ComboBox::from_id_salt("weapon bar")
                .selected_text(hud.weapon_bar.title())
                .show_ui(ui, |ui| {
                    for bar in WeaponBar::ALL {
                        ui.selectable_value(&mut hud.weapon_bar, bar, bar.title());
                    }
                });
            choice.response.labelled_by(label.id);
        });
        ui.end_row();
        let listed = shown && hud.weapon_bar != WeaponBar::Off;
        let label = ui.label("Weapon bar stays");
        ui.add_enabled_ui(listed, |ui| {
            let choice = egui::ComboBox::from_id_salt("weapon bar stays")
                .selected_text(Hud::stay_title(hud.bar_stays))
                .show_ui(ui, |ui| {
                    for stays in Hud::STAYS {
                        ui.selectable_value(&mut hud.bar_stays, stays, Hud::stay_title(stays));
                    }
                });
            choice.response.labelled_by(label.id);
        });
        ui.end_row();
        check(ui, listed, &mut hud.every_weapon, "Weapons not owned");
        check(ui, shown, &mut hud.held_weapon, "Held weapon")
            .on_hover_text("Its icon and ammunition between health and armor");
        ui.end_row();
    });
}

fn sound(ui: &mut egui::Ui, loaded: &Loaded, viewer: &mut Viewer, place: &Place<'_>) {
    let found = !loaded.sounds.is_empty();
    group(ui, "Sound", |ui| {
        let sound = check(ui, found, &mut viewer.sound, "Sound");
        place.hinted(sound, Action::Sound);
        let heard = found && viewer.sound;
        let volume = egui::Slider::new(&mut viewer.volume, 0.0..=1.0).show_value(false);
        ui.add_enabled(heard, volume).on_hover_text("Volume");
        ui.end_row();
        let label = ui.label("Announcer");
        ui.add_enabled_ui(heard, |ui| {
            let choice = egui::ComboBox::from_id_salt("announcer")
                .selected_text(viewer.announcer.title())
                .show_ui(ui, |ui| {
                    for announcer in Announcer::ALL {
                        ui.selectable_value(&mut viewer.announcer, announcer, announcer.title());
                    }
                });
            choice.response.labelled_by(label.id);
        });
        ui.end_row();
    });
    problem(ui, loaded.sound_problem.as_deref());
}

pub(super) fn show(ui: &mut egui::Ui, loaded: &Loaded, viewer: &mut Viewer, mut place: Place<'_>) {
    map(ui, loaded, viewer, &mut place);
    players(ui, loaded, viewer, &place);
    hud(ui, viewer, &place);
    sound(ui, loaded, viewer, &place);
}

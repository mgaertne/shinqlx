//! The window that shows the settings of an export before it is written.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;

use eframe::egui;
use ql_sqx::PrivateMessages;
use ql_sqx::sidecar::PlayerEntry;

use super::export::{self, Finding, Quality};
use super::load::Loaded;
use super::playback::SPEEDS;
use super::talk::Talk;
use super::viewer::{Camera, Viewer};
use super::{roster, settings, stage, timeline};
use crate::demos::{self, PlayerSelection};

/// What an export writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    /// What the preview shows, as an `.mp4` file.
    Video,
    /// What the players got, as `.dm_91` files for the game.
    Demos,
}

/// The settings of an export that is about to be written. They leave the preview as it is.
#[derive(Debug, Clone)]
pub(super) struct Draft {
    pub(super) format: Format,
    /// The camera, the look and the sound of a video.
    pub(super) viewer: Viewer,
    pub(super) from: Duration,
    pub(super) to: Duration,
    pub(super) quality: Quality,
    /// Whether the picture of a video holds messages of the server.
    pub(super) messages: bool,
    pub(super) talk: Talk,
    /// Whose demos to write.
    pub(super) players: PlayerSelection,
    /// Whether demos keep team chat and tells.
    pub(super) private_messages: PrivateMessages,
}

impl Draft {
    /// The settings of an export of the marked section as the viewer shows it, with the quality and
    /// the messages chosen for the last video and all listed players.
    pub(super) fn new(
        viewer: &Viewer,
        last: Option<(Quality, bool, Talk)>,
        format: Format,
        players: usize,
    ) -> Self {
        let (from, to) = viewer.section.within(viewer.playback.length);
        let (quality, messages, talk) =
            last.unwrap_or_else(|| (Quality::default(), true, viewer.talk));
        Self {
            format,
            viewer: viewer.clone(),
            from,
            to,
            quality,
            messages,
            // What is private is chosen anew for every export.
            talk: Talk {
                team_chat: false,
                tells: false,
                ..talk
            },
            players: PlayerSelection::all(players),
            private_messages: PrivateMessages::Omit,
        }
    }

    /// The chosen part of a recording of this length, `None` for all of it.
    pub(super) fn section(&self, length: Duration) -> Option<(Duration, Duration)> {
        (self.from > Duration::ZERO || self.to < length).then_some((self.from, self.to))
    }
}

/// What the window can offer.
pub(super) struct Offered<'a> {
    /// The players the recording lists.
    pub(super) listed: &'a [PlayerEntry],
    /// Whether there is a graphics card to draw videos with.
    pub(super) videos: bool,
    /// The program that writes videos, `None` while it is searched.
    pub(super) finding: Option<&'a Finding>,
}

/// What the user wants after a look at the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    Undecided,
    Cancel,
    Export,
    /// Choose the file of the program that writes videos.
    ChooseProgram,
    /// Search for that program once more.
    LookAgain,
}

/// Minutes and seconds, or just seconds.
fn seconds(text: &str) -> Option<f64> {
    let (minutes, seconds) = text.trim().split_once(':').unwrap_or(("0", text.trim()));
    let minutes: u32 = minutes.parse().ok()?;
    let seconds: f64 = seconds.parse().ok()?;
    Some(f64::from(minutes) * 60.0 + seconds)
}

fn time_field(ui: &mut egui::Ui, label: &str, time: &mut Duration, length: Duration) {
    let label = ui.label(label);
    let mut value = time.as_secs_f64();
    let field = egui::DragValue::new(&mut value)
        .range(0.0..=length.as_secs_f64())
        .custom_formatter(|value, _| timeline::clock(Duration::from_secs_f64(value.max(0.0))))
        .custom_parser(seconds);
    if ui.add(field).labelled_by(label.id).changed() {
        *time = Duration::from_secs_f64(value.max(0.0)).min(length);
    }
}

/// Those who are there now in the preview or at the begin of the video, which may be before anyone
/// has joined.
fn player_choice(ui: &mut egui::Ui, loaded: &Loaded, draft: &mut Draft) {
    let scenes = [draft.viewer.playback.time, draft.from].map(|time| loaded.replay.scene(time));
    let mut players: Vec<(u8, &str)> = Vec::new();
    for scene in &scenes {
        for player in roster::roster(scene, draft.viewer.order) {
            if players.iter().all(|&(client, _)| client != player.client) {
                players.push((player.client, player.name));
            }
        }
    }
    let followed: String = players
        .iter()
        .find(|&&(client, _)| Some(client) == draft.viewer.followed)
        .map_or_else(|| "nobody".into(), |&(_, name)| name.into());
    let choice = egui::ComboBox::from_id_salt("export player")
        .selected_text(followed)
        .show_ui(ui, |ui| {
            for (client, name) in players {
                ui.selectable_value(&mut draft.viewer.followed, Some(client), name);
            }
        });
    stage::named_choice(&choice.response, "Followed player");
}

fn section_settings(ui: &mut egui::Ui, draft: &mut Draft) {
    let length = draft.viewer.playback.length;
    ui.strong("Section");
    ui.horizontal(|ui| {
        time_field(ui, "From", &mut draft.from, length);
        time_field(ui, "To", &mut draft.to, length);
        if ui.button("Whole recording").clicked() {
            (draft.from, draft.to) = (Duration::ZERO, length);
        }
    });
}

fn film_settings(ui: &mut egui::Ui, loaded: &Loaded, draft: &mut Draft) {
    ui.horizontal(|ui| {
        let quality = egui::ComboBox::from_id_salt("export quality")
            .selected_text(draft.quality.title())
            .show_ui(ui, |ui| {
                for quality in Quality::ALL {
                    ui.selectable_value(&mut draft.quality, quality, quality.title());
                }
            });
        stage::named_choice(&quality.response, "Quality");
        let label = ui.label("Speed");
        let speed = &mut draft.viewer.playback.speed;
        let choice = egui::ComboBox::from_id_salt("export speed")
            .selected_text(format!("{speed}×"))
            .width(60.0)
            .show_ui(ui, |ui| {
                for choice in SPEEDS {
                    ui.selectable_value(speed, choice, format!("{choice}×"));
                }
            });
        choice.response.labelled_by(label.id);
    });
    if !loaded.replay.pauses().is_empty() {
        ui.checkbox(&mut draft.viewer.skip_pauses, "Skip pauses")
            .on_hover_text("The video jumps over timeouts and pauses");
    }
}

fn picture_settings(ui: &mut egui::Ui, loaded: &Loaded, draft: &mut Draft) {
    ui.strong("Camera");
    ui.horizontal(|ui| {
        for camera in Camera::ALL {
            ui.selectable_value(&mut draft.viewer.camera, camera, camera.title());
        }
    });
    if draft.viewer.camera == Camera::Free {
        ui.weak("The camera stays where it is in the preview.");
    } else {
        player_choice(ui, loaded, draft);
    }
    ui.separator();
    ui.strong("Picture and sound");
    settings::show(ui, loaded, &mut draft.viewer, settings::Place::Export);
}

fn demo_settings(ui: &mut egui::Ui, listed: &[PlayerEntry], draft: &mut Draft) {
    ui.weak("One demo for every chosen player who is there in the section.");
    demos::player_checkboxes(ui, listed, &mut draft.players);
    ui.separator();
    let mut include = draft.private_messages == PrivateMessages::Include;
    if ui
        .checkbox(&mut include, "Include team chat and tells")
        .changed()
    {
        draft.private_messages = if include {
            PrivateMessages::Include
        } else {
            PrivateMessages::Omit
        };
    }
}

fn message_settings(ui: &mut egui::Ui, draft: &mut Draft) {
    ui.checkbox(&mut draft.messages, "Server messages in the picture");
    ui.add_enabled_ui(draft.messages, |ui| {
        let talk = &mut draft.talk;
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut talk.chat, "Chat");
            ui.checkbox(&mut talk.team_chat, "Team chat");
            ui.checkbox(&mut talk.tells, "Tells");
            ui.checkbox(&mut talk.console, "Console").on_hover_text(
                "Also holds messages to single players, like answers of server plugins",
            );
            ui.checkbox(&mut talk.center, "Center prints");
        });
        ui.checkbox(&mut talk.own, "Only the followed player's");
    });
}

/// What is to be said about the program that writes videos, `None` while it is searched.
fn program_state(ui: &mut egui::Ui, finding: Option<&Finding>, answer: &mut Answer) {
    let problem = match finding {
        None => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Looking for ffmpeg…");
            });
            return;
        }
        Some(Finding::Fit(program)) => {
            ui.horizontal_wrapped(|ui| {
                ui.weak(format!("Written by {}", program.display()));
                if ui.small_button("Choose another…").clicked() {
                    *answer = Answer::ChooseProgram;
                }
            });
            return;
        }
        Some(Finding::Unfit(program)) => format!(
            "{} cannot write these videos: it needs the encoders libx264 and aac.",
            program.display()
        ),
        Some(Finding::Missing) => "Videos need the program ffmpeg, which was not found.".into(),
    };
    ui.colored_label(ui.visuals().error_fg_color, problem);
    let help = export::instructions(std::env::consts::OS);
    ui.label(help.text);
    for &command in help.commands {
        ui.horizontal(|ui| {
            ui.code(command);
            if ui.small_button("Copy").clicked() {
                ui.ctx().copy_text(command.into());
            }
        });
    }
    ui.horizontal(|ui| {
        if ui.button("Check again").clicked() {
            *answer = Answer::LookAgain;
        }
        if ui.button("Choose ffmpeg…").clicked() {
            *answer = Answer::ChooseProgram;
        }
    });
}

fn format_choice(ui: &mut egui::Ui, videos: bool, format: &mut Format) {
    ui.horizontal(|ui| {
        ui.add_enabled_ui(videos, |ui| {
            ui.selectable_value(format, Format::Video, "Video (.mp4)");
        });
        ui.selectable_value(format, Format::Demos, "Demos (.dm_91)");
    });
}

pub(super) fn show(
    context: &egui::Context,
    loaded: &Loaded,
    draft: &mut Draft,
    offered: Offered<'_>,
) -> Answer {
    let mut answer = Answer::Undecided;
    let window = egui::Modal::new(egui::Id::unique("export")).show(context, |ui| {
        ui.set_width(430.0);
        ui.heading("Export");
        format_choice(ui, offered.videos, &mut draft.format);
        ui.separator();
        let height = (ui.ctx().content_rect().height() - 300.0).max(100.0);
        egui::ScrollArea::vertical()
            .max_height(height)
            .show(ui, |ui| {
                section_settings(ui, draft);
                match draft.format {
                    Format::Video => {
                        film_settings(ui, loaded, draft);
                        ui.separator();
                        picture_settings(ui, loaded, draft);
                        ui.separator();
                        message_settings(ui, draft);
                    }
                    Format::Demos => demo_settings(ui, offered.listed, draft),
                }
            });
        ui.separator();
        let ready = match draft.format {
            Format::Video => {
                program_state(ui, offered.finding, &mut answer);
                matches!(offered.finding, Some(Finding::Fit(_)))
            }
            Format::Demos => {
                let chosen = draft.players.choice(offered.listed).is_some();
                if !chosen {
                    ui.weak("Choose at least one player.");
                }
                chosen
            }
        };
        ui.horizontal(|ui| {
            let button = egui::Button::new("Choose folder and export…");
            if ui
                .add_enabled(ready && draft.from < draft.to, button)
                .clicked()
            {
                answer = Answer::Export;
            }
            if ui.button("Cancel").clicked() {
                answer = Answer::Cancel;
            }
        });
    });
    if answer == Answer::Undecided && window.should_close() {
        answer = Answer::Cancel;
    }
    answer
}

#[cfg(test)]
mod export_dialog_tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use pretty_assertions::assert_eq;
    use ql_sqx::scene::Scene;
    use rstest::rstest;

    use super::*;

    #[test]
    fn private_messages_are_never_chosen_from_the_start() {
        let all = Talk {
            team_chat: true,
            tells: true,
            console: false,
            ..Talk::default()
        };
        let mut viewer = Viewer::new(Duration::from_secs(90), &Scene::default(), None);
        viewer.talk = all;

        for last in [None, Some((Quality::default(), true, all))] {
            let draft = Draft::new(&viewer, last, Format::Video, 2);

            assert_eq!(draft.private_messages, PrivateMessages::Omit);
            assert_eq!(draft.section(viewer.playback.length), None);
            assert!(!draft.talk.team_chat && !draft.talk.tells);
            assert!(!draft.talk.console);
            assert_eq!(
                (draft.from, draft.to),
                (Duration::ZERO, viewer.playback.length)
            );
        }
    }

    #[test]
    fn a_shortened_recording_is_a_section() {
        let length = Duration::from_secs(90);
        let viewer = Viewer::new(length, &Scene::default(), None);
        let mut draft = Draft::new(&viewer, None, Format::Demos, 0);

        draft.to = Duration::from_secs(60);

        assert_eq!(
            draft.section(length),
            Some((Duration::ZERO, Duration::from_secs(60)))
        );
    }

    #[rstest]
    #[case::unfit(Some(Finding::Unfit("/tools/ffmpeg".into())), "Check again", Answer::LookAgain)]
    #[case::missing(Some(Finding::Missing), "Choose ffmpeg…", Answer::ChooseProgram)]
    #[case::fit(Some(Finding::Fit("ffmpeg".into())), "Choose another…", Answer::ChooseProgram)]
    #[cfg_attr(miri, ignore = "draws a window")]
    fn what_is_wrong_with_the_program_comes_with_a_way_out(
        #[case] finding: Option<Finding>,
        #[case] button: &str,
        #[case] expected: Answer,
    ) {
        let mut harness = Harness::new_ui_state(
            |ui, answer| program_state(ui, finding.as_ref(), answer),
            Answer::Undecided,
        );
        let commands: Vec<_> = harness.query_all_by_label("Copy").collect();
        for copy in &commands {
            copy.click();
        }
        drop(commands);
        harness.run();

        harness.get_by_label(button).click();
        harness.run();

        assert_eq!(*harness.state(), expected);
    }

    #[rstest]
    #[case("1:05", Some(65.0))]
    #[case(" 42 ", Some(42.0))]
    #[case("one", None)]
    fn times_can_be_typed(#[case] text: &str, #[case] expected: Option<f64>) {
        assert_eq!(seconds(text), expected);
    }
}

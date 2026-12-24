//! What the keyboard does.

use alloc::string::String;
use alloc::vec::Vec;

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};

use super::demos::Column;

/// Something a key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    OpenFolder,
    Connect,
    Refresh,
    Search,
    ToggleFinished,
    Sort(Column),
    Previous,
    Next,
    First,
    Last,
    NoPlayers,
    AllPlayers,
    TogglePrivate,
    Convert,
    Preview,
    Play,
    PreviousKill,
    NextKill,
    PreviousCountdown,
    NextCountdown,
    SkipBack,
    SkipAhead,
    FrameBack,
    FrameAhead,
    Slower,
    Faster,
    PreviousRequest,
    NextRequest,
    PreviousFinding,
    NextFinding,
    PreviousPlayer,
    NextPlayer,
    NextCamera,
    GlassWalls,
    PlayersThroughWalls,
    Names,
    ViewDirections,
    Textures,
    Models,
    Sound,
    TeamStatus,
    TeamWeapons,
    Hud,
    FollowKiller,
    FollowLiving,
    Settings,
    SectionBegin,
    SectionEnd,
    Export,
    PreviousTab,
    NextTab,
    MoveTabLeft,
    MoveTabRight,
    NewTab,
    CloseTab,
    ClearConsole,
    Help,
    Quit,
}

/// Where a key works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    Everywhere,
    Demos,
    Preview,
    Console,
}

impl Scope {
    const ALL: [Self; 4] = [Self::Everywhere, Self::Demos, Self::Preview, Self::Console];

    fn title(self) -> &'static str {
        match self {
            Self::Everywhere => "Everywhere",
            Self::Demos => "In a demos tab",
            Self::Preview => "In a preview",
            Self::Console => "In a console or stats feed",
        }
    }
}

impl Action {
    fn scope(self) -> Scope {
        match self {
            Self::Connect
            | Self::PreviousTab
            | Self::NextTab
            | Self::MoveTabLeft
            | Self::MoveTabRight
            | Self::NewTab
            | Self::CloseTab
            | Self::Help
            | Self::Quit => Scope::Everywhere,
            Self::OpenFolder
            | Self::Refresh
            | Self::Search
            | Self::ToggleFinished
            | Self::Sort(_)
            | Self::Previous
            | Self::Next
            | Self::First
            | Self::Last
            | Self::NoPlayers
            | Self::AllPlayers
            | Self::TogglePrivate
            | Self::Convert
            | Self::Preview => Scope::Demos,
            Self::Play
            | Self::PreviousKill
            | Self::NextKill
            | Self::PreviousCountdown
            | Self::NextCountdown
            | Self::SkipBack
            | Self::SkipAhead
            | Self::FrameBack
            | Self::FrameAhead
            | Self::Slower
            | Self::Faster
            | Self::PreviousRequest
            | Self::NextRequest
            | Self::PreviousFinding
            | Self::NextFinding
            | Self::PreviousPlayer
            | Self::NextPlayer
            | Self::NextCamera
            | Self::GlassWalls
            | Self::PlayersThroughWalls
            | Self::Names
            | Self::Textures
            | Self::Models
            | Self::Sound
            | Self::TeamStatus
            | Self::TeamWeapons
            | Self::Hud
            | Self::FollowKiller
            | Self::FollowLiving
            | Self::Settings
            | Self::SectionBegin
            | Self::SectionEnd
            | Self::ViewDirections
            | Self::Export => Scope::Preview,
            Self::ClearConsole => Scope::Console,
        }
    }
}

/// Keys that widgets handle themselves.
const OTHER_KEYS: &[(Scope, &str, &str)] = &[
    (Scope::Everywhere, "Tab", "Move between buttons and fields"),
    (
        Scope::Everywhere,
        "Space",
        "Press the marked button or check mark",
    ),
    (Scope::Everywhere, "Enter", "Connect, or send a command"),
    (
        Scope::Everywhere,
        "Esc",
        "Close a window or the completions",
    ),
    (
        Scope::Preview,
        "W A S D",
        "Fly the camera, faster with Shift",
    ),
    (Scope::Preview, "E, Q", "Fly up and down"),
    (Scope::Console, "Up, Down", "Earlier and later commands"),
    (Scope::Console, "Tab", "Take the marked completion"),
];

const fn command(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::COMMAND, key)
}

const fn plain(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::NONE, key)
}

const fn shifted(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::SHIFT, key)
}

/// Every shortcut with what it does. One with `Shift` stands before the same one without it, which would
/// otherwise take its key press.
pub(crate) const SHORTCUTS: &[(Action, KeyboardShortcut, &str)] = &[
    (Action::OpenFolder, command(Key::O), "Open a folder"),
    (Action::Connect, command(Key::K), "Connect to a server"),
    (Action::Refresh, plain(Key::F5), "Refresh the list"),
    (Action::Refresh, command(Key::R), "Refresh the list"),
    (Action::Search, command(Key::F), "Search map or player"),
    (
        Action::ToggleFinished,
        command(Key::U),
        "Show or hide unfinished recordings",
    ),
    (
        Action::Previous,
        plain(Key::ArrowUp),
        "Select the recording above",
    ),
    (
        Action::Next,
        plain(Key::ArrowDown),
        "Select the recording below",
    ),
    (
        Action::First,
        plain(Key::Home),
        "Select the first recording",
    ),
    (Action::Last, plain(Key::End), "Select the last recording"),
    (
        Action::Sort(Column::Start),
        command(Key::Num1),
        "Sort by start",
    ),
    (Action::Sort(Column::Map), command(Key::Num2), "Sort by map"),
    (
        Action::Sort(Column::Type),
        command(Key::Num3),
        "Sort by game type",
    ),
    (
        Action::Sort(Column::Length),
        command(Key::Num4),
        "Sort by length",
    ),
    (
        Action::Sort(Column::Size),
        command(Key::Num5),
        "Sort by size",
    ),
    (
        Action::Sort(Column::State),
        command(Key::Num6),
        "Sort by state",
    ),
    (
        Action::Sort(Column::Requested),
        command(Key::Num7),
        "Sort by requested",
    ),
    (
        Action::NoPlayers,
        KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::A),
        "Choose no player",
    ),
    (Action::AllPlayers, command(Key::A), "Choose all players"),
    (
        Action::TogglePrivate,
        command(Key::T),
        "Include or leave out team chat and tells",
    ),
    (Action::Convert, command(Key::E), "Export demos (.dm_91)"),
    (Action::Preview, command(Key::P), "Preview the recording"),
    (Action::Play, plain(Key::Space), "Play or pause"),
    (
        Action::PreviousKill,
        shifted(Key::ArrowLeft),
        "Previous kill",
    ),
    (Action::NextKill, shifted(Key::ArrowRight), "Next kill"),
    (
        Action::PreviousCountdown,
        plain(Key::PageUp),
        "Previous match or round countdown",
    ),
    (
        Action::NextCountdown,
        plain(Key::PageDown),
        "Next match or round countdown",
    ),
    (Action::SkipBack, plain(Key::ArrowLeft), "5 seconds back"),
    (Action::SkipAhead, plain(Key::ArrowRight), "5 seconds ahead"),
    (Action::FrameBack, plain(Key::Comma), "One frame back"),
    (Action::FrameAhead, plain(Key::Period), "One frame ahead"),
    (Action::Slower, plain(Key::Minus), "Slower"),
    (Action::Faster, plain(Key::Plus), "Faster"),
    (Action::Faster, plain(Key::Equals), "Faster"),
    (Action::PreviousRequest, shifted(Key::R), "Previous request"),
    (Action::NextRequest, plain(Key::R), "Next request"),
    (Action::PreviousFinding, shifted(Key::F), "Previous finding"),
    (Action::NextFinding, plain(Key::F), "Next finding"),
    (
        Action::PreviousPlayer,
        plain(Key::ArrowUp),
        "Follow the player above",
    ),
    (
        Action::NextPlayer,
        plain(Key::ArrowDown),
        "Follow the player below",
    ),
    (Action::NextCamera, plain(Key::C), "Change the camera"),
    (Action::GlassWalls, plain(Key::X), "See-through walls"),
    (
        Action::PlayersThroughWalls,
        plain(Key::H),
        "Players through walls",
    ),
    (Action::Names, plain(Key::N), "Names"),
    (Action::ViewDirections, plain(Key::L), "View directions"),
    (Action::Textures, plain(Key::T), "Textures"),
    (Action::Models, plain(Key::M), "Models"),
    (Action::Sound, plain(Key::V), "Sound"),
    (
        Action::TeamWeapons,
        shifted(Key::G),
        "Weapons and ammo in the team status",
    ),
    (Action::TeamStatus, plain(Key::G), "Team status"),
    (Action::Hud, plain(Key::U), "Change the head-up display"),
    (
        Action::FollowLiving,
        shifted(Key::K),
        "Else follow anyone alive",
    ),
    (Action::FollowKiller, plain(Key::K), "Follow killer"),
    (
        Action::Settings,
        plain(Key::P),
        "Show or hide picture and sound",
    ),
    (
        Action::SectionBegin,
        plain(Key::I),
        "Begin the section here",
    ),
    (Action::SectionEnd, plain(Key::O), "End the section here"),
    (Action::Export, command(Key::E), "Export a video or demos"),
    (
        Action::MoveTabLeft,
        KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::PageUp),
        "Move the tab to the left",
    ),
    (
        Action::MoveTabRight,
        KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::PageDown),
        "Move the tab to the right",
    ),
    (
        Action::PreviousTab,
        command(Key::PageUp),
        "Show the tab to the left",
    ),
    (
        Action::NextTab,
        command(Key::PageDown),
        "Show the tab to the right",
    ),
    (Action::NewTab, command(Key::N), "Open another demos tab"),
    (Action::CloseTab, command(Key::W), "Close the tab"),
    (Action::ClearConsole, command(Key::L), "Clear the tab"),
    (Action::Help, plain(Key::F1), "Show these shortcuts"),
    (Action::Quit, command(Key::Q), "Quit"),
];

/// Whether a shortcut of the action was pressed. The key press is used up by this.
pub(crate) fn pressed(context: &egui::Context, action: Action) -> bool {
    SHORTCUTS
        .iter()
        .filter(|(of, ..)| *of == action)
        .any(|(_, shortcut, _)| context.input_mut(|input| input.consume_shortcut(shortcut)))
}

/// The keys of an action as the user knows them.
pub(crate) fn keys(context: &egui::Context, action: Action) -> String {
    SHORTCUTS
        .iter()
        .filter(|(of, ..)| *of == action)
        .map(|(_, shortcut, _)| context.format_shortcut(shortcut))
        .collect::<Vec<_>>()
        .join(" or ")
}

/// The places, the current one first.
fn order(current: Scope) -> impl Iterator<Item = Scope> {
    core::iter::once(current).chain(
        Scope::ALL
            .into_iter()
            .filter(move |&scope| scope != current),
    )
}

/// All shortcuts by the place they work in, those of the shown tab first.
pub(crate) fn overview(ui: &mut egui::Ui, current: Scope) {
    for scope in order(current) {
        ui.strong(scope.title());
        egui::Grid::new(scope.title())
            .striped(true)
            .min_col_width(150.0)
            .show(ui, |ui| {
                for (action, shortcut, description) in SHORTCUTS {
                    if action.scope() == scope {
                        ui.monospace(ui.ctx().format_shortcut(shortcut));
                        ui.label(*description);
                        ui.end_row();
                    }
                }
                for (of, key, description) in OTHER_KEYS {
                    if *of == scope {
                        ui.monospace(*key);
                        ui.label(*description);
                        ui.end_row();
                    }
                }
            });
        ui.add_space(10.0);
    }
}

#[cfg(test)]
mod shortcuts_tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_shortcuts_of_the_shown_tab_come_first() {
        let ordered: Vec<Scope> = order(Scope::Preview).collect();

        assert_eq!(
            ordered,
            [
                Scope::Preview,
                Scope::Everywhere,
                Scope::Demos,
                Scope::Console
            ]
        );
    }
}

//! What the user looks at: the time, the camera and what is followed.

use alloc::borrow::Cow;
use alloc::vec::Vec;
use core::time::Duration;

use glam::Vec3;
use ql_sqx::scene::{Marker, MarkerKind, Player, Replay, Scene};

use super::audio::Announcer;
use super::camera::View;
use super::follow;
use super::hud::Hud;
use super::moments::{self, Choice};
use super::playback::Playback;
use super::renderer::Look;
use super::roster::{self, Order};
use super::section::Section;
use super::talk::Talk;

/// A jump goes this long before what it aims at.
pub(super) const LEAD: Duration = Duration::from_secs(2);
/// Jumping backward while playing would otherwise find the same place again.
const SAME_PLACE: Duration = Duration::from_millis(500);
/// How far the free camera flies in a second.
const FLIGHT: f32 = 600.0;
const FAST: f32 = 3.0;

/// How the camera moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Camera {
    /// Through the eyes of the followed player.
    Eyes,
    /// Behind the followed player.
    Chase,
    /// Wherever the user flies it.
    Free,
}

impl Camera {
    pub(super) const ALL: [Self; 3] = [Self::Eyes, Self::Chase, Self::Free];

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Eyes => "First person",
            Self::Chase => "Chase",
            Self::Free => "Free",
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Eyes => Self::Chase,
            Self::Chase => Self::Free,
            Self::Free => Self::Eyes,
        }
    }
}

/// Which way the keys fly the camera, each from -1 to 1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Flight {
    pub(super) forward: f32,
    pub(super) right: f32,
    pub(super) up: f32,
    pub(super) fast: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    Back,
    Ahead,
}

#[derive(Debug, Clone)]
pub(super) struct Viewer {
    pub(super) playback: Playback,
    /// Whether playing jumps over the pauses of the game.
    pub(super) skip_pauses: bool,
    pub(super) camera: Camera,
    pub(super) followed: Option<u8>,
    /// Whether the view goes to the killer after the followed player died.
    pub(super) follow_killer: bool,
    /// Whether, without a killer to go to, the view goes to anyone alive.
    pub(super) follow_living: bool,
    /// How long the view stays with a player who died before it goes on.
    pub(super) follow_delay: Duration,
    /// The player the view is with instead of the followed player.
    stand_in: Option<u8>,
    /// Where the camera was last, which the free camera goes on from.
    pub(super) view: View,
    pub(super) look: Look,
    pub(super) names: bool,
    /// Lines that show where the players look.
    pub(super) view_directions: bool,
    /// Health and armor of both teams in the upper corners of the picture.
    pub(super) team_status: bool,
    /// Score and clock at the top of the picture.
    pub(super) scoreboard: bool,
    /// Whether the team status also tells the weapons held and their ammunition.
    pub(super) team_weapons: bool,
    /// What the picture tells about the followed player.
    pub(super) hud: Hud,
    pub(super) sound: bool,
    /// How loud, from 0 to 1.
    pub(super) volume: f32,
    pub(super) announcer: Announcer,
    /// The moments marked on the time line and listed beside the picture.
    pub(super) choice: Choice,
    pub(super) talk: Talk,
    pub(super) order: Order,
    pub(super) section: Section,
}

/// Whether a player takes part in a kill.
pub(super) fn concerns(marker: &Marker, client: u8) -> bool {
    match &marker.kind {
        MarkerKind::Kill {
            victim_client,
            killer_client,
            ..
        } => *victim_client == client || *killer_client == Some(client),
        _ => false,
    }
}

impl Viewer {
    /// Starts above the map, with the eyes on the first player as soon as there is one.
    pub(super) fn new(
        length: Duration,
        first: &Scene,
        bounds: Option<([f32; 3], [f32; 3])>,
    ) -> Self {
        let above = bounds.map_or_else(View::default, |(low, high)| {
            let (low, high) = (Vec3::from(low), Vec3::from(high));
            let middle = (low + high) / 2.0;
            let size = (high - low).max_element();
            View {
                eye: middle + Vec3::new(-0.6 * size, 0.0, 0.7 * size),
                pitch: 50.0,
                yaw: 0.0,
            }
        });
        Self {
            playback: Playback::new(length),
            skip_pauses: false,
            camera: Camera::Eyes,
            followed: first.players.first().map(|player| player.client),
            follow_killer: false,
            follow_living: false,
            follow_delay: follow::DEFAULT_DELAY,
            stand_in: None,
            view: above,
            look: Look {
                glass_walls: false,
                players_through_walls: true,
                textures: true,
                models: true,
            },
            names: true,
            view_directions: true,
            team_status: true,
            scoreboard: true,
            team_weapons: false,
            hud: Hud::default(),
            sound: true,
            volume: 0.5,
            announcer: Announcer::default(),
            choice: Choice::default(),
            talk: Talk::default(),
            order: Order {
                teams: true,
                alive_first: true,
            },
            section: Section::default(),
        }
    }

    pub(super) fn follow(&mut self, client: u8) {
        self.followed = Some(client);
        self.stand_in = None;
        if self.camera == Camera::Free {
            self.camera = Camera::Eyes;
        }
    }

    pub(super) fn next_camera(&mut self) {
        self.camera = self.camera.next();
    }

    /// Follows the player above or below the followed one in the list, passing over those who are
    /// not in the picture.
    pub(super) fn follow_neighbor(&mut self, scene: &Scene, way: Way) {
        let listed: Vec<u8> = roster::roster(scene, self.order)
            .iter()
            .map(|entry| entry.client)
            .collect();
        let there = |client: &u8| scene.players.iter().any(|player| player.client == *client);
        let position = listed
            .iter()
            .position(|&client| Some(client) == self.followed);
        let (before, after) = match position {
            Some(position) => (&listed[..position], &listed[position + 1..]),
            None => (&listed[..], &listed[..]),
        };
        let neighbor = match way {
            Way::Ahead => after.iter().chain(before).copied().find(there),
            Way::Back => before
                .iter()
                .rev()
                .chain(after.iter().rev())
                .copied()
                .find(there),
        };
        if let Some(client) = neighbor {
            self.follow(client);
        }
    }

    /// The player the camera is with, if the camera is with one who is there.
    pub(super) fn companion<'a>(&self, scene: &'a Scene) -> Option<&'a Player> {
        let client = self.with()?;
        scene.players.iter().find(|player| player.client == client)
    }

    /// Whose view and ears the camera has: the followed player or one standing in, `None` with
    /// the free camera.
    pub(super) fn with(&self) -> Option<u8> {
        self.stand_in
            .or(self.followed)
            .filter(|_| self.camera != Camera::Free)
    }

    /// Moves the camera along with the player it is with, as `scene` shows the recording at the
    /// time of the playback. It stays where it was while that player is away.
    pub(super) fn look_at(&mut self, scene: &Scene, replay: &Replay) {
        self.followed = self
            .followed
            .or_else(|| scene.players.first().map(|player| player.client));
        self.stand_in = self.other_to_watch(scene, replay);
        let Some(player) = self.companion(scene) else {
            return;
        };
        let eye = Vec3::from(player.eye());
        self.view = match self.camera {
            Camera::Chase => View::chasing(eye, player.pitch, player.yaw),
            Camera::Eyes | Camera::Free => View {
                eye,
                pitch: player.pitch,
                yaw: player.yaw,
            },
        };
    }

    fn other_to_watch(&self, scene: &Scene, replay: &Replay) -> Option<u8> {
        let followed = self.followed.filter(|_| self.follow_killer)?;
        let time = self.playback.time;
        let then = |at| {
            if at == time {
                Cow::Borrowed(scene)
            } else {
                Cow::Owned(replay.scene(at))
            }
        };
        let alive = |client, at| {
            then(at)
                .players
                .iter()
                .any(|player| player.client == client && player.alive)
        };
        let otherwise = |at| follow::successor(&then(at), followed).filter(|_| self.follow_living);
        let delay = self.follow_delay;
        follow::stand_in(replay.markers(), followed, time, delay, alive, otherwise)
    }

    /// Turns the free camera, which takes over from where the camera is.
    pub(super) fn turn(&mut self, right: f32, down: f32) {
        self.camera = Camera::Free;
        self.view = self.view.turned(right, down);
    }

    pub(super) fn fly(&mut self, flight: Flight, passed: Duration) {
        if (flight.forward, flight.right, flight.up) == (0.0, 0.0, 0.0) {
            return;
        }
        self.camera = Camera::Free;
        let speed = if flight.fast { FLIGHT * FAST } else { FLIGHT };
        let distance = speed * passed.as_secs_f32();
        self.view = self.view.moved(
            flight.forward * distance,
            flight.right * distance,
            flight.up * distance,
        );
    }

    /// The followed player, `None` with the free camera.
    pub(super) fn watched(&self) -> Option<u8> {
        self.followed.filter(|_| self.camera != Camera::Free)
    }

    /// Goes to the previous or next of these places.
    pub(super) fn jump(&mut self, mut places: impl Iterator<Item = Duration>, way: Way) {
        let now = self.playback.time;
        let target = match way {
            Way::Ahead => places.filter(|&place| place > now).min(),
            Way::Back => places
                .by_ref()
                .filter(|&place| place + SAME_PLACE < now)
                .max(),
        };
        if let Some(target) = target {
            self.playback.seek(target);
        }
    }

    /// Goes to a kill of the followed player, or to any kill with the free camera.
    pub(super) fn jump_to_kill(&mut self, markers: &[Marker], way: Way) {
        let followed = self.watched();
        let kills = markers
            .iter()
            .filter(|marker| moments::is_frag(&marker.kind))
            .filter(|marker| followed.is_none_or(|client| concerns(marker, client)))
            .map(|marker| marker.at.saturating_sub(LEAD));
        self.jump(kills, way);
    }

    /// Goes to the previous or next countdown of a round or of the match.
    pub(super) fn jump_to_countdown(&mut self, markers: &[Marker], way: Way) {
        self.jump(moments::countdowns(markers), way);
    }
}

#[cfg(test)]
mod viewer_tests {
    use alloc::vec;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;
    use crate::preview::test_scenes;

    const SECOND: Duration = Duration::from_secs(1);

    fn scene(clients: &[u8]) -> Scene {
        Scene {
            players: clients
                .iter()
                .map(|&client| test_scenes::player(client))
                .collect(),
            ..Scene::default()
        }
    }

    fn viewer(clients: &[u8]) -> Viewer {
        Viewer::new(SECOND * 100, &scene(clients), Some(([0.0; 3], [100.0; 3])))
    }

    #[test]
    fn it_starts_with_the_first_player_who_appears() {
        let with = viewer(&[3, 5]);
        let mut later = viewer(&[]);
        later.look_at(&scene(&[]), &Replay::default());
        assert!(later.view.eye.z > 100.0);

        later.look_at(&scene(&[4, 6]), &Replay::default());

        assert_eq!((with.camera, with.followed), (Camera::Eyes, Some(3)));
        assert_eq!((later.camera, later.followed), (Camera::Eyes, Some(4)));
        assert_eq!(later.view.eye, Vec3::new(160.0, 0.0, 26.0));
    }

    #[rstest]
    #[case::next(3, Way::Ahead, 5)]
    #[case::around(5, Way::Ahead, 1)]
    #[case::previous(3, Way::Back, 1)]
    #[case::around_backward(1, Way::Back, 5)]
    fn players_are_followed_one_after_the_other(
        #[case] from: u8,
        #[case] way: Way,
        #[case] expected: u8,
    ) {
        let mut viewer = viewer(&[1, 3, 5]);
        viewer.follow(from);

        viewer.follow_neighbor(&scene(&[1, 3, 5]), way);

        assert_eq!(viewer.followed, Some(expected));
    }

    #[test]
    fn a_killer_standing_in_has_the_camera_but_the_followed_player_stays_chosen() {
        let mut viewer = viewer(&[0, 1]);
        let scene = scene(&[0, 1]);
        viewer.stand_in = Some(1);

        let companion = viewer.companion(&scene).map(|player| player.client);

        assert_eq!(companion, Some(1));
        assert_eq!((viewer.with(), viewer.watched()), (Some(1), Some(0)));
        viewer.follow(0);
        assert_eq!(viewer.with(), Some(0));
    }

    #[test]
    fn flying_leaves_the_player_where_the_camera_is() {
        let mut viewer = viewer(&[0]);
        let scene = scene(&[0]);
        viewer.look_at(&scene, &Replay::default());
        let eyes = viewer.view.eye;
        viewer.fly(Flight::default(), SECOND);
        assert_eq!(viewer.camera, Camera::Eyes);

        viewer.fly(
            Flight {
                up: 1.0,
                ..Flight::default()
            },
            SECOND,
        );
        viewer.look_at(&scene, &Replay::default());

        assert_eq!(viewer.camera, Camera::Free);
        assert_eq!(viewer.view.eye, eyes + Vec3::Z * FLIGHT);
    }

    #[test]
    fn jumps_go_to_shortly_before_the_kills_of_the_followed_player() {
        let markers: Vec<Marker> = vec![
            test_scenes::kill(10, 1, 0),
            test_scenes::kill(20, 2, 1),
            test_scenes::kill(30, 0, 2),
        ];
        let mut viewer = viewer(&[0, 1, 2]);
        let mut jumped = |way| {
            viewer.jump_to_kill(&markers, way);
            viewer.playback.time
        };

        assert_eq!(jumped(Way::Ahead), SECOND * 8);
        assert_eq!(jumped(Way::Ahead), SECOND * 28);
        assert_eq!(jumped(Way::Ahead), SECOND * 28);
        assert_eq!(jumped(Way::Back), SECOND * 8);
        viewer.camera = Camera::Free;
        viewer.jump_to_kill(&markers, Way::Ahead);
        assert_eq!(viewer.playback.time, SECOND * 18);
    }
}

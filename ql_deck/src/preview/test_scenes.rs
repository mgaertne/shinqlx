//! Invented players and kills for the tests of the preview.

use core::time::Duration;

use ql_sqx::scene::{Animation, Marker, MarkerKind, Player, Scene};
use ql_sqx::{Team, Weapon};

use super::viewer::Viewer;

pub(super) fn player(client: u8) -> Player {
    Player {
        client,
        name: alloc::format!("Player {client}"),
        colored_name: alloc::format!("Player {client}"),
        team: Team::Red,
        position: [f32::from(client) * 40.0, 0.0, 0.0],
        velocity: [0.0; 3],
        pitch: 0.0,
        yaw: 0.0,
        eye_height: 26.0,
        health: 100,
        armor: 50,
        weapon: Some(Weapon::Railgun),
        ammo: Some(10),
        full_ammo: Some(25),
        alive: true,
        firing: false,
        hidden: false,
        model: "sarge".into(),
        legs: Animation::default(),
        torso: Animation::default(),
        direction: 0,
        weapon_held_for: Duration::ZERO,
        arsenal: Vec::new(),
        powerups: Vec::new(),
    }
}

/// A viewer as a preview starts with one.
pub(super) fn viewer() -> Viewer {
    Viewer::new(Duration::from_secs(90), &Scene::default(), None)
}

pub(super) fn marker(second: u64, kind: MarkerKind) -> Marker {
    Marker {
        at: Duration::from_secs(second),
        kind,
    }
}

pub(super) fn kill(second: u64, killer: u8, victim: u8) -> Marker {
    marker(
        second,
        MarkerKind::Kill {
            victim: player(victim).name,
            killer: Some(player(killer).name),
            victim_client: victim,
            killer_client: Some(killer),
            means: None,
        },
    )
}

//! Which sound files of the game belong to an effect.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;

use ql_sqx::Weapon;
use ql_sqx::scene::{Effect, Fall, Ground, Occurrence, Surface};

/// The player model whose voice speaks for those without their own.
const SUBSTITUTE: &str = "sarge";
/// Two equal sounds this close together are heard as one.
const PAUSE: Duration = Duration::from_millis(60);
/// How long the hum of the lightning gun is left alone before it starts again.
const HUM: Duration = Duration::from_millis(500);

/// A sound to play.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Cue {
    /// The files that can give the sound, without ending; the first one that exists is played.
    pub(super) names: Vec<String>,
    pub(super) loudness: f32,
    /// How long until the same sound of the same player can begin again.
    pub(super) pause: Duration,
    /// Whether it is heard alike everywhere.
    pub(super) everywhere: bool,
}

impl Cue {
    fn of(name: impl Into<String>) -> Self {
        Self {
            names: Vec::from([name.into()]),
            loudness: 1.0,
            pause: PAUSE,
            everywhere: false,
        }
    }

    fn quiet(self, loudness: f32) -> Self {
        Self { loudness, ..self }
    }
}

/// One of `count` numbered variants, the same every time the recording is played.
fn variant(occurrence: &Occurrence, count: u32) -> u32 {
    let mixed = occurrence.at.as_millis() / 25 + u128::from(occurrence.client.unwrap_or_default());
    u32::try_from(mixed % u128::from(count)).unwrap_or_default() + 1
}

/// A sound in the voice of a player model.
fn voice(model: &str, name: &str) -> Cue {
    let model = model
        .split('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let names = [model.as_str(), SUBSTITUTE]
        .into_iter()
        .filter(|model| !model.is_empty())
        .map(|model| format!("sound/player/{model}/{name}"))
        .collect();
    Cue {
        names,
        ..Cue::of("")
    }
}

fn fired(occurrence: &Occurrence, weapon: Weapon) -> Option<Cue> {
    let numbered = |stem: &str| {
        let number = variant(occurrence, 4);
        format!("{stem}{number}b")
    };
    let name: String = match weapon {
        Weapon::Gauntlet => "melee/fstatck".into(),
        Weapon::Machinegun => numbered("machinegun/machgf"),
        Weapon::HeavyMachinegun => numbered("hmg/machgf"),
        Weapon::Chaingun => numbered("vulcan/vulcanf"),
        Weapon::Shotgun => "shotgun/sshotf1b".into(),
        Weapon::GrenadeLauncher => "grenade/grenlf1a".into(),
        Weapon::RocketLauncher => "rocket/rocklf1a".into(),
        Weapon::LightningGun => "lightning/lg_hum".into(),
        Weapon::Railgun => "railgun/railgf1a".into(),
        Weapon::Plasmagun => "plasma/hyprbf1a".into(),
        Weapon::Bfg => "bfg/bfg_fire".into(),
        Weapon::GrapplingHook => "grapple/grfire".into(),
        Weapon::Nailgun => "nailgun/wnalfire".into(),
        Weapon::ProximityLauncher => "proxmine/wstbfire".into(),
        _ => return None,
    };
    let cue = Cue::of(format!("sound/weapons/{name}"));
    Some(if weapon == Weapon::LightningGun {
        Cue { pause: HUM, ..cue }.quiet(0.7)
    } else {
        cue
    })
}

fn hit(occurrence: &Occurrence, weapon: Option<Weapon>, surface: Surface) -> Option<Cue> {
    let name: String = match weapon {
        Some(Weapon::RocketLauncher | Weapon::GrenadeLauncher | Weapon::Bfg) => {
            "rocket/rocklx1a".into()
        }
        Some(Weapon::Plasmagun | Weapon::Railgun) => "plasma/plasmx1a".into(),
        Some(Weapon::LightningGun) => match variant(occurrence, 3) {
            1 => "lightning/lg_hit".into(),
            number => format!("lightning/lg_hit{number}"),
        },
        // Bullets name no weapon; only those that miss are heard.
        None if surface != Surface::Flesh => {
            format!("machinegun/ric{}", variant(occurrence, 3))
        }
        _ => return None,
    };
    let loudness = if weapon.is_none() { 0.4 } else { 1.0 };
    Some(Cue::of(format!("sound/weapons/{name}")).quiet(loudness))
}

/// The sound of picking up an item of this kind.
fn item(kind: u32) -> Option<String> {
    let name = match kind {
        1 => "misc/ar1_pkup",
        2..=4 => "misc/ar2_pkup",
        5 => "items/s_health",
        6 => "items/n_health",
        7 => "items/l_health",
        8 => "items/m_health",
        9..=18 | 50..=52 | 54 => "misc/w_pkup",
        19..=26 | 40..=42 | 48 | 49 | 55 | 56 => "misc/am_pkup",
        27 | 28 | 37..=39 => "items/holdable",
        29 => "vo/quad_damage",
        30 => "vo/battlesuit",
        31 => "vo/haste",
        32 => "vo/invisibility",
        33 => "vo/regeneration",
        34 => "items/flight",
        43 => "items/scout",
        44 => "items/guard",
        45 => "items/damage",
        46 => "items/armorregen",
        57 => "items/key_silver",
        58 => "items/key_gold",
        _ => return None,
    };
    Some(format!("sound/{name}"))
}

/// A name of a sound as the bank knows it: without ending and without a slash in front.
pub(super) fn file_stem(name: &str) -> &str {
    let name = name.strip_prefix('/').unwrap_or(name);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// A sound the map or the server names. A name starting with `*` is meant in the voice of a player.
fn named(model: &str, name: &str) -> Cue {
    let name = file_stem(name);
    name.strip_prefix('*')
        .map_or_else(|| Cue::of(name), |own| voice(model, own))
}

/// The sound of an occurrence, whose player uses this model setting.
pub(super) fn cue(occurrence: &Occurrence, model: &str) -> Option<Cue> {
    let player = |name: &str| Cue::of(format!("sound/player/{name}"));
    let world = |name: &str| Cue::of(format!("sound/{name}"));
    let step = |kind: &str| {
        let number = variant(occurrence, 4);
        player(&format!("footsteps/{kind}{number}")).quiet(0.5)
    };
    Some(match &occurrence.effect {
        Effect::Fire(weapon) => fired(occurrence, *weapon)?,
        Effect::Impact(weapon, surface) => hit(occurrence, *weapon, *surface)?,
        Effect::Bounce => world(&format!(
            "weapons/grenade/hgrenb{}a",
            variant(occurrence, 2)
        )),
        Effect::Step(Ground::Metal) => step("clank"),
        Effect::Step(Ground::Water) => step("splash"),
        Effect::Step(Ground::Snow) => step("snow"),
        Effect::Step(Ground::Wood) => step("wood"),
        Effect::Step(_) => step("step"),
        Effect::Fall(Fall::Medium) => voice(model, "pain100_1"),
        Effect::Fall(Fall::Far) => voice(model, "fall1"),
        Effect::Fall(_) => player("land1"),
        Effect::Jump => voice(model, "jump1"),
        Effect::JumpPad => world("world/jumppad"),
        Effect::WaterEnter => player("watr_in"),
        Effect::WaterLeave => player("watr_out"),
        Effect::Dive => player("watr_un"),
        Effect::Surface => voice(model, "gasp"),
        Effect::Pain(health) => {
            let level = match health {
                ..25 => 25,
                25..50 => 50,
                50..75 => 75,
                _ => 100,
            };
            voice(model, &format!("pain{level}_1"))
        }
        Effect::Death(number) => voice(model, &format!("death{number}")),
        Effect::Drown => voice(model, "drown"),
        Effect::Gib => world(&format!("misc/electrogib_0{}", variant(occurrence, 4))),
        Effect::Pickup(kind) => Cue::of(item(*kind)?),
        Effect::Announced(kind) => Cue {
            everywhere: true,
            ..Cue::of(item(*kind)?)
        },
        Effect::Respawn => world("items/respawn1"),
        Effect::TeleportIn => world("world/telein"),
        Effect::TeleportOut => world("world/teleout"),
        Effect::ChangeWeapon => world("weapons/change").quiet(0.6),
        Effect::NoAmmo => world("weapons/noammo"),
        Effect::Taunt => voice(model, "taunt"),
        Effect::Sound(name) => named(model, name),
        Effect::Announcement(name) => Cue {
            everywhere: true,
            ..named(model, name)
        },
        _ => return None,
    })
}

#[cfg(test)]
mod cues_tests {
    use alloc::collections::BTreeSet;
    use alloc::vec;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    fn occurrence(effect: Effect) -> Occurrence {
        Occurrence {
            at: Duration::ZERO,
            client: Some(0),
            position: [0.0; 3],
            effect,
        }
    }

    #[test]
    fn every_weapon_that_shoots_has_sounds_of_its_own() {
        let sounds: BTreeSet<_> = (1..=15)
            .filter_map(Weapon::from_number)
            .filter(|&weapon| weapon != Weapon::Gauntlet)
            .filter_map(|weapon| cue(&occurrence(Effect::Fire(weapon)), "sarge"))
            .map(|cue| alloc::format!("{:?}", cue))
            .collect();

        assert_eq!(sounds.len(), 13);
    }

    #[test]
    fn hits_and_items_are_heard() {
        let heard = |effect| cue(&occurrence(effect), "sarge").is_some();

        for weapon in [
            Some(Weapon::RocketLauncher),
            Some(Weapon::Plasmagun),
            Some(Weapon::LightningGun),
            None,
        ] {
            assert!(heard(Effect::Impact(weapon, Surface::Wall)), "{weapon:?}");
        }
        assert!(!heard(Effect::Impact(None, Surface::Flesh)));
        for kind in 1..=58 {
            let silent = matches!(kind, 35 | 36 | 47 | 53);
            assert_eq!(heard(Effect::Pickup(kind)), !silent, "item {kind}");
        }
    }

    #[rstest]
    #[case::shot(Effect::Fire(Weapon::Railgun), &["sound/weapons/railgun/railgf1a"])]
    #[case::variant(Effect::Fire(Weapon::Machinegun), &["sound/weapons/machinegun/machgf1b"])]
    #[case::hurt(Effect::Pain(30), &["sound/player/keel/pain50_1", "sound/player/sarge/pain50_1"])]
    #[case::pickup(Effect::Pickup(8), &["sound/items/m_health"])]
    #[case::map_sound(Effect::Sound("sound/world/bell.wav".into()), &["sound/world/bell"])]
    #[case::slash_in_front(
        Effect::Sound("/sound/world/fan4.wav".into()),
        &["sound/world/fan4"]
    )]
    #[case::own_voice(
        Effect::Sound("*falling1.wav".into()),
        &["sound/player/keel/falling1", "sound/player/sarge/falling1"]
    )]
    fn effects_have_their_files(#[case] effect: Effect, #[case] expected: &[&str]) {
        let cue = cue(&occurrence(effect), "Keel/bright").expect("heard");

        assert_eq!(cue.names, expected);
    }

    #[rstest]
    #[case::bullet_into_a_player(Effect::Impact(None, Surface::Flesh))]
    #[case::unknown_item(Effect::Pickup(0))]
    fn some_effects_are_silent(#[case] effect: Effect) {
        assert_eq!(cue(&occurrence(effect), ""), None);
    }

    #[test]
    fn a_player_without_model_speaks_with_the_substitute() {
        assert_eq!(voice("", "jump1").names, vec!["sound/player/sarge/jump1"]);
    }
}

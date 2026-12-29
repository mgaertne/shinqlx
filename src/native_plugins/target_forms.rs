//! Every command of the native plugins that takes a player understands the same four forms: the
//! client ID, the Steam ID, a part of the name and `id:<number>`.

use rstest::rstest;
use shinqlx_plugin_api::testing::MemoryHost;
use shinqlx_plugin_api::{Channel, ClientId, PlayerInfo, Plugin, Team};

use super::ban::Ban;
use super::essentials::Essentials;
use super::permission::Permission;
use super::silence::Silence;

const ADMIN_SLOT: ClientId = ClientId::new(1);

fn server() -> MemoryHost {
    let host = MemoryHost::default()
        .with_cvar("qlx_commandPrefix", "!")
        .with_cvar("qlx_owner", "76561198000000009")
        .with_player(PlayerInfo::new(
            ADMIN_SLOT,
            "Admin",
            76_561_198_000_000_001,
            Team::Red,
        ))
        .with_player(PlayerInfo::new(
            ClientId::new(2),
            "^3Ada^7",
            76_561_198_000_000_002,
            Team::Blue,
        ))
        .with_player(PlayerInfo::new(
            ClientId::new(3),
            "Bob",
            76_561_198_000_000_003,
            Team::Blue,
        ))
        .with_text("minqlx:players:76561198000000001:permission", "5");
    Ban::default().init(&host);
    Silence::default().init(&host);
    Permission::default().init(&host);
    Essentials::default().init(&host);
    host
}

#[rstest]
fn a_player_is_named_in_every_form_by_every_command(
    #[values(
        "!slap {}",
        "!slay {}",
        "!kick {}",
        "!mute {}",
        "!unmute {}",
        "!switch {} Bob",
        "!ban {} 1 day",
        "!unban {}",
        "!checkban {}",
        "!forgive {}",
        "!silence {} 1 day",
        "!unsilence {}",
        "!checksilence {}",
        "!setperm {} 1",
        "!getperm {}",
        "!seen {}",
        "!id {}"
    )]
    template: &str,
    #[values("2", "Ada", "ada", "id:2", "76561198000000002")] target: &str,
) {
    let host = server();

    let run = host
        .run_command(ADMIN_SLOT, Channel::Chat, &template.replace("{}", target))
        .expect("the command should run");

    let answers: Vec<String> = run.replies.into_iter().chain(host.tell_texts()).collect();
    assert!(
        answers.iter().all(
            |answer| !["Invalid", "Sorry, but", "did not answer", "Usage"]
                .iter()
                .any(|complaint| answer.contains(complaint))
        ),
        "{template} with {target}: {answers:?}"
    );
}

use tap::TryConv;

use super::{
    GameEntity, GameItem,
    qagame::game_entity::entity_id_limit,
    types::{entityType_t, meansOfDeath_t},
};
use crate::domain::entity_control::{EntityChange, EntityControl};

/// Adapter of the entity control port: changes the entities of the running game, looked up on each
/// call.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct EngineEntityControl;

fn in_use_entities() -> impl Iterator<Item = GameEntity> {
    (0..entity_id_limit())
        .filter_map(|i| (i as i32).try_conv::<GameEntity>().ok())
        .filter(|game_entity| game_entity.in_use())
}

impl EntityControl for EngineEntityControl {
    fn apply(&self, entity_id: i32, change: EntityChange) -> bool {
        let Some(mut game_entity) = entity_id
            .try_conv::<GameEntity>()
            .ok()
            .filter(|game_entity| match change {
                EntityChange::Free | EntityChange::Move(_) => game_entity.in_use(),
                EntityChange::ReplaceItem(_) => {
                    game_entity.in_use() && game_entity.is_game_item(entityType_t::ET_ITEM)
                }
                EntityChange::Slay(_) => game_entity.get_game_client().is_ok(),
            })
        else {
            return false;
        };

        match change {
            EntityChange::Free => game_entity.free_entity(),
            EntityChange::Move(position) => {
                game_entity.set_origin(position);
                return game_entity.link();
            }
            EntityChange::ReplaceItem(item_id) => game_entity.replace_item(item_id),
            EntityChange::Slay(means_of_death) => {
                if game_entity.get_health() > 0
                    && let Ok(means_of_death) = means_of_death.try_conv::<meansOfDeath_t>()
                {
                    game_entity.slay_with_mod(means_of_death);
                }
            }
        }
        true
    }

    fn remove_dropped_items(&self) {
        let dropped_items =
            in_use_entities().filter(|entity| entity.has_flags() && entity.is_dropped_item());
        for mut game_entity in dropped_items {
            game_entity.free_entity();
        }
    }

    fn destroy_kamikaze_timers(&self) {
        let mut entities: Vec<GameEntity> = in_use_entities().collect();

        let dead_clients = entities
            .iter()
            .filter(|&game_entity| game_entity.get_health() <= 0)
            .filter_map(|game_entity| game_entity.get_game_client().ok());
        for mut game_client in dead_clients {
            game_client.remove_kamikaze_flag();
        }

        for game_entity in &mut entities {
            if game_entity.is_kamikaze_timer() {
                game_entity.free_entity();
            }
        }
    }

    fn set_weapon_respawn_time(&self, respawn_time: i32) {
        let respawning_weapons = in_use_entities().filter(GameEntity::is_respawning_weapon);
        for mut game_entity in respawning_weapons {
            game_entity.set_respawn_time(respawn_time);
        }
    }

    fn spawn(&self, vars: &[(String, String)]) -> bool {
        GameEntity::spawn_from_vars(vars)
    }

    #[cfg_attr(
        test,
        allow(
            irrefutable_let_patterns,
            reason = "the mocked item converts infallibly"
        )
    )]
    fn spawn_item(&self, item_id: i32, position: [i32; 3]) {
        if let Ok(mut game_item) = item_id.try_conv::<GameItem>() {
            game_item.spawn((position[0], position[1], position[2]));
        }
    }
}

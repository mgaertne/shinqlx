use tap::TryConv;

use super::{GameEntity, GameItem};
use crate::{
    domain::entities::{Entities, EntityView},
    engine::qagame::game_entity::entity_id_limit,
};

/// Adapter of the entities port: the entities of the running game, looked up on each call.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct EngineEntities;

impl Entities for EngineEntities {
    fn limit(&self) -> u32 {
        entity_id_limit()
    }

    fn entity(&self, entity_id: i32) -> Option<EntityView> {
        entity_id
            .try_conv::<GameEntity>()
            .ok()
            .map(|game_entity| EntityView {
                id: game_entity.get_entity_id(),
                classname: game_entity.get_classname().into_owned(),
                entity_type: game_entity.get_entity_type(),
                origin: game_entity.get_origin(),
                in_use: game_entity.in_use(),
            })
    }

    fn targetting(&self, entity_id: i32) -> Vec<u32> {
        entity_id
            .try_conv::<GameEntity>()
            .map_or_else(|_| vec![], |entity| entity.get_targetting_entity_ids())
    }

    fn item_count(&self) -> i32 {
        GameItem::get_num_items()
    }

    fn item_classname(&self, item_id: i32) -> Option<String> {
        item_id
            .try_conv::<GameItem>()
            .ok()
            .map(|game_item| game_item.get_classname().into_owned())
    }
}

#[cfg(test)]
mod engine_entities_tests {
    use mockall::predicate;
    use pretty_assertions::assert_eq;

    use super::{EngineEntities, Entities};
    use crate::{
        domain::entities::{ENTITY_TYPE_ITEM, EntityView},
        engine::types::{MAX_GENTITIES, entityType_t},
        test_prelude::*,
    };

    #[test]
    fn the_item_type_matches_the_engine() {
        assert_eq!(ENTITY_TYPE_ITEM, entityType_t::ET_ITEM as i32);
    }

    #[test]
    #[serial]
    fn the_limit_covers_all_entities_in_tests() {
        assert_eq!(EngineEntities.limit(), MAX_GENTITIES);
    }

    #[test]
    #[serial]
    fn an_entity_is_read_completely() {
        let from_ctx = MockGameEntity::from_context();
        from_ctx.expect().with(predicate::eq(42)).returning(|_| {
            let mut mock_game_entity = MockGameEntity::new();
            mock_game_entity.expect_get_entity_id().return_const(42);
            mock_game_entity
                .expect_get_classname()
                .returning(|| "item_armor_body".into());
            mock_game_entity
                .expect_get_entity_type()
                .return_const(entityType_t::ET_ITEM as i32);
            mock_game_entity
                .expect_get_origin()
                .return_const([1.0, 2.0, 3.0]);
            mock_game_entity.expect_in_use().return_const(true);
            mock_game_entity
                .expect_get_targetting_entity_ids()
                .return_const(vec![7]);
            mock_game_entity
        });

        assert_eq!(
            EngineEntities.entity(42),
            Some(EntityView {
                id: 42,
                classname: "item_armor_body".to_owned(),
                entity_type: ENTITY_TYPE_ITEM,
                origin: [1.0, 2.0, 3.0],
                in_use: true,
            })
        );
        assert_eq!(EngineEntities.targetting(42), [7]);
    }
}

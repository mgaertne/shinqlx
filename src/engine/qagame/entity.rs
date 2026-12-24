use core::{
    ffi::{c_char, c_int},
    hint::cold_path,
    sync::atomic::{AtomicUsize, Ordering},
};

use arc_swap::ArcSwapOption;
use detour::{Function, TypedDetour};
use log::error;
use tap::{Conv, TapFallible, TapOptional};

use crate::engine::{
    InitError, QuakeLiveEngine,
    callbacks::EntityCallbacks,
    patterns::{GameFunction, QuakeLiveSymbol},
    qagame::{spawn_vars, stats_feed},
    symbols::function_at,
    types::{entity_event_t, gentity_s, gentity_t, trace_t, vec3_t},
};
#[cfg(test)]
use crate::engine::{mock_quake_functions, test_helpers};

pub(crate) trait GameAddEvent<T: AsMut<gentity_t>, U: Into<c_int>> {
    fn game_add_event(&self, game_entity: T, event: entity_event_t, event_param: U);
}

impl<T: AsMut<gentity_t>, U: Into<c_int>> GameAddEvent<T, U> for QuakeLiveEngine {
    fn game_add_event(&self, mut game_entity: T, event: entity_event_t, event_param: U) {
        let event_param_param = event_param.conv::<c_int>();
        let _ = self
            .g_addevent_orig()
            .tap_ok(|original_func| original_func(game_entity.as_mut(), event, event_param_param));
    }
}

#[cfg(test)]
mod game_add_event_quake_live_engine_tests {
    use core::sync::atomic::Ordering;

    use super::{
        GameAddEvent, QuakeLiveEngine,
        mock_quake_functions::{G_AddEvent, G_AddEvent_context},
        test_helpers,
    };
    use crate::{
        engine::types::{GEntityBuilder, entity_event_t},
        test_prelude::{MockGameEntity, serial},
    };

    #[test]
    fn game_add_event_with_no_original_function_set() {
        let mock_gentity = MockGameEntity::default();

        let quake_engine = test_helpers::default_quake_engine();

        quake_engine.game_add_event(mock_gentity, entity_event_t::EV_LIGHTNING_DISCHARGE, 1);
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn game_add_event_with_valid_original_function() {
        let mut mock_game_entity = MockGameEntity::default();
        mock_game_entity.expect_as_mut().returning(|| {
            GEntityBuilder::default()
                .build()
                .expect("this should not happen")
        });

        let g_add_event_ctx = G_AddEvent_context();
        g_add_event_ctx
            .expect()
            .withf(|&ent, &event, &parm| {
                !ent.is_null() && event == entity_event_t::EV_KAMIKAZE && parm == 42
            })
            .times(1);

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };
        quake_engine
            .vm_functions
            .entity
            .g_addevent_orig
            .store(G_AddEvent as *const () as usize, Ordering::Release);

        quake_engine.game_add_event(mock_game_entity, entity_event_t::EV_KAMIKAZE, 42);
    }
}

pub(crate) trait FireWeaponOriginal {
    /// Lets the game module fire the weapon of the entity with the original function.
    fn fire_weapon(&self, ent: *mut gentity_t);
}

impl FireWeaponOriginal for QuakeLiveEngine {
    fn fire_weapon(&self, ent: *mut gentity_t) {
        self.vm_functions
            .entity
            .fire_weapon_detour
            .load()
            .as_ref()
            .tap_some(|detour| {
                detour.call(ent);
            });
    }
}

pub(crate) trait StatsMedalOriginal {
    /// Lets the game module build the `PLAYER_MEDAL` stats event with the original function.
    fn stats_medal(&self, ent: *mut gentity_t, medal: *const c_char, total: c_int);
}

impl StatsMedalOriginal for QuakeLiveEngine {
    fn stats_medal(&self, ent: *mut gentity_t, medal: *const c_char, total: c_int) {
        self.vm_functions
            .entity
            .stats_medal_detour
            .load()
            .as_ref()
            .tap_some(|detour| {
                detour.call(ent, medal, total);
            });
    }
}

pub(crate) trait StatsFlagStatusOriginal {
    /// Lets the game module build the `FLAG_STATUS` stats event with the original function.
    fn stats_flag_status(&self, team: c_int, status: c_int, carrier: *mut gentity_t);
}

impl StatsFlagStatusOriginal for QuakeLiveEngine {
    fn stats_flag_status(&self, team: c_int, status: c_int, carrier: *mut gentity_t) {
        self.vm_functions
            .entity
            .stats_flag_status_detour
            .load()
            .as_ref()
            .tap_some(|detour| {
                detour.call(team, status, carrier);
            });
    }
}

#[cfg(feature = "target-push-fix")]
pub(crate) trait SoundOriginal {
    /// Lets the game module send the sound of the entity to the clients with the original function.
    fn g_sound(&self, ent: *mut gentity_t, channel: c_int, sound_index: c_int);
}

#[cfg(feature = "target-push-fix")]
impl SoundOriginal for QuakeLiveEngine {
    fn g_sound(&self, ent: *mut gentity_t, channel: c_int, sound_index: c_int) {
        self.vm_functions
            .entity
            .g_sound_detour
            .load()
            .as_ref()
            .tap_some(|detour| {
                detour.call(ent, channel, sound_index);
            });
    }
}

#[cfg(feature = "last-standing-fix")]
pub(crate) trait LastStandingOriginal {
    /// Lets the game module check for a last standing player of the team with the original function.
    fn ft_last_standing(&self, team: c_int);
}

#[cfg(feature = "last-standing-fix")]
impl LastStandingOriginal for QuakeLiveEngine {
    fn ft_last_standing(&self, team: c_int) {
        self.vm_functions
            .entity
            .ft_last_standing_detour
            .load()
            .as_ref()
            .tap_some(|detour| {
                detour.call(team);
            });
    }
}

#[cfg(all(test, feature = "last-standing-fix"))]
mod last_standing_quake_live_engine_tests {
    use core::ffi::c_int;

    use detour::TypedDetour;

    use super::{
        LastStandingOriginal, QuakeLiveEngine,
        mock_quake_functions::{FtLastStanding, FtLastStanding_context, detoured_FtLastStanding},
        test_helpers,
    };
    use crate::test_prelude::serial;

    #[test]
    fn last_standing_with_no_detour_set() {
        let quake_engine = test_helpers::default_quake_engine();

        quake_engine.ft_last_standing(2);
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn last_standing_with_valid_detour_function() {
        let ft_last_standing_ctx = FtLastStanding_context();
        ft_last_standing_ctx
            .expect()
            .withf(|&team| team == 2)
            .times(1);

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };
        quake_engine
            .vm_functions
            .entity
            .ft_last_standing_detour
            .store(Some(
                // SAFETY: the mock original and the replacement have the same signature.
                unsafe {
                    TypedDetour::new(
                        FtLastStanding as extern "C" fn(c_int),
                        detoured_FtLastStanding,
                    )
                }
                .expect("this should not happen")
                .into(),
            ));

        quake_engine.ft_last_standing(2);
    }
}

pub(crate) trait TouchItem {
    /// Lets the game module process the touch of the item with the original function.
    fn touch_item(&self, item: *mut gentity_t, toucher: *mut gentity_t, trace: *mut trace_t);
}

impl TouchItem for QuakeLiveEngine {
    fn touch_item(&self, item: *mut gentity_t, toucher: *mut gentity_t, trace: *mut trace_t) {
        self.vm_functions
            .item
            .touch_item_detour
            .load()
            .as_ref()
            .tap_some(|detour| {
                detour.call(item, toucher, trace);
            });
    }
}

pub(crate) trait RegisterDamage<T: Into<c_int>, U: Into<c_int>, V: Into<c_int>> {
    #[allow(
        clippy::too_many_arguments,
        reason = "mirrors the signature of the engine function"
    )]
    fn register_damage(
        &self,
        target: *mut gentity_t,
        inflictor: *mut gentity_t,
        attacker: *mut gentity_t,
        dir: *mut vec3_t,
        pos: *mut vec3_t,
        damage: T,
        dflags: U,
        means_of_death: V,
    );
}

impl<T: Into<c_int>, U: Into<c_int>, V: Into<c_int>> RegisterDamage<T, U, V> for QuakeLiveEngine {
    fn register_damage(
        &self,
        target: *mut gentity_t,
        inflictor: *mut gentity_t,
        attacker: *mut gentity_t,
        dir: *mut vec3_t,
        pos: *mut vec3_t,
        damage: T,
        dflags: U,
        means_of_death: V,
    ) {
        let damage_param = damage.into();
        let dflags_param = dflags.into();
        let means_of_death_param = means_of_death.into();
        self.vm_functions
            .entity
            .g_damage_detour
            .load()
            .as_ref()
            .tap_some(|detour| {
                detour.call(
                    target,
                    inflictor,
                    attacker,
                    dir,
                    pos,
                    damage_param,
                    dflags_param,
                    means_of_death_param,
                );
            });
    }
}

#[cfg(test)]
mod register_damage_quake_live_engine_tests {
    use core::{ffi::c_int, ptr};

    use detour::TypedDetour;

    use super::{
        QuakeLiveEngine, RegisterDamage,
        mock_quake_functions::{G_Damage, G_Damage_context, detoured_G_Damage},
        test_helpers,
    };
    use crate::{
        engine::types::{
            DAMAGE_NO_PROTECTION, DAMAGE_NO_TEAM_PROTECTION, gentity_t, meansOfDeath_t::*, vec3_t,
        },
        test_prelude::serial,
    };

    #[test]
    fn register_damage_with_no_detour_set() {
        let quake_engine = test_helpers::default_quake_engine();

        quake_engine.register_damage(
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            42,
            DAMAGE_NO_PROTECTION as c_int,
            MOD_LIGHTNING_DISCHARGE as c_int,
        );
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn register_damage_with_valid_detour_function() {
        let g_damage_ctx = G_Damage_context();
        g_damage_ctx
            .expect()
            .withf(
                |&target, &inflictor, &attacker, &dir, &pos, &dmg, &dflags, &means_of_death| {
                    target.is_null()
                        && inflictor.is_null()
                        && attacker.is_null()
                        && dir.is_null()
                        && pos.is_null()
                        && dmg == 42
                        && dflags == DAMAGE_NO_TEAM_PROTECTION as c_int
                        && means_of_death == MOD_BFG as c_int
                },
            )
            .times(1);

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };
        quake_engine.vm_functions.entity.g_damage_detour.store(Some(
            // SAFETY: the mock original and the replacement have the same signature.
            unsafe {
                TypedDetour::new(
                    G_Damage
                        as extern "C" fn(
                            *mut gentity_t,
                            *mut gentity_t,
                            *mut gentity_t,
                            *mut vec3_t,
                            *mut vec3_t,
                            c_int,
                            c_int,
                            c_int,
                        ),
                    detoured_G_Damage,
                )
            }
            .expect("this should not happen")
            .into(),
        ));

        quake_engine.register_damage(
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            42,
            DAMAGE_NO_TEAM_PROTECTION as c_int,
            MOD_BFG as c_int,
        );
    }
}

pub(crate) trait FreeEntity<T: AsMut<gentity_t>> {
    fn free_entity(&self, gentity: T);
}

impl<T: AsMut<gentity_t>> FreeEntity<T> for QuakeLiveEngine {
    fn free_entity(&self, mut gentity: T) {
        let _ = self.g_free_entity_orig().tap_ok(|original_func| {
            original_func(gentity.as_mut());
        });
    }
}

#[cfg(test)]
mod free_entity_quake_live_engine_tests {
    use core::{borrow::BorrowMut, sync::atomic::Ordering};

    use super::{
        FreeEntity, QuakeLiveEngine,
        mock_quake_functions::{G_FreeEntity, G_FreeEntity_context},
        test_helpers,
    };
    use crate::{
        engine::types::GEntityBuilder,
        test_prelude::{MockGameEntity, serial},
    };

    #[test]
    fn free_entity_with_no_original_function_set() {
        let mock_gentity = MockGameEntity::default();

        let quake_engine = test_helpers::default_quake_engine();

        quake_engine.free_entity(mock_gentity);
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn free_entity_with_valid_original_function() {
        let mut mock_gentity = MockGameEntity::new();
        mock_gentity.expect_as_mut().returning(|| {
            GEntityBuilder::default()
                .build()
                .expect("this should not happen")
        });

        let g_free_entity_ctx = G_FreeEntity_context();
        g_free_entity_ctx
            .expect()
            .withf(|&ent| !ent.is_null())
            .times(1);

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };
        quake_engine
            .vm_functions
            .entity
            .g_free_entity_orig
            .store(G_FreeEntity as *const () as usize, Ordering::Release);

        quake_engine.free_entity(mock_gentity.borrow_mut());
    }
}

/// `G_SpawnGEntityFromSpawnVars` loads the pointer to the level data right after it has called `G_Spawn`.
const SPAWN_LEVEL_LOAD_OFFSET: usize = 0x13;
const SPAWN_LEVEL_LOAD: [u8; 3] = [0x48, 0x8b, 0x1d];

pub(crate) trait SpawnEntityFromVars {
    /// Creates the entity that the key/value pairs describe, like the entity string of a map does; the game module
    /// frees it again when it has no spawn function. Returns whether the game module was asked to spawn it.
    fn spawn_entity_from_vars(&self, vars: &[(String, String)]) -> bool;
}

impl SpawnEntityFromVars for QuakeLiveEngine {
    #[cfg(target_os = "linux")]
    fn spawn_entity_from_vars(&self, vars: &[(String, String)]) -> bool {
        let Ok(spawn) = self.spawn_from_vars_orig() else {
            return false;
        };
        // SAFETY: the address is that of the function in the loaded game module, whose code is readable.
        let Some(level) = (unsafe {
            stats_feed::locate_global_at(
                (spawn as *const u8).add(SPAWN_LEVEL_LOAD_OFFSET),
                SPAWN_LEVEL_LOAD,
            )
        }) else {
            return false;
        };
        // SAFETY: the global is the level data of the game module, which has the table of spawn variables.
        if unsafe { spawn_vars::write_spawn_vars(level, vars) }.is_err() {
            return false;
        }
        spawn();
        // SAFETY: as above.
        unsafe { spawn_vars::clear_spawn_vars(level) };
        true
    }

    #[cfg(not(target_os = "linux"))]
    fn spawn_entity_from_vars(&self, _vars: &[(String, String)]) -> bool {
        false
    }
}

#[cfg(test)]
mod spawn_entity_quake_live_engine_tests {
    use super::{SpawnEntityFromVars, test_helpers};

    #[test]
    fn spawn_entity_from_vars_with_no_function_set() {
        let quake_engine = test_helpers::default_quake_engine();

        assert!(!quake_engine.spawn_entity_from_vars(&[("classname".into(), "info_null".into())]));
    }
}

/// Slot of the import table of the game module that holds the engine function `trap_LinkEntity`.
const LINK_ENTITY_SLOT: usize = 0x138;
/// Slot of the import table of the game module that holds the engine function `trap_UnlinkEntity`.
const UNLINK_ENTITY_SLOT: usize = 0x140;
/// `G_FreeEntity` starts with the load of the pointer to the import table, which it uses for `trap_UnlinkEntity`.
const FREE_ENTITY_TABLE_LOAD: [u8; 3] = [0x48, 0x8b, 0x05];

impl QuakeLiveEngine {
    /// The engine function in the slot of the import table of the game module, found through `G_FreeEntity`.
    #[cfg(target_os = "linux")]
    fn import_function(&self, slot: usize) -> Option<extern "C" fn(*mut gentity_t)> {
        let free_entity = self.g_free_entity_orig().ok()?;
        // SAFETY: the address is that of G_FreeEntity in the loaded game module, whose code is readable.
        let import = unsafe {
            stats_feed::locate_import_at(free_entity as *const u8, FREE_ENTITY_TABLE_LOAD, slot)
        }?;
        // SAFETY: the slots LINK_ENTITY_SLOT and UNLINK_ENTITY_SLOT hold functions that take the entity.
        Some(unsafe { function_at::<extern "C" fn(*mut gentity_t)>(import) })
    }
}

pub(crate) trait LinkEntity<T: AsMut<gentity_t>> {
    /// Tells the engine about the new position and size of the entity; returns whether that was possible.
    fn link_entity(&self, gentity: T) -> bool;
}

impl<T: AsMut<gentity_t>> LinkEntity<T> for QuakeLiveEngine {
    #[cfg(target_os = "linux")]
    fn link_entity(&self, mut gentity: T) -> bool {
        self.import_function(LINK_ENTITY_SLOT)
            .map(|link_entity| link_entity(gentity.as_mut()))
            .is_some()
    }

    #[cfg(not(target_os = "linux"))]
    fn link_entity(&self, _gentity: T) -> bool {
        false
    }
}

pub(crate) trait UnlinkEntity<T: AsMut<gentity_t>> {
    /// Takes the entity out of the world, so that it is not found in the world any more; returns whether that was
    /// possible.
    fn unlink_entity(&self, gentity: T) -> bool;
}

impl<T: AsMut<gentity_t>> UnlinkEntity<T> for QuakeLiveEngine {
    #[cfg(target_os = "linux")]
    fn unlink_entity(&self, mut gentity: T) -> bool {
        self.import_function(UNLINK_ENTITY_SLOT)
            .map(|unlink_entity| unlink_entity(gentity.as_mut()))
            .is_some()
    }

    #[cfg(not(target_os = "linux"))]
    fn unlink_entity(&self, _gentity: T) -> bool {
        false
    }
}

#[cfg(test)]
mod link_entity_quake_live_engine_tests {
    use core::{borrow::BorrowMut, sync::atomic::Ordering};

    use super::{
        LinkEntity, QuakeLiveEngine, UnlinkEntity,
        mock_quake_functions::{G_FreeEntity, G_FreeEntity_context},
        test_helpers,
    };
    use crate::{
        engine::types::GEntityBuilder,
        test_prelude::{MockGameEntity, serial},
    };

    #[test]
    fn link_entity_with_no_original_function_set() {
        let mock_gentity = MockGameEntity::default();

        let quake_engine = test_helpers::default_quake_engine();

        assert!(!quake_engine.link_entity(mock_gentity));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn link_entity_without_the_table_load_in_the_function() {
        let mut mock_gentity = MockGameEntity::new();
        mock_gentity.expect_as_mut().returning(|| {
            GEntityBuilder::default()
                .build()
                .expect("this should not happen")
        });

        let g_free_entity_ctx = G_FreeEntity_context();
        g_free_entity_ctx.expect().never();

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };
        quake_engine
            .vm_functions
            .entity
            .g_free_entity_orig
            .store(G_FreeEntity as *const () as usize, Ordering::Release);

        assert!(!quake_engine.link_entity(mock_gentity.borrow_mut()));
    }

    #[test]
    fn unlink_entity_with_no_original_function_set() {
        let mock_gentity = MockGameEntity::default();

        let quake_engine = test_helpers::default_quake_engine();

        assert!(!quake_engine.unlink_entity(mock_gentity));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn unlink_entity_without_the_table_load_in_the_function() {
        let mut mock_gentity = MockGameEntity::new();
        mock_gentity.expect_as_mut().returning(|| {
            GEntityBuilder::default()
                .build()
                .expect("this should not happen")
        });

        let g_free_entity_ctx = G_FreeEntity_context();
        g_free_entity_ctx.expect().never();

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };
        quake_engine
            .vm_functions
            .entity
            .g_free_entity_orig
            .store(G_FreeEntity as *const () as usize, Ordering::Release);

        assert!(!quake_engine.unlink_entity(mock_gentity.borrow_mut()));
    }
}

pub(crate) trait StartKamikaze<T: AsMut<gentity_t> + ?Sized> {
    fn start_kamikaze(&self, gentity: T);
}

impl<T: AsMut<gentity_t>> StartKamikaze<T> for QuakeLiveEngine {
    fn start_kamikaze(&self, mut gentity: T) {
        self.vm_functions
            .entity
            .g_start_kamikaze_detour
            .load()
            .as_ref()
            .tap_some(|detour| {
                detour.call(gentity.as_mut());
            });
    }
}

#[cfg(test)]
mod start_kamikaze_quake_live_engine_tests {
    use detour::TypedDetour;

    use super::{
        QuakeLiveEngine, StartKamikaze,
        mock_quake_functions::{
            G_StartKamikaze, G_StartKamikaze_context, detoured_G_StartKamikaze,
        },
        test_helpers,
    };
    use crate::{
        engine::types::{GEntityBuilder, gentity_t},
        test_prelude::{MockGameEntity, serial},
    };

    #[test]
    fn register_damage_with_no_detour_set() {
        let mock_gentity = MockGameEntity::default();
        let quake_engine = test_helpers::default_quake_engine();

        quake_engine.start_kamikaze(mock_gentity);
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn start_kamikaze_with_valid_detour_function() {
        let mut mock_gentity = MockGameEntity::default();
        mock_gentity.expect_as_mut().returning(|| {
            GEntityBuilder::default()
                .build()
                .expect("this should not happen")
        });

        let g_start_kamikaze_ctx = G_StartKamikaze_context();
        g_start_kamikaze_ctx
            .expect()
            .withf(|&ent| !ent.is_null())
            .times(1);

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };
        quake_engine
            .vm_functions
            .entity
            .g_start_kamikaze_detour
            .store(Some(
                // SAFETY: the mock original and the replacement have the same signature.
                unsafe {
                    TypedDetour::new(
                        G_StartKamikaze as extern "C" fn(*mut gentity_t),
                        detoured_G_StartKamikaze,
                    )
                }
                .expect("this should not happen")
                .into(),
            ));

        quake_engine.start_kamikaze(mock_gentity);
    }
}

#[cfg(test)]
mod original_function_tests {
    use core::{
        ffi::{c_char, c_int},
        ptr,
    };

    use detour::TypedDetour;

    use super::{
        FireWeaponOriginal, QuakeLiveEngine, StatsFlagStatusOriginal, StatsMedalOriginal,
        TouchItem,
        mock_quake_functions::{
            FireWeapon, FireWeapon_context, G_StatsFlagStatus, G_StatsFlagStatus_context,
            G_StatsMedal, G_StatsMedal_context, Touch_Item, Touch_Item_context,
        },
        test_helpers,
    };
    use crate::{
        engine::types::{gentity_t, trace_t},
        test_prelude::serial,
    };

    extern "C" fn replaced_fire_weapon(_ent: *mut gentity_t) {}

    extern "C" fn replaced_stats_medal(_ent: *mut gentity_t, _medal: *const c_char, _total: c_int) {
    }

    extern "C" fn replaced_stats_flag_status(
        _team: c_int,
        _status: c_int,
        _carrier: *mut gentity_t,
    ) {
    }

    extern "C" fn replaced_touch_item(
        _item: *mut gentity_t,
        _toucher: *mut gentity_t,
        _trace: *mut trace_t,
    ) {
    }

    fn engine() -> QuakeLiveEngine {
        QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        }
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn the_original_functions_do_nothing_without_detours() {
        let quake_engine = engine();
        let entity = ptr::dangling_mut::<gentity_t>();

        quake_engine.fire_weapon(entity);
        quake_engine.stats_medal(entity, c"Accuracy".as_ptr(), 1);
        quake_engine.stats_flag_status(1, 2, entity);
        quake_engine.touch_item(entity, entity, ptr::null_mut());
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn fire_weapon_calls_the_original_function() {
        let fire_weapon_ctx = FireWeapon_context();
        fire_weapon_ctx
            .expect()
            .withf(|&ent| !ent.is_null())
            .times(1);
        let quake_engine = engine();
        quake_engine
            .vm_functions
            .entity
            .fire_weapon_detour
            .store(Some(
                // SAFETY: the mock original and the replacement have the same signature.
                unsafe {
                    TypedDetour::new(
                        FireWeapon as extern "C" fn(*mut gentity_t),
                        replaced_fire_weapon,
                    )
                }
                .expect("this should not happen")
                .into(),
            ));

        quake_engine.fire_weapon(ptr::dangling_mut::<gentity_t>());
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn stats_medal_passes_medal_and_total_to_the_original_function() {
        let stats_medal_ctx = G_StatsMedal_context();
        stats_medal_ctx
            .expect()
            .withf(|&ent, &medal, &total| !ent.is_null() && !medal.is_null() && total == 7)
            .times(1);
        let quake_engine = engine();
        quake_engine
            .vm_functions
            .entity
            .stats_medal_detour
            .store(Some(
                // SAFETY: the mock original and the replacement have the same signature.
                unsafe {
                    TypedDetour::new(
                        G_StatsMedal as extern "C" fn(*mut gentity_t, *const c_char, c_int),
                        replaced_stats_medal,
                    )
                }
                .expect("this should not happen")
                .into(),
            ));

        quake_engine.stats_medal(ptr::dangling_mut::<gentity_t>(), c"Accuracy".as_ptr(), 7);
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn stats_flag_status_passes_team_and_status_to_the_original_function() {
        let stats_flag_status_ctx = G_StatsFlagStatus_context();
        stats_flag_status_ctx
            .expect()
            .withf(|&team, &status, &carrier| team == 1 && status == 2 && carrier.is_null())
            .times(1);
        let quake_engine = engine();
        quake_engine
            .vm_functions
            .entity
            .stats_flag_status_detour
            .store(Some(
                // SAFETY: the mock original and the replacement have the same signature.
                unsafe {
                    TypedDetour::new(
                        G_StatsFlagStatus as extern "C" fn(c_int, c_int, *mut gentity_t),
                        replaced_stats_flag_status,
                    )
                }
                .expect("this should not happen")
                .into(),
            ));

        quake_engine.stats_flag_status(1, 2, ptr::null_mut());
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn touch_item_calls_the_original_function() {
        let touch_item_ctx = Touch_Item_context();
        touch_item_ctx
            .expect()
            .withf(|&item, &toucher, &trace| {
                !item.is_null() && !toucher.is_null() && trace.is_null()
            })
            .times(1);
        let quake_engine = engine();
        quake_engine.vm_functions.item.touch_item_detour.store(Some(
            // SAFETY: the mock original and the replacement have the same signature.
            unsafe {
                TypedDetour::new(
                    Touch_Item as extern "C" fn(*mut gentity_t, *mut gentity_t, *mut trace_t),
                    replaced_touch_item,
                )
            }
            .expect("this should not happen")
            .into(),
        ));

        let entity = ptr::dangling_mut::<gentity_t>();
        quake_engine.touch_item(entity, entity, ptr::null_mut());
    }
}

/// The functions and hooks of the game module that act on entities.
#[derive(Default)]
pub(in crate::engine) struct EntityFunctions {
    pub(in crate::engine) g_addevent_orig: AtomicUsize,
    pub(in crate::engine) g_damage_orig: AtomicUsize,
    #[cfg(feature = "last-standing-fix")]
    pub(in crate::engine) ft_last_standing_orig: AtomicUsize,
    pub(in crate::engine) fire_weapon_orig: AtomicUsize,
    pub(in crate::engine) stats_medal_orig: AtomicUsize,
    pub(in crate::engine) stats_flag_status_orig: AtomicUsize,
    pub(in crate::engine) g_start_kamikaze_orig: AtomicUsize,
    pub(in crate::engine) g_free_entity_orig: AtomicUsize,
    pub(in crate::engine) spawn_from_vars_orig: AtomicUsize,
    #[cfg(feature = "target-push-fix")]
    pub(in crate::engine) g_sound_orig: AtomicUsize,
    #[cfg(feature = "race-hooks")]
    pub(in crate::engine) race_point_touch_orig: AtomicUsize,

    pub(in crate::engine) g_start_kamikaze_detour: ArcSwapOption<GStartKamikazeDetourType>,
    pub(in crate::engine) g_damage_detour: ArcSwapOption<GDamageDetourType>,
    #[cfg(feature = "last-standing-fix")]
    pub(in crate::engine) ft_last_standing_detour: ArcSwapOption<FtLastStandingDetourType>,
    pub(in crate::engine) fire_weapon_detour: ArcSwapOption<FireWeaponDetourType>,
    pub(in crate::engine) stats_medal_detour: ArcSwapOption<StatsMedalDetourType>,
    pub(in crate::engine) stats_flag_status_detour: ArcSwapOption<StatsFlagStatusDetourType>,
    #[cfg(feature = "target-push-fix")]
    pub(in crate::engine) g_sound_detour: ArcSwapOption<GSoundDetourType>,
}

impl EntityFunctions {
    #[cfg(target_os = "linux")]
    pub(in crate::engine) fn symbols(&self) -> Vec<(GameFunction, &AtomicUsize)> {
        vec![
            (GameFunction::G_AddEvent, &self.g_addevent_orig),
            (GameFunction::G_Damage, &self.g_damage_orig),
            #[cfg(feature = "last-standing-fix")]
            (GameFunction::FtLastStanding, &self.ft_last_standing_orig),
            (GameFunction::FireWeapon, &self.fire_weapon_orig),
            (GameFunction::G_StatsMedal, &self.stats_medal_orig),
            (
                GameFunction::G_StatsFlagStatus,
                &self.stats_flag_status_orig,
            ),
            (GameFunction::G_StartKamikaze, &self.g_start_kamikaze_orig),
            (GameFunction::G_FreeEntity, &self.g_free_entity_orig),
            (
                GameFunction::G_SpawnGEntityFromSpawnVars,
                &self.spawn_from_vars_orig,
            ),
            #[cfg(feature = "target-push-fix")]
            (GameFunction::G_Sound, &self.g_sound_orig),
            #[cfg(feature = "race-hooks")]
            (GameFunction::RacePointTouch, &self.race_point_touch_orig),
        ]
    }

    pub(in crate::engine) fn hook(&self, callbacks: &EntityCallbacks) -> Result<(), InitError> {
        let g_start_kamikaze_orig = self.g_start_kamikaze_orig.load(Ordering::Acquire);
        let g_start_kamikaze_func =
            // SAFETY: the address was found in the engine and has the signature of the function type.
            unsafe { function_at::<extern "C" fn(*mut gentity_s)>(g_start_kamikaze_orig) };
        let g_start_kamikaze_detour = GameFunction::G_StartKamikaze
            .create_and_enable_generic_detour(g_start_kamikaze_func, callbacks.g_startkamikaze)?;
        replace_detour(
            &self.g_start_kamikaze_detour,
            g_start_kamikaze_detour,
            "start_kamikaze",
        );

        let g_damage_orig = self.g_damage_orig.load(Ordering::Acquire);
        // SAFETY: the address was found in the engine and has the signature of the function type.
        let g_damage_func = unsafe {
            function_at::<
                extern "C" fn(
                    *mut gentity_t,
                    *mut gentity_t,
                    *mut gentity_t,
                    *mut vec3_t,
                    *mut vec3_t,
                    c_int,
                    c_int,
                    c_int,
                ),
            >(g_damage_orig)
        };
        let g_damage_detour = GameFunction::G_Damage
            .create_and_enable_generic_detour(g_damage_func, callbacks.g_damage)?;
        replace_detour(&self.g_damage_detour, g_damage_detour, "damage");

        #[cfg(feature = "last-standing-fix")]
        {
            let ft_last_standing_orig = self.ft_last_standing_orig.load(Ordering::Acquire);
            // SAFETY: the address was found in the engine and has the signature of the function type.
            let ft_last_standing_func =
                unsafe { function_at::<extern "C" fn(c_int)>(ft_last_standing_orig) };
            let ft_last_standing_detour = GameFunction::FtLastStanding
                .create_and_enable_generic_detour(
                    ft_last_standing_func,
                    callbacks.ft_last_standing,
                )?;
            replace_detour(
                &self.ft_last_standing_detour,
                ft_last_standing_detour,
                "last standing",
            );
        }

        let fire_weapon_orig = self.fire_weapon_orig.load(Ordering::Acquire);
        // SAFETY: the address was found in the engine and has the signature of the function type.
        let fire_weapon_func =
            unsafe { function_at::<extern "C" fn(*mut gentity_t)>(fire_weapon_orig) };
        let fire_weapon_detour = GameFunction::FireWeapon
            .create_and_enable_generic_detour(fire_weapon_func, callbacks.fire_weapon)?;
        replace_detour(&self.fire_weapon_detour, fire_weapon_detour, "fire weapon");

        let stats_medal_orig = self.stats_medal_orig.load(Ordering::Acquire);
        // SAFETY: the address was found in the engine and has the signature of the function type.
        let stats_medal_func = unsafe {
            function_at::<extern "C" fn(*mut gentity_t, *const c_char, c_int)>(stats_medal_orig)
        };
        let stats_medal_detour = GameFunction::G_StatsMedal
            .create_and_enable_generic_detour(stats_medal_func, callbacks.stats_medal)?;
        replace_detour(&self.stats_medal_detour, stats_medal_detour, "stats medal");

        let stats_flag_status_orig = self.stats_flag_status_orig.load(Ordering::Acquire);
        // SAFETY: the address was found in the engine and has the signature of the function type.
        let stats_flag_status_func = unsafe {
            function_at::<extern "C" fn(c_int, c_int, *mut gentity_t)>(stats_flag_status_orig)
        };
        let stats_flag_status_detour = GameFunction::G_StatsFlagStatus
            .create_and_enable_generic_detour(
                stats_flag_status_func,
                callbacks.stats_flag_status,
            )?;
        replace_detour(
            &self.stats_flag_status_detour,
            stats_flag_status_detour,
            "stats flag status",
        );

        #[cfg(feature = "target-push-fix")]
        {
            let g_sound_orig = self.g_sound_orig.load(Ordering::Acquire);
            // SAFETY: the address was found in the engine and has the signature of the function type.
            let g_sound_func =
                unsafe { function_at::<extern "C" fn(*mut gentity_t, c_int, c_int)>(g_sound_orig) };
            let g_sound_detour = GameFunction::G_Sound
                .create_and_enable_generic_detour(g_sound_func, callbacks.g_sound)?;
            replace_detour(&self.g_sound_detour, g_sound_detour, "sound");
        }

        Ok(())
    }

    pub(in crate::engine) fn unhook(&self) {
        let fields = [
            &self.g_addevent_orig,
            &self.g_damage_orig,
            #[cfg(feature = "last-standing-fix")]
            &self.ft_last_standing_orig,
            &self.fire_weapon_orig,
            &self.stats_medal_orig,
            &self.stats_flag_status_orig,
            &self.g_start_kamikaze_orig,
            &self.g_free_entity_orig,
            &self.spawn_from_vars_orig,
            #[cfg(feature = "target-push-fix")]
            &self.g_sound_orig,
            #[cfg(feature = "race-hooks")]
            &self.race_point_touch_orig,
        ];
        for field in fields {
            field.store(0, Ordering::Release);
        }

        self.g_start_kamikaze_detour
            .swap(None)
            .filter(|detour| detour.is_enabled())
            .tap_some(|detour| {
                // SAFETY: the detour was created from a function address of the engine and is only disabled while it is enabled.
                let _ = unsafe { detour.disable() }.tap_err(|e| {
                    error!(target: "shinqlx", func = "unhook"; "error when disabling start_kamikaze detour: {e}");
                });
            });

        self.g_damage_detour
            .swap(None)
            .filter(|detour| detour.is_enabled())
            .tap_some(|detour| {
                // SAFETY: the detour was created from a function address of the engine and is only disabled while it is enabled.
                let _ = unsafe { detour.disable() }.tap_err(|e| {
                    error!(target: "shinqlx", func = "unhook"; "error when disabling damage detour: {e}");
                });
            });

        #[cfg(feature = "last-standing-fix")]
        self.ft_last_standing_detour
            .swap(None)
            .filter(|detour| detour.is_enabled())
            .tap_some(|detour| {
                // SAFETY: the detour was created from a function address of the engine and is only disabled while it is enabled.
                let _ = unsafe { detour.disable() }.tap_err(|e| {
                    error!(target: "shinqlx", func = "unhook"; "error when disabling last standing detour: {e}");
                });
            });

        self.fire_weapon_detour
            .swap(None)
            .filter(|detour| detour.is_enabled())
            .tap_some(|detour| {
                // SAFETY: the detour was created from a function address of the engine and is only disabled while it is enabled.
                let _ = unsafe { detour.disable() }.tap_err(|e| {
                    error!(target: "shinqlx", func = "unhook"; "error when disabling fire weapon detour: {e}");
                });
            });

        self.stats_medal_detour
            .swap(None)
            .filter(|detour| detour.is_enabled())
            .tap_some(|detour| {
                // SAFETY: the detour was created from a function address of the engine and is only disabled while it is enabled.
                let _ = unsafe { detour.disable() }.tap_err(|e| {
                    error!(target: "shinqlx", func = "unhook"; "error when disabling stats medal detour: {e}");
                });
            });

        self.stats_flag_status_detour
            .swap(None)
            .filter(|detour| detour.is_enabled())
            .tap_some(|detour| {
                // SAFETY: the detour was created from a function address of the engine and is only disabled while it is enabled.
                let _ = unsafe { detour.disable() }.tap_err(|e| {
                    error!(target: "shinqlx", func = "unhook"; "error when disabling stats flag status detour: {e}");
                });
            });

        #[cfg(feature = "target-push-fix")]
        self.g_sound_detour
            .swap(None)
            .filter(|detour| detour.is_enabled())
            .tap_some(|detour| {
                // SAFETY: the detour was created from a function address of the engine and is only disabled while it is enabled.
                let _ = unsafe { detour.disable() }.tap_err(|e| {
                    error!(target: "shinqlx", func = "unhook"; "error when disabling sound detour: {e}");
                });
            });
    }
}

impl QuakeLiveEngine {
    pub(in crate::engine) fn g_addevent_orig(
        &self,
    ) -> Result<extern "C" fn(*mut gentity_t, entity_event_t, c_int), InitError> {
        match self
            .vm_functions
            .entity
            .g_addevent_orig
            .load(Ordering::Acquire)
        {
            0 => {
                cold_path();
                Err(InitError::VmFunctionNotFound(
                    GameFunction::G_AddEvent.into(),
                ))
            }
            g_addevent_orig => {
                // SAFETY: the address was found in the engine and has the signature of the function type.
                let g_addevent_func = unsafe {
                    function_at::<extern "C" fn(*mut gentity_t, entity_event_t, c_int)>(
                        g_addevent_orig,
                    )
                };
                Ok(g_addevent_func)
            }
        }
    }

    pub(crate) fn g_free_entity_orig(&self) -> Result<extern "C" fn(*mut gentity_t), InitError> {
        match self
            .vm_functions
            .entity
            .g_free_entity_orig
            .load(Ordering::Acquire)
        {
            0 => {
                cold_path();
                Err(InitError::VmFunctionNotFound(
                    GameFunction::G_FreeEntity.into(),
                ))
            }
            g_free_entity_orig => {
                let g_free_entity_func =
                    // SAFETY: the address was found in the engine and has the signature of the function type.
                    unsafe { function_at::<extern "C" fn(*mut gentity_t)>(g_free_entity_orig) };
                Ok(g_free_entity_func)
            }
        }
    }

    pub(crate) fn spawn_from_vars_orig(&self) -> Result<extern "C" fn(), InitError> {
        match self
            .vm_functions
            .entity
            .spawn_from_vars_orig
            .load(Ordering::Acquire)
        {
            0 => {
                cold_path();
                Err(InitError::VmFunctionNotFound(
                    GameFunction::G_SpawnGEntityFromSpawnVars.into(),
                ))
            }
            spawn_from_vars_orig => {
                // SAFETY: the address was found in the engine and has the signature of the function type.
                Ok(unsafe { function_at::<extern "C" fn()>(spawn_from_vars_orig) })
            }
        }
    }

    #[cfg(feature = "race-hooks")]
    #[cfg_attr(
        test,
        allow(
            dead_code,
            reason = "only called from the running game process, not from tests"
        )
    )]
    pub(crate) fn race_point_touch_orig(
        &self,
    ) -> Result<extern "C" fn(*mut gentity_t, *mut gentity_t, *mut trace_t), InitError> {
        match self
            .vm_functions
            .entity
            .race_point_touch_orig
            .load(Ordering::Acquire)
        {
            0 => {
                cold_path();
                Err(InitError::VmFunctionNotFound(
                    GameFunction::RacePointTouch.into(),
                ))
            }
            race_point_touch_orig => {
                // SAFETY: the address was found in the engine and has the signature of the function type.
                let race_point_touch_func = unsafe {
                    function_at::<extern "C" fn(*mut gentity_t, *mut gentity_t, *mut trace_t)>(
                        race_point_touch_orig,
                    )
                };
                Ok(race_point_touch_func)
            }
        }
    }
}

#[cfg(test)]
mod vm_accessor_tests {
    use core::sync::atomic::Ordering;

    use crate::{
        engine::{
            mock_quake_functions::{G_AddEvent, G_FreeEntity},
            patterns::GameFunction,
            test_helpers,
        },
        prelude::InitError,
    };

    #[test]
    fn g_addevent_orig_when_no_function_pointer_set() {
        let quake_engine = test_helpers::default_quake_engine();

        let result = quake_engine.g_addevent_orig();
        assert!(result.is_err_and(
            |err| err == InitError::VmFunctionNotFound(GameFunction::G_AddEvent.into())
        ));
    }

    #[test]
    fn g_addevent_orig_when_function_pointer_set() {
        let quake_engine = test_helpers::default_quake_engine();
        quake_engine
            .vm_functions
            .entity
            .g_addevent_orig
            .store(G_AddEvent as *const () as usize, Ordering::Release);

        let stored_address = quake_engine
            .vm_functions
            .entity
            .g_addevent_orig
            .load(Ordering::Acquire);
        let result = quake_engine.g_addevent_orig();
        assert!(result.is_ok_and(|func| func as *const () as usize == stored_address));
    }

    #[test]
    fn g_free_entity_orig_when_no_function_pointer_set() {
        let quake_engine = test_helpers::default_quake_engine();

        let result = quake_engine.g_free_entity_orig();
        assert!(result.is_err_and(
            |err| err == InitError::VmFunctionNotFound(GameFunction::G_FreeEntity.into())
        ));
    }

    #[test]
    fn g_free_entity_orig_when_function_pointer_set() {
        let quake_engine = test_helpers::default_quake_engine();
        quake_engine
            .vm_functions
            .entity
            .g_free_entity_orig
            .store(G_FreeEntity as *const () as usize, Ordering::Release);

        let stored_address = quake_engine
            .vm_functions
            .entity
            .g_free_entity_orig
            .load(Ordering::Acquire);
        let result = quake_engine.g_free_entity_orig();
        assert!(result.is_ok_and(|func| func as *const () as usize == stored_address));
    }
}

/// Stores `detour` in `slot` and disables the detour it replaces.
fn replace_detour<T: Function>(
    slot: &ArcSwapOption<TypedDetour<T>>,
    detour: TypedDetour<T>,
    name: &str,
) {
    slot.swap(Some(detour.into()))
        .filter(|previous| previous.is_enabled())
        .tap_some(|previous| {
            // SAFETY: the detour was created from a function address of the engine and is only disabled while it is enabled.
            let _ = unsafe { previous.disable() }.tap_err(|e| {
                cold_path();
                error!(target: "shinqlx", func = "hook"; "error when disabling {name} detour: {e}");
            });
        });
}

pub(in crate::engine) type GStartKamikazeDetourType = TypedDetour<extern "C" fn(*mut gentity_t)>;
#[cfg(feature = "last-standing-fix")]
pub(in crate::engine) type FtLastStandingDetourType = TypedDetour<extern "C" fn(c_int)>;
#[cfg(feature = "target-push-fix")]
pub(in crate::engine) type GSoundDetourType =
    TypedDetour<extern "C" fn(*mut gentity_t, c_int, c_int)>;
pub(in crate::engine) type GDamageDetourType = TypedDetour<
    extern "C" fn(
        *mut gentity_t,
        *mut gentity_t,
        *mut gentity_t,
        *mut vec3_t,
        *mut vec3_t,
        c_int,
        c_int,
        c_int,
    ),
>;
pub(in crate::engine) type FireWeaponDetourType = TypedDetour<extern "C" fn(*mut gentity_t)>;
pub(in crate::engine) type StatsMedalDetourType =
    TypedDetour<extern "C" fn(*mut gentity_t, *const c_char, c_int)>;
pub(in crate::engine) type StatsFlagStatusDetourType =
    TypedDetour<extern "C" fn(c_int, c_int, *mut gentity_t)>;

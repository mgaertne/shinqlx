use core::{
    ffi::{c_char, c_int},
    ptr,
    ptr::NonNull,
};

use tap::{TapOptional, TryConv};

use crate::{
    MAIN_ENGINE,
    engine::types::{
        CS_VOTE_NO, CS_VOTE_STRING, CS_VOTE_TIME, CS_VOTE_YES, level_locals_t, roundStateState_t,
        team_t,
    },
    prelude::*,
};

/// Handle to the level of the loaded game module.
#[derive(Debug, PartialEq)]
#[repr(transparent)]
pub(crate) struct CurrentLevel {
    level: NonNull<level_locals_t>,
}

impl TryFrom<*mut level_locals_t> for CurrentLevel {
    type Error = QuakeLiveEngineError;

    fn try_from(level_locals: *mut level_locals_t) -> Result<Self, Self::Error> {
        NonNull::new(level_locals)
            .map(|level| Self { level })
            .ok_or(QuakeLiveEngineError::NullPointerPassed)
    }
}

const OFFSET_LEVEL: usize = 0x4A1;

fn copy_nul_terminated(destination: &mut [c_char], text: &str) {
    destination.fill(0);
    let capacity = destination.len().saturating_sub(1);
    for (slot, byte) in destination.iter_mut().take(capacity).zip(text.bytes()) {
        *slot = byte as c_char;
    }
}

impl CurrentLevel {
    fn level(&self) -> &level_locals_t {
        // SAFETY: the pointer was non-null on creation and points to the level of the loaded game module.
        unsafe { self.level.as_ref() }
    }

    fn level_mut(&mut self) -> &mut level_locals_t {
        // SAFETY: as in `level`, and the game only runs on the thread that holds this borrow.
        unsafe { self.level.as_mut() }
    }

    pub(crate) fn try_get() -> Result<Self, QuakeLiveEngineError> {
        MAIN_ENGINE.load().as_ref().map_or(
            Err(QuakeLiveEngineError::MainEngineNotInitialized),
            |main_engine| {
                let func_pointer = main_engine.g_init_game_orig()?;
                // SAFETY: the address derives from a function of the loaded engine, whose code is readable.
                let base_address = unsafe {
                    ptr::read_unaligned((func_pointer as usize + OFFSET_LEVEL) as *const i32)
                };
                let level_ptr = base_address as usize + func_pointer as usize + OFFSET_LEVEL + 4;
                Self::try_from(level_ptr as *mut level_locals_t)
            },
        )
    }

    pub(crate) fn get_vote_time(&self) -> Option<i32> {
        if self.level().voteTime <= 0 {
            None
        } else {
            Some(self.level().voteTime)
        }
    }

    pub(crate) fn get_leveltime(&self) -> i32 {
        self.level().time
    }

    #[cfg_attr(
        test,
        allow(
            dead_code,
            reason = "only called from the running game process, not from tests"
        )
    )]
    pub(crate) fn get_num_entities(&self) -> i32 {
        self.level().num_entities
    }

    pub(crate) fn get_round_state(&self) -> roundStateState_t {
        self.level().roundState.eCurrent
    }

    /// The connected clients in the order of the scoreboard.
    pub(crate) fn get_ranked_clients(&self) -> Vec<c_int> {
        let level = self.level();
        let connected = usize::try_from(level.numConnectedClients).unwrap_or_default();
        level
            .sortedClients
            .iter()
            .copied()
            .take(connected)
            .collect()
    }

    pub(crate) fn set_ranked_clients(&mut self, clients: &[c_int]) {
        let level = self.level_mut();
        for (slot, &client) in level.sortedClients.iter_mut().zip(clients) {
            *slot = client;
        }
        level.numConnectedClients = clients.len().min(level.sortedClients.len()) as c_int;
    }

    pub(crate) fn get_team_of(&self, client: c_int) -> team_t {
        let level = self.level();
        usize::try_from(client)
            .ok()
            .filter(|_| client < level.maxclients && !level.clients.is_null())
            .map_or(team_t::TEAM_SPECTATOR, |index| {
                // SAFETY: the game keeps `maxclients` clients at this address.
                unsafe { (*level.clients.add(index)).sess.sessionTeam }
            })
    }

    pub(crate) fn callvote(&mut self, vote: &str, vote_disp: &str, vote_time: Option<i32>) {
        MAIN_ENGINE.load().as_ref().tap_some(|&main_engine| {
            let actual_vote_time = vote_time.unwrap_or(30);

            copy_nul_terminated(&mut self.level_mut().voteString, vote);
            copy_nul_terminated(&mut self.level_mut().voteDisplayString, vote_disp);

            self.level_mut().voteTime = self.level().time - 30000 + actual_vote_time * 1000;
            self.level_mut().voteYes = 0;
            self.level_mut().voteNo = 0;

            let maxclients = main_engine.get_max_clients();

            let game_clients = (0..maxclients)
                .filter_map(|client_id| client_id.try_conv::<GameEntity>().ok())
                .filter_map(|game_entity| game_entity.get_game_client().ok());
            for mut game_client in game_clients {
                game_client.set_vote_pending();
            }

            let set_configstring = main_engine.callbacks().set_configstring;
            set_configstring(CS_VOTE_STRING, vote_disp);
            set_configstring(CS_VOTE_TIME, &format!("{}", self.level().voteTime));
            set_configstring(CS_VOTE_YES, "0");
            set_configstring(CS_VOTE_NO, "0");
        });
    }

    pub(crate) fn set_training_map(&mut self, is_training_map: bool) {
        self.level_mut().mapIsTrainingMap = is_training_map.into();
    }
}

#[cfg(test)]
#[cfg(not(tarpaulin_include))]
mockall::mock! {
    pub(crate) CurrentLevel {
        pub(crate) fn try_get() -> Result<Self, QuakeLiveEngineError>;
        pub(crate) fn get_vote_time(&self) -> Option<i32>;
        pub(crate) fn get_leveltime(&self) -> i32;
        pub(crate) fn get_num_entities(&self) -> i32;
        pub(crate) fn get_round_state(&self) -> roundStateState_t;
        pub(crate) fn callvote(&mut self, vote: &str, vote_disp: &str, vote_time: Option<i32>);
        pub(crate) fn set_training_map(&mut self, is_training_map: bool);
        pub(crate) fn get_ranked_clients(&self) -> Vec<c_int>;
        pub(crate) fn set_ranked_clients(&mut self, clients: &[c_int]);
        pub(crate) fn get_team_of(&self, client: c_int) -> team_t;
    }
}

#[cfg(test)]
mod current_level_tests {
    use core::{borrow::BorrowMut, ffi::CStr, ptr};

    use mockall::predicate;
    use pretty_assertions::assert_eq;

    use super::CurrentLevel;
    use crate::{
        engine::{
            patterns::VmEntry::G_InitGame,
            types::{
                CS_VOTE_NO, CS_VOTE_STRING, CS_VOTE_TIME, CS_VOTE_YES, ClientSessionBuilder,
                GClientBuilder, LevelLocalsBuilder, RoundStateBuilder, gentity_t, level_locals_t,
                qboolean, roundStateState_t, team_t,
            },
        },
        hooks::mock_hooks,
        prelude::*,
        test_prelude::*,
    };

    #[test]
    #[serial]
    fn current_level_default_panics_when_no_main_engine_found() {
        let result = CurrentLevel::try_get();

        assert!(result.is_err());
        assert_eq!(
            result.expect_err("this should not happen"),
            QuakeLiveEngineError::MainEngineNotInitialized
        );
    }

    #[test]
    #[serial]
    fn current_level_default_panics_when_g_init_game_not_set() {
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_g_init_game_orig()
                    .return_once(|| Err(InitError::VmFunctionNotFound(G_InitGame.into())));
            })
            .run(|| {
                let result = CurrentLevel::try_get();

                assert!(result.is_err());
                assert_eq!(
                    result.expect_err("this should not happen"),
                    QuakeLiveEngineError::Unavailable(InitError::VmFunctionNotFound(
                        G_InitGame.into()
                    ))
                );
            });
    }

    #[test]
    fn current_level_from_null() {
        assert_eq!(
            CurrentLevel::try_from(ptr::null_mut()),
            Err(QuakeLiveEngineError::NullPointerPassed),
        );
    }

    #[test]
    fn current_level_from_valid_level_locals() {
        let mut level = LevelLocalsBuilder::default()
            .build()
            .expect("this should not happen");
        assert!(CurrentLevel::try_from(level.borrow_mut() as *mut level_locals_t).is_ok())
    }

    #[test]
    fn the_ranking_can_be_shortened_and_restored() {
        let mut ranking = [0; 64];
        ranking[..3].copy_from_slice(&[2, 0, 1]);
        let mut level = LevelLocalsBuilder::default()
            .numConnectedClients(3)
            .sortedClients(ranking)
            .build()
            .expect("this should not happen");
        let mut current_level = CurrentLevel::try_from(level.borrow_mut() as *mut level_locals_t)
            .expect("this should not happen");

        current_level.set_ranked_clients(&[2, 1]);
        assert_eq!(current_level.get_ranked_clients(), [2, 1]);

        current_level.set_ranked_clients(&[2, 0, 1]);
        assert_eq!(current_level.get_ranked_clients(), [2, 0, 1]);
    }

    #[test]
    fn the_team_of_a_client_is_read_from_the_clients_of_the_level() {
        let mut clients = [team_t::TEAM_RED, team_t::TEAM_BLUE].map(|team| {
            let session = ClientSessionBuilder::default()
                .sessionTeam(team)
                .build()
                .expect("this should not happen");
            GClientBuilder::default()
                .sess(session)
                .build()
                .expect("this should not happen")
        });
        let mut level = LevelLocalsBuilder::default()
            .clients(clients.as_mut_ptr())
            .maxclients(2)
            .build()
            .expect("this should not happen");
        let current_level = CurrentLevel::try_from(level.borrow_mut() as *mut level_locals_t)
            .expect("this should not happen");

        assert_eq!(current_level.get_team_of(1), team_t::TEAM_BLUE);
        assert_eq!(current_level.get_team_of(2), team_t::TEAM_SPECTATOR);
        assert_eq!(current_level.get_team_of(-1), team_t::TEAM_SPECTATOR);
    }

    #[test]
    fn current_level_get_vote_time_no_vote_running() {
        let mut level = LevelLocalsBuilder::default()
            .voteTime(0)
            .build()
            .expect("this should not happen");
        let current_level = CurrentLevel::try_from(level.borrow_mut() as *mut level_locals_t)
            .expect("this should not happen");
        assert!(current_level.get_vote_time().is_none());
    }

    #[test]
    fn current_level_get_vote_time_vote_running() {
        let mut level = LevelLocalsBuilder::default()
            .voteTime(60)
            .build()
            .expect("this should not happen");
        let current_level = CurrentLevel::try_from(level.borrow_mut() as *mut level_locals_t)
            .expect("this should not happen");
        assert_eq!(current_level.get_vote_time(), Some(60));
    }

    #[test]
    fn current_level_get_time() {
        let mut level = LevelLocalsBuilder::default()
            .time(1234)
            .build()
            .expect("this should not happen");
        let current_level = CurrentLevel::try_from(level.borrow_mut() as *mut level_locals_t)
            .expect("this should not happen");
        assert_eq!(current_level.get_leveltime(), 1234);
    }

    #[test]
    fn current_level_get_round_state() {
        let round_state = RoundStateBuilder::default()
            .eCurrent(roundStateState_t::ROUND_BEGUN)
            .build()
            .expect("this should not happen");
        let mut level = LevelLocalsBuilder::default()
            .roundState(round_state)
            .build()
            .expect("this should not happen");
        let current_level = CurrentLevel::try_from(level.borrow_mut() as *mut level_locals_t)
            .expect("this should not happen");
        assert_eq!(
            current_level.get_round_state(),
            roundStateState_t::ROUND_BEGUN
        );
    }

    #[test]
    fn current_level_set_training_map() {
        let mut level = LevelLocalsBuilder::default()
            .mapIsTrainingMap(qboolean::qfalse)
            .build()
            .expect("this should not happen");
        let mut current_level = CurrentLevel::try_from(level.borrow_mut() as *mut level_locals_t)
            .expect("this should not happen");
        current_level.set_training_map(true);
        assert_eq!(level.mapIsTrainingMap, qboolean::qtrue);
    }

    #[test]
    fn current_level_unset_training_map() {
        let mut level = LevelLocalsBuilder::default()
            .mapIsTrainingMap(qboolean::qtrue)
            .build()
            .expect("this should not happen");
        let mut current_level = CurrentLevel::try_from(level.borrow_mut() as *mut level_locals_t)
            .expect("this should not happen");
        current_level.set_training_map(false);
        assert_eq!(level.mapIsTrainingMap, qboolean::qfalse);
    }

    #[test]
    #[serial]
    fn current_level_callvote_with_no_main_engine() {
        let mut level = LevelLocalsBuilder::default()
            .build()
            .expect("this should not happen");
        let mut current_level = CurrentLevel::try_from(level.borrow_mut() as *mut level_locals_t)
            .expect("this should not happen");
        current_level.callvote("map thunderstruck", "map thunderstruck", None);
        assert_eq!(
            // SAFETY: the field is a NUL-terminated C string owned by the engine structure.
            unsafe { CStr::from_ptr(level.voteString.as_ptr()) }.to_string_lossy(),
            ""
        );
    }

    #[test]
    #[serial]
    fn current_level_callvote_with_main_engine_set() {
        let set_configstring_ctx = mock_hooks::shinqlx_set_configstring_context();
        set_configstring_ctx
            .expect()
            .with(
                predicate::eq(CS_VOTE_STRING),
                predicate::eq("map thunderstruck"),
            )
            .times(1);
        set_configstring_ctx
            .expect()
            .with(predicate::eq(CS_VOTE_TIME), predicate::eq("42"))
            .times(1);
        set_configstring_ctx
            .expect()
            .with(predicate::eq(CS_VOTE_YES), predicate::eq("0"))
            .times(1);
        set_configstring_ctx
            .expect()
            .with(predicate::eq(CS_VOTE_NO), predicate::eq("0"))
            .times(1);

        let get_entities_list_ctx = MockGameEntity::get_entities_list_context();
        get_entities_list_ctx
            .expect()
            .returning(|| ptr::null_mut() as *mut gentity_t);
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx
            .expect()
            .with(predicate::eq(2))
            .returning(|_| {
                let mut mock_entity = MockGameEntity::new();
                mock_entity.expect_get_game_client().returning(|| {
                    let mut mock_game_client = MockGameClient::new();
                    mock_game_client.expect_set_vote_pending().times(1);
                    Ok(mock_game_client)
                });
                mock_entity
            });
        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_entity = MockGameEntity::new();
            mock_entity
                .expect_get_game_client()
                .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));
            mock_entity
        });

        MockEngineBuilder::default().with_max_clients(8).run(|| {
            let mut level = LevelLocalsBuilder::default()
                .time(42)
                .build()
                .expect("this should not happen");
            let mut current_level =
                CurrentLevel::try_from(level.borrow_mut() as *mut level_locals_t)
                    .expect("this should not happen");
            current_level.callvote("map thunderstruck", "map thunderstruck", None);
            assert_eq!(
                // SAFETY: the field is a NUL-terminated C string owned by the engine structure.
                unsafe { CStr::from_ptr(level.voteString.as_ptr()) }.to_string_lossy(),
                "map thunderstruck"
            );
            assert_eq!(
                // SAFETY: the field is a NUL-terminated C string owned by the engine structure.
                unsafe { CStr::from_ptr(level.voteDisplayString.as_ptr()) }.to_string_lossy(),
                "map thunderstruck"
            );
            assert_eq!(level.voteTime, 42);
            assert_eq!(level.voteYes, 0);
            assert_eq!(level.voteNo, 0);
        });
    }

    #[test]
    #[serial]
    fn current_level_callvote_with_vote_time_value() {
        let set_configstring_ctx = mock_hooks::shinqlx_set_configstring_context();
        set_configstring_ctx
            .expect()
            .with(predicate::eq(CS_VOTE_STRING), predicate::eq("map asdf"))
            .times(1);
        set_configstring_ctx
            .expect()
            .with(predicate::eq(CS_VOTE_TIME), predicate::eq("12042"))
            .times(1);
        set_configstring_ctx
            .expect()
            .with(predicate::eq(CS_VOTE_YES), predicate::eq("0"))
            .times(1);
        set_configstring_ctx
            .expect()
            .with(predicate::eq(CS_VOTE_NO), predicate::eq("0"))
            .times(1);

        let get_entities_list_ctx = MockGameEntity::get_entities_list_context();
        get_entities_list_ctx
            .expect()
            .returning(|| ptr::null_mut() as *mut gentity_t);
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx
            .expect()
            .with(predicate::eq(2))
            .returning(|_| {
                let mut mock_entity = MockGameEntity::new();
                mock_entity.expect_get_game_client().returning(|| {
                    let mut mock_game_client = MockGameClient::new();
                    mock_game_client.expect_set_vote_pending().times(1);
                    Ok(mock_game_client)
                });
                mock_entity
            });
        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_entity = MockGameEntity::new();
            mock_entity
                .expect_get_game_client()
                .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));
            mock_entity
        });

        MockEngineBuilder::default().with_max_clients(8).run(|| {
            let mut level = LevelLocalsBuilder::default()
                .time(42)
                .build()
                .expect("this should not happen");
            let mut current_level =
                CurrentLevel::try_from(level.borrow_mut() as *mut level_locals_t)
                    .expect("this should not happen");
            current_level.callvote("map campgrounds", "map asdf", Some(42));
            assert_eq!(
                // SAFETY: the field is a NUL-terminated C string owned by the engine structure.
                unsafe { CStr::from_ptr(level.voteString.as_ptr()) }.to_string_lossy(),
                "map campgrounds"
            );
            assert_eq!(
                // SAFETY: the field is a NUL-terminated C string owned by the engine structure.
                unsafe { CStr::from_ptr(level.voteDisplayString.as_ptr()) }.to_string_lossy(),
                "map asdf"
            );
            assert_eq!(level.voteTime, 12042);
            assert_eq!(level.voteYes, 0);
            assert_eq!(level.voteNo, 0);
        });
    }
}

use core::hint::cold_path;
use core::ptr;
use core::ptr::NonNull;

use crate::MAIN_ENGINE;
use crate::engine::types::{MAX_CLIENTS, client_t, serverStatic_t};
use crate::prelude::*;

/// Handle to the server state of the engine.
#[derive(Debug, PartialEq)]
#[allow(
    non_snake_case,
    reason = "the field is named after the engine struct serverStatic_t"
)]
#[repr(transparent)]
pub(crate) struct ServerStatic {
    serverStatic_t: NonNull<serverStatic_t>,
}

impl TryFrom<*mut serverStatic_t> for ServerStatic {
    type Error = QuakeLiveEngineError;

    fn try_from(server_static: *mut serverStatic_t) -> Result<Self, Self::Error> {
        NonNull::new(server_static)
            .map(|svs| Self {
                serverStatic_t: svs,
            })
            .ok_or(QuakeLiveEngineError::NullPointerPassed)
    }
}

impl ServerStatic {
    fn server_static(&self) -> &serverStatic_t {
        // SAFETY: the pointer was non-null on creation and points to the server state of the engine.
        unsafe { self.serverStatic_t.as_ref() }
    }

    pub(crate) fn try_get() -> Result<Self, QuakeLiveEngineError> {
        MAIN_ENGINE.load().as_ref().map_or_else(
            || {
                cold_path();
                Err(QuakeLiveEngineError::MainEngineNotInitialized)
            },
            |main_engine| {
                let func_pointer = main_engine.sv_shutdown_orig()?;

                let svs_ptr_ptr = func_pointer as usize + 0xAC;
                // SAFETY: the pointer lies in the data of the engine, which stays mapped.
                let svs_ptr: u32 = unsafe { ptr::read(svs_ptr_ptr as *const u32) };
                Self::try_from(svs_ptr as *mut serverStatic_t)
            },
        )
    }

    #[cfg_attr(
        test,
        allow(
            dead_code,
            reason = "only called from the running game process, not from tests"
        )
    )]
    pub(crate) fn try_get_client_by_id(
        &self,
        client_id: i32,
    ) -> Result<*mut client_t, QuakeLiveEngineError> {
        let max_clients = MAX_CLIENTS as i32;

        if !(0..max_clients).contains(&client_id) {
            cold_path();
            return Err(QuakeLiveEngineError::InvalidId(client_id));
        }

        // SAFETY: the id was checked against MAX_CLIENTS.
        Ok(unsafe { self.server_static().clients.offset(client_id as isize) })
    }

    #[cfg_attr(
        test,
        allow(
            dead_code,
            reason = "only called from the running game process, not from tests"
        )
    )]
    pub(crate) fn try_determine_client_id(
        &self,
        client_t: &client_t,
    ) -> Result<i32, QuakeLiveEngineError> {
        let byte_distance = (client_t as *const client_t)
            .addr()
            .wrapping_sub(self.server_static().clients.addr());
        let client_size = size_of::<client_t>();
        let index = byte_distance / client_size;

        if !byte_distance.is_multiple_of(client_size) || index >= MAX_CLIENTS as usize {
            cold_path();
            return Err(QuakeLiveEngineError::ClientNotFound);
        }

        i32::try_from(index).map_err(|_| {
            cold_path();
            QuakeLiveEngineError::ClientNotFound
        })
    }
}

#[cfg(test)]
#[cfg(not(tarpaulin_include))]
mockall::mock! {
    pub(crate) ServerStatic {
        pub(crate) fn try_get() -> Result<Self, QuakeLiveEngineError>;
        pub(crate) fn try_get_client_by_id(
            &self,
            client_id: i32,
        ) -> Result<*mut client_t, QuakeLiveEngineError>;
        pub(crate) fn try_determine_client_id(
            &self,
            client_t: *const client_t,
        ) -> Result<i32, QuakeLiveEngineError>;
    }

    impl TryFrom<*mut serverStatic_t> for ServerStatic {
        type Error = QuakeLiveEngineError;
        fn try_from(server_static: *mut serverStatic_t) -> Result<Self, QuakeLiveEngineError>;
    }
}

#[cfg(test)]
mod server_static_tests {
    use core::borrow::BorrowMut;
    use core::ptr;

    use pretty_assertions::assert_eq;

    use super::ServerStatic;
    use crate::engine::patterns::EngineFunction::SV_Shutdown;
    use crate::engine::types::{ClientBuilder, client_t, serverStatic_t};
    use crate::prelude::*;
    use crate::test_prelude::*;

    fn server_static_with(clients: *mut client_t) -> Box<serverStatic_t> {
        // SAFETY: zero is a valid value of every field of the structure.
        let mut server_static = unsafe { Box::<serverStatic_t>::new_zeroed().assume_init() };
        server_static.clients = clients;
        server_static
    }

    #[test]
    fn server_static_try_from_null_results_in_error() {
        assert_eq!(
            ServerStatic::try_from(ptr::null_mut()),
            Err(QuakeLiveEngineError::NullPointerPassed)
        );
    }

    #[test]
    fn server_static_try_from_valid_server_static() {
        let mut server_static = server_static_with(ptr::null_mut());
        assert_eq!(
            ServerStatic::try_from(server_static.as_mut() as *mut serverStatic_t).is_ok(),
            true
        );
    }

    #[test]
    #[serial]
    fn server_static_default_panics_when_no_main_engine_found() {
        let result = ServerStatic::try_get();

        assert!(result.is_err());
        assert_eq!(
            result.expect_err("this should not happen"),
            QuakeLiveEngineError::MainEngineNotInitialized
        );
    }

    #[test]
    #[serial]
    fn server_static_default_panics_when_offset_function_not_initialized() {
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_sv_shutdown_orig()
                    .return_once(|| Err(InitError::StaticFunctionNotFound(SV_Shutdown.into())));
            })
            .run(|| {
                let result = ServerStatic::try_get();

                assert!(result.is_err());
                assert_eq!(
                    result.expect_err("this should not happen"),
                    QuakeLiveEngineError::Unavailable(InitError::StaticFunctionNotFound(
                        SV_Shutdown.into()
                    ))
                );
            });
    }

    #[test]
    fn server_static_try_get_client_by_id_from_too_small_id() {
        let mut server_static = server_static_with(ptr::null_mut());
        let rust_server_static =
            ServerStatic::try_from(server_static.as_mut() as *mut serverStatic_t)
                .expect("this should not happen");
        assert_eq!(
            rust_server_static.try_get_client_by_id(-1),
            Err(QuakeLiveEngineError::InvalidId(-1))
        );
    }

    #[test]
    fn server_static_try_get_client_by_id_from_too_large_id() {
        let mut server_static = server_static_with(ptr::null_mut());
        let rust_server_static =
            ServerStatic::try_from(server_static.as_mut() as *mut serverStatic_t)
                .expect("this should not happen");
        assert_eq!(
            rust_server_static.try_get_client_by_id(65536),
            Err(QuakeLiveEngineError::InvalidId(65536))
        );
    }

    #[test]
    fn server_static_try_get_client_by_id_from_valid_client() {
        let mut client = ClientBuilder::default()
            .build()
            .expect("this should not happen");
        let mut server_static = server_static_with(client.borrow_mut() as *mut client_t);
        let rust_server_static =
            ServerStatic::try_from(server_static.as_mut() as *mut serverStatic_t)
                .expect("this should not happen");

        assert_eq!(
            rust_server_static.try_get_client_by_id(0),
            Ok(client.borrow_mut() as *mut client_t)
        );
    }

    #[test]
    fn server_static_try_get_client_by_id_from_ok_client_not_first_position() {
        let mut clients: Vec<client_t> = core::iter::repeat_with(|| {
            ClientBuilder::default()
                .build()
                .expect("this should not happen")
        })
        .take(3)
        .collect();
        let mut server_static = server_static_with(clients[0].borrow_mut());
        let rust_server_static =
            ServerStatic::try_from(server_static.as_mut() as *mut serverStatic_t)
                .expect("this should not happen");
        assert_eq!(
            rust_server_static.try_get_client_by_id(2),
            Ok(clients[2].borrow_mut() as *mut client_t)
        );
    }
    #[test]
    fn server_static_determine_client_id_from_invalid_client() {
        let client = ClientBuilder::default()
            .build()
            .expect("this should not happen");
        let mut server_static = server_static_with(ptr::null_mut());
        let rust_server_static =
            ServerStatic::try_from(server_static.as_mut() as *mut serverStatic_t)
                .expect("this should not happen");
        assert_eq!(
            rust_server_static.try_determine_client_id(&client),
            Err(QuakeLiveEngineError::ClientNotFound)
        );
    }

    #[test]
    fn server_static_determine_client_id_from_ok_client() {
        let mut client = ClientBuilder::default()
            .build()
            .expect("this should not happen");
        let mut server_static = server_static_with(client.borrow_mut() as *mut client_t);
        let rust_server_static =
            ServerStatic::try_from(server_static.as_mut() as *mut serverStatic_t)
                .expect("this should not happen");
        assert_eq!(rust_server_static.try_determine_client_id(&client), Ok(0));
    }

    #[test]
    fn server_static_determine_client_id_from_ok_client_not_first_position() {
        let mut clients: Vec<client_t> = core::iter::repeat_with(|| {
            ClientBuilder::default()
                .build()
                .expect("this should not happen")
        })
        .take(3)
        .collect();
        let mut server_static = server_static_with(clients[0].borrow_mut());
        let rust_server_static =
            ServerStatic::try_from(server_static.as_mut() as *mut serverStatic_t)
                .expect("this should not happen");
        assert_eq!(
            rust_server_static.try_determine_client_id(&(clients[2])),
            Ok(2)
        );
    }
}

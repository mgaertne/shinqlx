use alloc::ffi::CString;
use core::ffi::{CStr, c_char, c_int};
use core::hint::cold_path;
use core::{mem, ptr};

use detour::{RawDetour, TypedDetour};
use log::debug;
use tap::TapFallible;
#[cfg(target_os = "linux")]
use {
    crate::engine::modules::CodeSegment,
    crate::engine::symbols::{function_at, try_find_static_function},
};

use crate::MAIN_ENGINE;
use crate::commands::cmd_py_command;
use crate::domain::EngineUnavailable;
use crate::domain::command_line::CommandLine;
use crate::domain::console::Console;
use crate::engine::patterns::{EngineFunction, QuakeLiveSymbol};
use crate::engine::types::cbufExec_t;
use crate::engine::{Client, InitError, QuakeLiveEngine, SendServerCommand};
#[cfg(test)]
use crate::engine::{mock_quake_functions, test_helpers};
#[cfg(test)]
use crate::hooks::mock_hooks::shinqlx_com_printf;
#[cfg(not(test))]
use crate::hooks::shinqlx_com_printf;
use crate::prelude::QuakeLiveEngine as MainEngine;

pub(crate) trait AddCommand<T: AsRef<str>> {
    fn add_command(&self, cmd: T, func: unsafe extern "C" fn());
}

impl<T: AsRef<str>> AddCommand<T> for QuakeLiveEngine {
    fn add_command(&self, cmd: T, func: unsafe extern "C" fn()) {
        let _ = self.cmd_addcommand_detour().tap_ok(|detour| {
            let _ = CString::new(cmd.as_ref()).tap_ok(|c_cmd| detour.call(c_cmd.as_ptr(), func));
        });
    }
}

#[cfg(test)]
mod add_command_quake_live_engine_tests {
    use core::ffi::CStr;

    use super::mock_quake_functions::Cmd_AddCommand_context;
    use super::test_helpers::test_func;
    use super::{AddCommand, QuakeLiveEngine, test_helpers};
    use crate::test_prelude::serial;

    #[test]
    fn add_command_with_no_detour_set() {
        let quake_engine = test_helpers::default_quake_engine();

        quake_engine.add_command("spank", test_func);
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn add_command_with_valid_function() {
        let add_command_ctx = Cmd_AddCommand_context();
        add_command_ctx
            .expect()
            .withf(|&cvar_name, _| {
                // SAFETY: the engine passes a valid, NUL-terminated C string.
                !cvar_name.is_null() && unsafe { CStr::from_ptr(cvar_name) } == c"spank"
            })
            .times(1);

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        quake_engine.add_command("spank", test_func);
    }
}

pub(crate) trait ComPrintf {
    fn com_printf(&self, msg: &str);
}

impl ComPrintf for QuakeLiveEngine {
    fn com_printf(&self, msg: &str) {
        let _ = self
            .com_printf_detour()
            // SAFETY: the trampoline has the signature of the detoured function.
            .map(|detour| unsafe {
                mem::transmute::<*const (), extern "C" fn(*const c_char, ...)>(detour.trampoline())
            })
            .tap_ok(|original_func| {
                let _ = CString::new(msg).tap_ok(|c_msg| {
                    original_func(c_msg.as_ptr());
                });
            });
    }
}

#[cfg(test)]
mod com_printf_quake_live_engine_tests {
    use core::ffi::CStr;

    use super::mock_quake_functions::Com_Printf_context;
    use super::{ComPrintf, QuakeLiveEngine, test_helpers};
    use crate::test_prelude::serial;

    #[test]
    fn com_printf_with_no_detour_set() {
        let quake_engine = test_helpers::default_quake_engine();

        quake_engine.com_printf("asdf");
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn com_printf_with_valid_detour_function() {
        let com_printf_ctx = Com_Printf_context();
        com_printf_ctx
            .expect()
            // SAFETY: the mocked engine call passes a valid, NUL-terminated C string.
            .withf(|&value| !value.is_null() && unsafe { CStr::from_ptr(value) } == c"asdf")
            .times(1);

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        quake_engine.com_printf("asdf");
    }
}

pub(crate) trait CmdArgs {
    fn cmd_args(&self) -> Option<String>;
}

impl CmdArgs for QuakeLiveEngine {
    fn cmd_args(&self) -> Option<String> {
        self.cmd_args_orig()
            .map(|original_func| original_func())
            .ok()
            .filter(|cmd_args| !cmd_args.is_null())
            // SAFETY: the mocked engine call passes a valid, NUL-terminated C string.
            .map(|cmd_args| unsafe { CStr::from_ptr(cmd_args) }.to_string_lossy().into())
    }
}

#[cfg(test)]
mod cmd_args_quake_live_engine_tests {
    use core::ptr;

    use super::mock_quake_functions::Cmd_Args_context;
    use super::{CmdArgs, QuakeLiveEngine, test_helpers};
    use crate::test_prelude::serial;

    #[test]
    fn cmd_args_with_no_original_function_set() {
        let quake_engine = test_helpers::default_quake_engine();

        let result = quake_engine.cmd_args();
        assert!(result.is_none());
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cmd_args_with_valid_ogirinal_function() {
        let returned = c"expected cmd_args return";

        let cmd_args_ctx = Cmd_Args_context();
        cmd_args_ctx
            .expect()
            .returning(move || returned.as_ptr())
            .times(1);

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        let result = quake_engine.cmd_args();
        assert!(result.is_some_and(|args| args == "expected cmd_args return"))
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cmd_args_when_original_function_returns_null() {
        let cmd_args_ctx = Cmd_Args_context();
        cmd_args_ctx.expect().returning(ptr::null).times(1);

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        let result = quake_engine.cmd_args();
        assert!(result.is_none());
    }
}

pub(crate) trait CmdArgc {
    fn cmd_argc(&self) -> i32;
}

impl CmdArgc for QuakeLiveEngine {
    fn cmd_argc(&self) -> i32 {
        self.cmd_argc_orig()
            .map_or(0, |original_func| original_func())
    }
}

#[cfg(test)]
mod cmd_argc_quake_live_engine_tests {
    use pretty_assertions::assert_eq;

    use super::mock_quake_functions::Cmd_Argc_context;
    use super::{CmdArgc, QuakeLiveEngine, test_helpers};
    use crate::test_prelude::serial;

    #[test]
    fn cmd_argc_with_no_original_function_set() {
        let quake_engine = test_helpers::default_quake_engine();

        let result = quake_engine.cmd_argc();
        assert_eq!(result, 0);
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cmd_argc_with_valid_original_function() {
        let cmd_argc_ctx = Cmd_Argc_context();
        cmd_argc_ctx.expect().returning(|| 42).times(1);

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        let result = quake_engine.cmd_argc();
        assert_eq!(result, 42);
    }
}

pub(crate) trait CmdArgv<T: Into<c_int>> {
    fn cmd_argv(&self, argno: T) -> Option<String>;
}

impl<T: Into<c_int> + PartialOrd<c_int>> CmdArgv<T> for QuakeLiveEngine {
    fn cmd_argv(&self, argno: T) -> Option<String> {
        if argno < 0 {
            cold_path();
            return None;
        }
        self.cmd_argv_orig()
            .map(|original_func| original_func(argno.into()))
            .ok()
            .filter(|cmd_argv| !cmd_argv.is_null())
            // SAFETY: the mocked engine call passes a valid, NUL-terminated C string.
            .map(|cmd_argv| unsafe { CStr::from_ptr(cmd_argv) }.to_string_lossy().into())
    }
}

#[cfg(test)]
mod cmd_argv_quake_live_engine_tests {
    use core::ptr;

    use mockall::predicate;

    use super::mock_quake_functions::Cmd_Argv_context;
    use super::{CmdArgv, QuakeLiveEngine, test_helpers};
    use crate::test_prelude::serial;

    #[test]
    fn cmd_argv_with_no_original_function_set() {
        let quake_engine = test_helpers::default_quake_engine();

        let result = quake_engine.cmd_argv(1);
        assert!(result.is_none());
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cmd_argv_with_valid_ogirinal_function() {
        let returned = c"expected cmd_argv return";

        let cmd_argv_ctx = Cmd_Argv_context();
        cmd_argv_ctx
            .expect()
            .with(predicate::eq(2))
            .returning(move |_| returned.as_ptr())
            .times(1);

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        let result = quake_engine.cmd_argv(2);
        assert!(result.is_some_and(|args| args == "expected cmd_argv return"))
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cmd_argv_when_original_function_returns_null() {
        let cmd_argv_ctx = Cmd_Argv_context();
        cmd_argv_ctx
            .expect()
            .with(predicate::eq(1))
            .returning(|_| ptr::null())
            .times(1);

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        let result = quake_engine.cmd_argv(1);
        assert!(result.is_none());
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cmd_argv_for_negative_argument_number() {
        let cmd_argv_ctx = Cmd_Argv_context();
        cmd_argv_ctx.expect().times(0);

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        let result = quake_engine.cmd_argv(-1);
        assert!(result.is_none());
    }
}

pub(crate) trait CmdTokenizeString<T: AsRef<str>> {
    /// Makes the engine read `text` as the command line, so that `Cmd_Argc` and `Cmd_Argv` answer for it.
    fn cmd_tokenizestring(&self, text: T);
}

impl<T: AsRef<str>> CmdTokenizeString<T> for QuakeLiveEngine {
    fn cmd_tokenizestring(&self, text: T) {
        let _ = self.cmd_tokenizestring_orig().tap_ok(|original_func| {
            let _ = CString::new(text.as_ref()).tap_ok(|c_text| {
                original_func(c_text.as_ptr());
            });
        });
    }
}

#[cfg(test)]
mod cmd_tokenizestring_quake_live_engine_tests {
    use core::ptr;

    use mockall::predicate;

    use super::mock_quake_functions::Cmd_Tokenizestring_context;
    use super::{CmdTokenizeString, QuakeLiveEngine, test_helpers};
    use crate::test_prelude::serial;

    #[test]
    fn cmd_tokenizestring_with_no_original_function_set() {
        let quake_engine = test_helpers::default_quake_engine();

        quake_engine.cmd_tokenizestring("map thunderstruck");
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cmd_tokenizestring_with_valid_original_function() {
        let cmd_tokenizestring_ctx = Cmd_Tokenizestring_context();
        cmd_tokenizestring_ctx
            .expect()
            .withf(|&text| {
                // SAFETY: the engine function gets a valid, NUL-terminated C string.
                let received = unsafe { core::ffi::CStr::from_ptr(text) };
                received == c"map thunderstruck"
            })
            .returning(|_| ptr::null())
            .times(1);

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        quake_engine.cmd_tokenizestring("map thunderstruck");
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cmd_tokenizestring_with_interior_nul_does_not_call_the_engine() {
        let cmd_tokenizestring_ctx = Cmd_Tokenizestring_context();
        cmd_tokenizestring_ctx
            .expect()
            .with(predicate::always())
            .times(0);

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        quake_engine.cmd_tokenizestring("map\0thunderstruck");
    }
}

pub(crate) trait ConsoleCommand<T: AsRef<str>> {
    fn execute_console_command(&self, cmd: T);
}

impl<T: AsRef<str>> ConsoleCommand<T> for QuakeLiveEngine {
    fn execute_console_command(&self, cmd: T) {
        let _ = self.cmd_executestring_orig().tap_ok(|original_func| {
            let _ = CString::new(cmd.as_ref()).tap_ok(|c_cmd| {
                original_func(c_cmd.as_ptr());
            });
        });
    }
}

/// Adapter of the console port: the console of the running engine, looked up through `MAIN_ENGINE`
/// on each call.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct EngineConsole;

fn with_main_engine(action: impl FnOnce(&MainEngine)) -> Result<(), EngineUnavailable> {
    MAIN_ENGINE
        .load()
        .as_ref()
        .map(|main_engine| action(main_engine))
        .ok_or_else(|| {
            cold_path();
            EngineUnavailable
        })
}

impl Console for EngineConsole {
    fn execute(&self, command: &str) -> Result<(), EngineUnavailable> {
        with_main_engine(|main_engine| main_engine.execute_console_command(command))
    }

    fn add_python_command(&self, name: &str) -> Result<(), EngineUnavailable> {
        with_main_engine(|main_engine| main_engine.add_command(name, cmd_py_command))
    }

    fn broadcast(&self, command: &str) -> Result<(), EngineUnavailable> {
        with_main_engine(|main_engine| main_engine.send_server_command(None::<Client>, command))
    }

    fn print(&self, text: &str) -> Result<(), EngineUnavailable> {
        with_main_engine(|main_engine| main_engine.com_printf(text))
    }

    fn print_dispatched(&self, text: &str) -> Result<(), EngineUnavailable> {
        shinqlx_com_printf(text);
        Ok(())
    }
}

/// Adapter of the command line port: the arguments of the command that the running engine parses,
/// looked up through `MAIN_ENGINE` on each call.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct EngineCommandLine;

impl CommandLine for EngineCommandLine {
    fn args(&self) -> Option<String> {
        MAIN_ENGINE
            .load()
            .as_ref()
            .and_then(|main_engine| main_engine.cmd_args())
    }

    fn argc(&self) -> i32 {
        MAIN_ENGINE
            .load()
            .as_ref()
            .map_or(0, |main_engine| main_engine.cmd_argc())
    }

    fn argv(&self, position: i32) -> Option<String> {
        MAIN_ENGINE
            .load()
            .as_ref()
            .and_then(|main_engine| main_engine.cmd_argv(position))
    }
}

#[cfg(test)]
mod engine_command_line_tests {
    use pretty_assertions::assert_eq;

    use super::{CommandLine, EngineCommandLine};
    use crate::test_prelude::*;

    #[test]
    #[serial]
    fn without_engine_there_are_no_arguments() {
        assert_eq!(EngineCommandLine.args(), None);
        assert_eq!(EngineCommandLine.argc(), 0);
        assert_eq!(EngineCommandLine.argv(0), None);
    }

    #[test]
    #[serial]
    fn the_arguments_come_from_the_engine() {
        MockEngineBuilder::default()
            .with_args(Some("3 25"), 1)
            .run(|| {
                assert_eq!(EngineCommandLine.args(), Some("3 25".to_owned()));
            });
    }
}

#[cfg(test)]
mod engine_console_tests {
    use mockall::predicate;
    use pretty_assertions::assert_eq;

    use super::{Console, EngineConsole, EngineUnavailable, cmd_py_command};
    use crate::hooks::mock_hooks;
    use crate::test_prelude::*;

    #[test]
    #[serial]
    fn execute_without_engine_reports_it() {
        assert_eq!(EngineConsole.execute("pause"), Err(EngineUnavailable));
    }

    #[test]
    #[serial]
    #[should_panic(expected = "executed console commands")]
    fn a_missing_expected_command_fails_the_test() {
        let _console = replace_console(MemoryConsole::default().expecting("pause", 1));
    }

    #[test]
    #[serial]
    fn execute_reaches_the_main_engine() {
        MockEngineBuilder::default()
            .with_execute_console_command("pause", 1)
            .run(|| {
                assert_eq!(EngineConsole.execute("pause"), Ok(()));
            });
    }

    #[test]
    #[serial]
    fn the_other_operations_without_engine_report_it() {
        let unavailable = Err(EngineUnavailable);

        assert_eq!(EngineConsole.add_python_command("asdf"), unavailable);
        assert_eq!(EngineConsole.broadcast("print \"hi\n\""), unavailable);
        assert_eq!(EngineConsole.print("hi"), unavailable);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "Miri gives function pointers no stable address to compare"
    )]
    #[serial]
    fn add_python_command_registers_the_python_handler() {
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_add_command()
                    .withf(|cmd, &func| {
                        cmd == "asdf" && func as usize == cmd_py_command as *const () as usize
                    })
                    .times(1);
            })
            .run(|| assert_eq!(EngineConsole.add_python_command("asdf"), Ok(())));
    }

    #[test]
    #[serial]
    fn broadcast_sends_the_server_command_to_all_clients() {
        MockEngineBuilder::default()
            .with_send_server_command(|client, cmd| client.is_none() && cmd == "print \"hi\n\"", 1)
            .run(|| assert_eq!(EngineConsole.broadcast("print \"hi\n\""), Ok(())));
    }

    #[test]
    #[serial]
    fn print_writes_to_the_server_console() {
        MockEngineBuilder::default()
            .with_com_printf(predicate::eq("hi"), 1)
            .run(|| assert_eq!(EngineConsole.print("hi"), Ok(())));
    }

    #[test]
    #[serial]
    fn print_dispatched_hands_the_text_to_the_com_printf_hook() {
        let com_printf_ctx = mock_hooks::shinqlx_com_printf_context();
        com_printf_ctx.expect().withf(|msg| msg == "hi").times(1);

        assert_eq!(EngineConsole.print_dispatched("hi"), Ok(()));
    }
}

#[cfg(test)]
mod console_command_quake_live_engine_tests {
    use core::ffi::CStr;

    use super::mock_quake_functions::Cmd_ExecuteString_context;
    use super::{ConsoleCommand, QuakeLiveEngine, test_helpers};
    use crate::test_prelude::serial;

    #[test]
    fn execute_console_command_with_no_original_function_set() {
        let quake_engine = test_helpers::default_quake_engine();

        quake_engine.execute_console_command("!slap 0 100");
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn execute_console_command_with_valid_original_function() {
        let cmd_execute_string_ctx = Cmd_ExecuteString_context();
        cmd_execute_string_ctx
            .expect()
            // SAFETY: the mocked engine call passes a valid, NUL-terminated C string.
            .withf(|&cmd| !cmd.is_null() && unsafe { CStr::from_ptr(cmd) } == c"!slap 0 100")
            .times(1);

        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        quake_engine.execute_console_command("!slap 0 100");
    }
}

#[derive(Debug)]
pub(in crate::engine) struct ConsoleFunctions {
    pub(in crate::engine) com_printf_orig: unsafe extern "C" fn(*const c_char, ...),
    pub(in crate::engine) cmd_addcommand_orig: extern "C" fn(*const c_char, unsafe extern "C" fn()),
    pub(in crate::engine) cmd_args_orig: extern "C" fn() -> *const c_char,
    pub(in crate::engine) cmd_argv_orig: extern "C" fn(c_int) -> *const c_char,
    pub(in crate::engine) cmd_tokenizestring_orig: extern "C" fn(*const c_char) -> *const c_char,
    pub(in crate::engine) cbuf_executetext_orig: extern "C" fn(cbufExec_t, *const c_char),
    pub(in crate::engine) cmd_executestring_orig: extern "C" fn(*const c_char),
    pub(in crate::engine) cmd_argc_orig: extern "C" fn() -> c_int,
}

#[cfg(target_os = "linux")]
const OFFSET_CMD_ARGC: i32 = 0x81;

impl ConsoleFunctions {
    #[cfg(target_os = "linux")]
    pub(in crate::engine) fn locate(
        qzeroded_maps: &[CodeSegment],
        sv_map_f_orig: extern "C" fn(),
    ) -> Result<Self, InitError> {
        let com_printf_orig = try_find_static_function::<extern "C" fn(*const c_char, ...)>(
            qzeroded_maps,
            EngineFunction::Com_Printf,
        )?;

        let cmd_addcommand_orig = try_find_static_function::<
            extern "C" fn(*const c_char, unsafe extern "C" fn()),
        >(qzeroded_maps, EngineFunction::Cmd_AddCommand)?;

        let cmd_args_orig = try_find_static_function::<extern "C" fn() -> *const c_char>(
            qzeroded_maps,
            EngineFunction::Cmd_Args,
        )?;

        let cmd_argv_orig = try_find_static_function::<extern "C" fn(c_int) -> *const c_char>(
            qzeroded_maps,
            EngineFunction::Cmd_Argv,
        )?;

        let cmd_tokenizestring_orig = try_find_static_function::<
            extern "C" fn(*const c_char) -> *const c_char,
        >(qzeroded_maps, EngineFunction::Cmd_Tokenizestring)?;

        let cbuf_executetext_orig = try_find_static_function::<
            extern "C" fn(cbufExec_t, *const c_char),
        >(qzeroded_maps, EngineFunction::Cbuf_ExecuteText)?;
        let cmd_executestring_orig = try_find_static_function::<extern "C" fn(*const c_char)>(
            qzeroded_maps,
            EngineFunction::Cmd_ExecuteString,
        )?;

        // Cmd_Argc is really small, making it hard to search for, so we use a reference to it instead.
        // SAFETY: the address derives from a function of the loaded engine, whose code is readable.
        let base_address = unsafe {
            ptr::read_unaligned((sv_map_f_orig as usize + OFFSET_CMD_ARGC as usize) as *const i32)
        };
        #[allow(
            clippy::fn_to_numeric_cast_with_truncation,
            reason = "the symbol search computes with 32-bit engine offsets"
        )]
        let cmd_argc_ptr = base_address + sv_map_f_orig as i32 + OFFSET_CMD_ARGC + 4;
        debug!(target: "shinqlx", func = "search_static_functions"; "{}: {:#X}", EngineFunction::Cmd_Argc, cmd_argc_ptr);
        let cmd_argc_orig =
                // SAFETY: the address was found in the engine and has the signature of the function type.
                unsafe { function_at::<extern "C" fn() -> c_int>(cmd_argc_ptr as usize) };

        Ok(Self {
            com_printf_orig,
            cmd_addcommand_orig,
            cmd_args_orig,
            cmd_argv_orig,
            cmd_tokenizestring_orig,
            cbuf_executetext_orig,
            cmd_executestring_orig,
            cmd_argc_orig,
        })
    }
}

#[derive(Debug)]
pub(in crate::engine) struct ConsoleDetours {
    pub(in crate::engine) cmd_addcommand_detour:
        TypedDetour<extern "C" fn(*const c_char, unsafe extern "C" fn())>,
    pub(in crate::engine) com_printf_detour: RawDetour,
}

impl ConsoleDetours {
    #[cfg_attr(
        test,
        allow(
            dead_code,
            reason = "only called from the running game process, not from tests"
        )
    )]
    pub(in crate::engine) fn hook(engine: &QuakeLiveEngine) -> Result<Self, InitError> {
        let cmd_addcommand_detour = EngineFunction::Cmd_AddCommand
            .create_and_enable_generic_detour(
                engine.cmd_addcommand_orig()?,
                engine.callbacks().console.cmd_addcommand,
            )?;

        // SAFETY: the original is a function of the engine and the replacement has the same signature.
        let com_printf_detour = unsafe {
            RawDetour::new(
                engine.com_printf_orig()? as *const (),
                engine.callbacks().console.com_printf as *const (),
            )
            .map_err(InitError::detour_not_created(EngineFunction::Com_Printf))?
        };
        // SAFETY: the detour was created from valid function addresses of the engine.
        unsafe {
            com_printf_detour
                .enable()
                .map_err(InitError::detour_not_enabled(EngineFunction::Com_Printf))?
        };

        Ok(Self {
            cmd_addcommand_detour,
            com_printf_detour,
        })
    }
}

impl QuakeLiveEngine {
    pub(in crate::engine) fn com_printf_orig(
        &self,
    ) -> Result<unsafe extern "C" fn(*const c_char, ...), InitError> {
        self.static_functions.get().map_or_else(
            || {
                cold_path();
                Err(InitError::StaticFunctionNotFound(
                    EngineFunction::Com_Printf.into(),
                ))
            },
            |static_functions| Ok(static_functions.console.com_printf_orig),
        )
    }

    pub(in crate::engine) fn cmd_addcommand_orig(
        &self,
    ) -> Result<extern "C" fn(*const c_char, unsafe extern "C" fn()), InitError> {
        self.static_functions.get().map_or_else(
            || {
                cold_path();
                Err(InitError::StaticFunctionNotFound(
                    EngineFunction::Cmd_AddCommand.into(),
                ))
            },
            |static_functions| Ok(static_functions.console.cmd_addcommand_orig),
        )
    }

    pub(in crate::engine) fn cmd_args_orig(
        &self,
    ) -> Result<extern "C" fn() -> *const c_char, InitError> {
        self.static_functions.get().map_or_else(
            || {
                cold_path();
                Err(InitError::StaticFunctionNotFound(
                    EngineFunction::Cmd_Args.into(),
                ))
            },
            |static_functions| Ok(static_functions.console.cmd_args_orig),
        )
    }

    pub(in crate::engine) fn cmd_argv_orig(
        &self,
    ) -> Result<extern "C" fn(c_int) -> *const c_char, InitError> {
        self.static_functions.get().map_or_else(
            || {
                cold_path();
                Err(InitError::StaticFunctionNotFound(
                    EngineFunction::Cmd_Argv.into(),
                ))
            },
            |static_functions| Ok(static_functions.console.cmd_argv_orig),
        )
    }

    #[cfg_attr(
        not(test),
        allow(
            dead_code,
            reason = "stand-ins for engine symbols that not every test calls"
        )
    )]
    pub(in crate::engine) fn cmd_tokenizestring_orig(
        &self,
    ) -> Result<extern "C" fn(*const c_char) -> *const c_char, InitError> {
        self.static_functions.get().map_or_else(
            || {
                cold_path();
                Err(InitError::StaticFunctionNotFound(
                    EngineFunction::Cmd_Tokenizestring.into(),
                ))
            },
            |static_functions| Ok(static_functions.console.cmd_tokenizestring_orig),
        )
    }

    #[cfg_attr(
        not(test),
        allow(
            dead_code,
            reason = "stand-ins for engine symbols that not every test calls"
        )
    )]
    pub(in crate::engine) fn cbuf_executetext_orig(
        &self,
    ) -> Result<extern "C" fn(cbufExec_t, *const c_char), InitError> {
        self.static_functions.get().map_or_else(
            || {
                cold_path();
                Err(InitError::StaticFunctionNotFound(
                    EngineFunction::Cbuf_ExecuteText.into(),
                ))
            },
            |static_functions| Ok(static_functions.console.cbuf_executetext_orig),
        )
    }

    pub(in crate::engine) fn cmd_executestring_orig(
        &self,
    ) -> Result<extern "C" fn(*const c_char), InitError> {
        self.static_functions.get().map_or_else(
            || {
                cold_path();
                Err(InitError::StaticFunctionNotFound(
                    EngineFunction::Cmd_ExecuteString.into(),
                ))
            },
            |static_functions| Ok(static_functions.console.cmd_executestring_orig),
        )
    }

    pub(in crate::engine) fn cmd_argc_orig(&self) -> Result<extern "C" fn() -> c_int, InitError> {
        self.static_functions.get().map_or_else(
            || {
                cold_path();
                Err(InitError::StaticFunctionNotFound(
                    EngineFunction::Cmd_Argc.into(),
                ))
            },
            |static_functions| Ok(static_functions.console.cmd_argc_orig),
        )
    }

    pub(in crate::engine) fn cmd_addcommand_detour(
        &self,
    ) -> Result<&TypedDetour<extern "C" fn(*const c_char, unsafe extern "C" fn())>, InitError> {
        self.static_detours.get().map_or_else(
            || {
                cold_path();
                Err(InitError::StaticDetourNotFound(
                    EngineFunction::Cmd_AddCommand.into(),
                ))
            },
            |static_detours| Ok(&static_detours.console.cmd_addcommand_detour),
        )
    }

    pub(in crate::engine) fn com_printf_detour(&self) -> Result<&RawDetour, InitError> {
        self.static_detours.get().map_or_else(
            || {
                cold_path();
                Err(InitError::StaticDetourNotFound(
                    EngineFunction::Com_Printf.into(),
                ))
            },
            |static_detours| Ok(&static_detours.console.com_printf_detour),
        )
    }
}

#[cfg(test)]
mod table_accessor_tests {
    use core::ffi::{c_char, c_int};
    use core::ptr;

    use crate::engine::mock_quake_functions::{
        Cbuf_ExecuteText, Cmd_AddCommand, Cmd_Argc, Cmd_Args, Cmd_Argv, Cmd_ExecuteString,
        Cmd_Tokenizestring, Com_Printf,
    };
    use crate::engine::patterns::EngineFunction;
    use crate::engine::types::cbufExec_t;
    use crate::engine::{QuakeLiveEngine, test_helpers};
    use crate::prelude::InitError;

    #[test]
    fn com_printf_orig_when_no_function_set() {
        let quake_engine = test_helpers::default_quake_engine();

        let result = quake_engine.com_printf_orig();
        assert!(result.is_err_and(
            |err| err == InitError::StaticFunctionNotFound(EngineFunction::Com_Printf.into())
        ));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn com_printf_orig_when_orig_function_set() {
        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        let result = quake_engine.com_printf_orig();
        assert!(result.is_ok_and(|func| {
            ptr::fn_addr_eq(func, Com_Printf as unsafe extern "C" fn(*const c_char, ...))
        }));
    }

    #[test]
    fn cmd_addcommand_orig_when_no_function_set() {
        let quake_engine = test_helpers::default_quake_engine();

        let result = quake_engine.cmd_addcommand_orig();
        assert!(
            result.is_err_and(|err| err
                == InitError::StaticFunctionNotFound(EngineFunction::Cmd_AddCommand.into()))
        );
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn cmd_addcommand_orig_when_orig_function_set() {
        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        let result = quake_engine.cmd_addcommand_orig();
        assert!(result.is_ok_and(|func| ptr::fn_addr_eq(
            func,
            Cmd_AddCommand as extern "C" fn(*const c_char, unsafe extern "C" fn())
        )));
    }

    #[test]
    fn cmd_args_orig_when_no_function_set() {
        let quake_engine = test_helpers::default_quake_engine();

        let result = quake_engine.cmd_args_orig();
        assert!(result.is_err_and(
            |err| err == InitError::StaticFunctionNotFound(EngineFunction::Cmd_Args.into())
        ));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn cmd_args_orig_when_orig_function_set() {
        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        let result = quake_engine.cmd_args_orig();
        assert!(
            result.is_ok_and(|func| ptr::fn_addr_eq(
                func,
                Cmd_Args as extern "C" fn() -> *const c_char
            ))
        );
    }

    #[test]
    fn cmd_argv_orig_when_no_function_set() {
        let quake_engine = test_helpers::default_quake_engine();

        let result = quake_engine.cmd_argv_orig();
        assert!(result.is_err_and(
            |err| err == InitError::StaticFunctionNotFound(EngineFunction::Cmd_Argv.into())
        ));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn cmd_argv_orig_when_orig_function_set() {
        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        let result = quake_engine.cmd_argv_orig();
        assert!(result.is_ok_and(|func| ptr::fn_addr_eq(
            func,
            Cmd_Argv as extern "C" fn(c_int) -> *const c_char
        )));
    }

    #[test]
    fn cmd_tokenizestring_orig_when_no_function_set() {
        let quake_engine = test_helpers::default_quake_engine();

        let result = quake_engine.cmd_tokenizestring_orig();
        assert!(result.is_err_and(|err| err
            == InitError::StaticFunctionNotFound(EngineFunction::Cmd_Tokenizestring.into())));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn cmd_tokenizestring_orig_when_orig_function_set() {
        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        let result = quake_engine.cmd_tokenizestring_orig();
        assert!(result.is_ok_and(|func| ptr::fn_addr_eq(
            func,
            Cmd_Tokenizestring as extern "C" fn(*const c_char) -> *const c_char
        )));
    }

    #[test]
    fn cbuf_exectutetext_orig_when_no_function_set() {
        let quake_engine = test_helpers::default_quake_engine();

        let result = quake_engine.cbuf_executetext_orig();
        assert!(
            result.is_err_and(|err| err
                == InitError::StaticFunctionNotFound(EngineFunction::Cbuf_ExecuteText.into()))
        );
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn cbuf_executetext_orig_when_orig_function_set() {
        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        let result = quake_engine.cbuf_executetext_orig();
        assert!(result.is_ok_and(|func| ptr::fn_addr_eq(
            func,
            Cbuf_ExecuteText as extern "C" fn(cbufExec_t, *const c_char)
        )));
    }

    #[test]
    fn cmd_executestring_orig_when_no_function_set() {
        let quake_engine = test_helpers::default_quake_engine();

        let result = quake_engine.cmd_executestring_orig();
        assert!(result.is_err_and(|err| err
            == InitError::StaticFunctionNotFound(EngineFunction::Cmd_ExecuteString.into())));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn cmd_executestring_orig_when_orig_function_set() {
        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        let result = quake_engine.cmd_executestring_orig();
        assert!(result.is_ok_and(|func| ptr::fn_addr_eq(
            func,
            Cmd_ExecuteString as extern "C" fn(*const c_char)
        )));
    }

    #[test]
    fn cmd_argc_orig_when_no_function_set() {
        let quake_engine = test_helpers::default_quake_engine();

        let result = quake_engine.cmd_argc_orig();
        assert!(result.is_err_and(
            |err| err == InitError::StaticFunctionNotFound(EngineFunction::Cmd_Argc.into())
        ));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn cmd_argc_orig_when_orig_function_set() {
        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        let result = quake_engine.cmd_argc_orig();
        assert!(
            result.is_ok_and(|func| ptr::fn_addr_eq(func, Cmd_Argc as extern "C" fn() -> c_int))
        );
    }

    #[test]
    fn cmd_addcommand_detour_when_no_detour_set() {
        let quake_engine = test_helpers::default_quake_engine();

        let result = quake_engine.cmd_addcommand_detour();
        assert!(result.is_err_and(
            |err| err == InitError::StaticDetourNotFound(EngineFunction::Cmd_AddCommand.into())
        ));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn cmd_addcommand_detour_when_detour_set() {
        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        let result = quake_engine.cmd_addcommand_detour();
        assert!(result.is_ok());
    }

    #[test]
    fn com_printf_detour_when_no_detour_set() {
        let quake_engine = test_helpers::default_quake_engine();

        let result = quake_engine.com_printf_detour();
        assert!(result.is_err_and(
            |err| err == InitError::StaticDetourNotFound(EngineFunction::Com_Printf.into())
        ));
    }

    #[test]
    #[cfg_attr(miri, ignore)]
    fn com_printf_detour_when_detour_set() {
        let quake_engine = QuakeLiveEngine {
            static_functions: test_helpers::default_static_functions().into(),
            static_detours: test_helpers::default_static_detours().into(),
            ..test_helpers::default_quake_engine()
        };

        let result = quake_engine.com_printf_detour();
        assert!(result.is_ok());
    }
}

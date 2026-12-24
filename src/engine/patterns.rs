use core::ptr;

use derive_more::Display;
use detour::{Function, HookableWith, TypedDetour};

#[cfg(target_os = "linux")]
use crate::engine::modules::CodeSegment;
use crate::prelude::*;

/// Why the search for a function in a module found nothing.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, Eq, PartialEq, Display)]
pub(crate) enum SearchError {
    /// The module has no code segments, so it is not loaded.
    #[display("the module has no code segments")]
    NoModule,
    /// No code segment of the module contains the pattern.
    #[display("no code segment matches the pattern")]
    NoMatch,
}

#[cfg(target_os = "linux")]
impl SearchError {
    /// The setup error that names the engine `function` this search was for.
    pub(crate) fn for_function(self, function: impl Into<QuakeLiveFunction>) -> InitError {
        InitError::StaticFunctionNotFound(function.into())
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn pattern_search_module<T>(
    segments: &[CodeSegment],
    ql_func: T,
) -> Result<usize, SearchError>
where
    T: FunctionPattern,
{
    if segments.is_empty() {
        return Err(SearchError::NoModule);
    }
    segments
        .iter()
        .find_map(|segment| {
            let code = ptr::with_exposed_provenance::<u8>(segment.start);
            // SAFETY: the loader lists the segment as readable code of the module.
            unsafe { pattern_search(code, segment.len, &ql_func) }
                .map(|offset| segment.start + offset)
        })
        .ok_or(SearchError::NoMatch)
}

#[cfg(target_os = "linux")]
/// The offset of the first match in the `length` bytes at `code`.
///
/// # Safety
///
/// `code` must be readable for `length` bytes.
unsafe fn pattern_search<T>(code: *const u8, length: usize, ql_func: &T) -> Option<usize>
where
    T: FunctionPattern,
{
    let pattern = ql_func.pattern();
    let mask = ql_func.mask();
    let starts = (length + 1).saturating_sub(pattern.len());
    (0..starts).find(|i| {
        (0..pattern.len())
            .filter(|j| mask[*j] == b'X')
            // SAFETY: the pattern ends within the `length` bytes the caller guarantees.
            .all(|j| pattern[j] == unsafe { code.add(*i + j).read() })
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Display)]
#[allow(
    non_camel_case_types,
    missing_docs,
    reason = "the variants are the C symbol names of the engine functions"
)]
pub enum EngineFunction {
    Com_Printf,
    Cmd_AddCommand,
    Cmd_Args,
    Cmd_Argv,
    Cmd_Argc,
    Cmd_Tokenizestring,
    Cbuf_ExecuteText,
    Cvar_FindVar,
    Cvar_Get,
    Cvar_GetLimit,
    Cvar_Set2,
    SV_SendServerCommand,
    SV_ExecuteClientCommand,
    SV_Shutdown,
    SV_Map_f,
    SV_ClientEnterWorld,
    SV_SetConfigstring,
    SV_GetConfigstring,
    SV_DropClient,
    Sys_SetModuleOffset,
    SV_SpawnServer,
    Cmd_ExecuteString,
    #[cfg(any(all(target_os = "linux", feature = "steam-query-limit"), test))]
    SV_HandleSteamPacket,
    #[cfg(any(all(target_os = "linux", feature = "zmq-rcon-fix"), test))]
    Zsock_SetRouterMandatory,
    #[cfg(any(all(target_os = "linux", feature = "zmq-rcon-fix"), test))]
    Rcon_SocketInit,
    #[cfg(any(all(target_os = "linux", feature = "botlib-route-fix"), test))]
    AAS_AreaRouteToGoalArea,
    #[cfg(any(target_os = "linux", test))]
    FS_ReadFile,
    #[cfg(any(target_os = "linux", test))]
    FS_FreeFile,
    #[cfg(any(target_os = "linux", test))]
    FS_ListFilteredFiles,
    #[cfg(any(target_os = "linux", test))]
    FS_FreeFileList,
    #[cfg(any(target_os = "linux", test))]
    Workshop_AddInstalledItem,
}

/// A function of the game module (`qagame`) that is found by its byte pattern.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Display)]
#[allow(
    non_camel_case_types,
    missing_docs,
    reason = "the variants are the C symbol names of the game functions"
)]
pub enum GameFunction {
    ClientConnect,
    G_StartKamikaze,
    ClientSpawn,
    G_Damage,
    #[cfg(any(all(target_os = "linux", feature = "last-standing-fix"), test))]
    FtLastStanding,
    FireWeapon,
    G_StatsMedal,
    G_StatsFlagStatus,
    G_AddEvent,
    #[cfg(any(all(target_os = "linux", feature = "target-push-fix"), test))]
    G_Sound,
    #[cfg(any(target_os = "linux", test))]
    CheckPrivileges,
    Touch_Item,
    LaunchItem,
    #[cfg(any(target_os = "linux", test))]
    Drop_Item,
    G_FreeEntity,
    G_SpawnGEntityFromSpawnVars,
    CaScoreboard,
    CtfScoreboard,
    FfaScoreboard,
    FtScoreboard,
    RrScoreboard,
    TdmScoreboard,
    #[cfg(any(all(target_os = "linux", feature = "clientkick-fix"), test))]
    Cmd_Callvote_f,
    #[cfg(any(all(target_os = "linux", feature = "race-hooks"), test))]
    RacePointTouch,
}

/// An entry of the call table of the game module. The address is read from the table, there is no pattern.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Display)]
#[allow(
    non_camel_case_types,
    missing_docs,
    reason = "the variants are the C symbol names of the game functions"
)]
pub enum VmEntry {
    G_InitGame,
    G_ShutdownGame,
    G_RunFrame,
}

/// Any function the crate looks up or hooks, to name it in errors and logs.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Display)]
pub enum QuakeLiveFunction {
    /// A function of the engine.
    Engine(EngineFunction),
    /// A function of the game module.
    Game(GameFunction),
    /// An entry of the call table of the game module.
    Vm(VmEntry),
}

impl From<EngineFunction> for QuakeLiveFunction {
    fn from(function: EngineFunction) -> Self {
        Self::Engine(function)
    }
}

impl From<GameFunction> for QuakeLiveFunction {
    fn from(function: GameFunction) -> Self {
        Self::Game(function)
    }
}

impl From<VmEntry> for QuakeLiveFunction {
    fn from(function: VmEntry) -> Self {
        Self::Vm(function)
    }
}

/// A function that can be hooked.
pub trait QuakeLiveSymbol: Copy + Into<QuakeLiveFunction> {
    /// Creates a detour of the function and enables it right away.
    #[inline]
    fn create_and_enable_generic_detour<T, D>(
        &self,
        function: T,
        replacement: D,
    ) -> Result<TypedDetour<T>, InitError>
    where
        T: HookableWith<D>,
        D: Function,
    {
        let symbol: QuakeLiveFunction = (*self).into();
        // SAFETY: the original and the replacement are functions with the same signature.
        let detour = unsafe { TypedDetour::new(function, replacement) }
            .map_err(InitError::detour_not_created(symbol))?;
        // SAFETY: the detour was created from valid function addresses of the engine.
        unsafe {
            detour
                .enable()
                .map_err(InitError::detour_not_enabled(symbol))?
        };

        Ok(detour)
    }
}

impl QuakeLiveSymbol for EngineFunction {}
impl QuakeLiveSymbol for GameFunction {}
impl QuakeLiveSymbol for VmEntry {}

#[cfg(any(target_os = "linux", test))]
/// A function that is found by a byte pattern with a mask (`X` compares, `-` is a wildcard).
pub trait FunctionPattern {
    /// The bytes of the beginning of the function.
    fn pattern(&self) -> &[u8];
    /// Which bytes of the pattern have to match.
    fn mask(&self) -> &[u8];
}

#[cfg(any(target_os = "linux", test))]
fn engine_pattern(function: &EngineFunction) -> &'static [u8] {
    match function {
            EngineFunction::Com_Printf => b"\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x84\xc0\x48\x89\xb4\x24\x00\x00\x00\x00\x48\x89\x94\x24\x00\x00\x00\x00\x48\x89\x8c\x24\x00\x00\x00\x00\x4c\x89\x84\x24\x00\x00\x00\x00",
            EngineFunction::Cmd_AddCommand => b"\x41\x55\x49\x89\xf5\x41\x54\x49\x89\xfc\x55\x53\x48\x83\xec\x00\x48\x8b\x1d\x00\x00\x00\x00\x48\x85\xdb\x75\x00\xeb\x00\x66\x90\x48\x8b\x1b\x48\x85\xdb\x74\x00\x48\x8b\x73\x00\x4c\x89\xe7",
            EngineFunction::Cmd_Args => b"\x8b\x05\x00\x00\x00\x00\xc6\x05\x00\x00\x00\x00\x00\x83\xf8\x00\x0f\x8e\x00\x00\x00\x00\x41\x54\x44\x8d\x60\x00",
            EngineFunction::Cmd_Argv => b"\x3b\x3d\x00\x00\x00\x00\xb8\x00\x00\x00\x00\x73\x00\x48\x63\xff\x48\x8b\x04\xfd\x00\x00\x00\x00\xf3\xc3",
            EngineFunction::Cmd_Argc => b"\x8b\x05\x00\x00\x00\x00\xc3",
            EngineFunction::Cmd_Tokenizestring => b"\x48\x85\xff\x53\xc7\x05\x00\x00\x00\x00\x00\x00\x00\x00\x48\x89\xfb\x0f\x84\x00\x00\x00\x00\x48\x89\xfe",
            EngineFunction::Cbuf_ExecuteText => b"\x83\xff\x00\x74\x00\x83\xff\x00\x74\x00\x85\xff\x74\x00\xbe\x00\x00\x00\x00\x31\xff\x31\xc0\xe9\x00\x00\x00\x00\x0f\x1f\x40\x00\x48\x85\xf6\x74\x00\x80\x3e\x00\x75\x00\xe9\x00\x00\x00\x00\x90",
            EngineFunction::Cvar_FindVar => b"\x55\x48\x89\xfd\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x48\x8b\x1c\xc5\x00\x00\x00\x00\x48\x85\xdb\x75\x00\xeb\x00\x0f\x1f\x00\x48\x8b\x5b\x00\x48\x85\xdb\x74\x00\x48\x8b\x33\x48\x89\xef",
            EngineFunction::Cvar_Get => b"\x41\x56\x48\x85\xff\x41\x55\x41\x89\xd5\x41\x54\x49\x89\xf4\x55\x48\x89\xfd\x53\x0f\x84\x00\x00\x00\x00\x48\x85\xf6\x0f\x84\x00\x00\x00\x00\x48\x89\xef\xe8\x00\x00\x00\x00\x85\xc0",
            EngineFunction::Cvar_GetLimit => b"\x41\x57\x45\x89\xc7\x41\x56\x49\x89\xd6\x41\x55\x49\x89\xcd\x41\x54\x49\x89\xf4\x31\xf6\x55\x48\x89\xfd\x48\x89\xd7\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x66\x0f\x14\xc0\x31\xf6\x4c\x89\xef",
            EngineFunction::Cvar_Set2 => b"\x41\x57\x31\xc0\x41\x56\x41\x89\xd6\x48\x89\xf2\x41\x55\x41\x54\x49\x89\xf4\x48\x89\xfe\x55\x48\x89\xfd\xbf\x00\x00\x00\x00\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x48\x89\xef\xe8\x00\x00\x00\x00",
            EngineFunction::SV_SendServerCommand => b"\x41\x55\x41\x54\x55\x48\x89\xfd\x53\x48\x81\xec\x00\x00\x00\x00\x84\xc0\x48\x89\x94\x24\x00\x00\x00\x00\x48\x89\x8c\x24\x00\x00\x00\x00\x4c\x89\x84\x24\x00\x00\x00\x00\x4c\x89\x8c\x24\x00\x00\x00\x00",
            EngineFunction::SV_ExecuteClientCommand => b"\x41\x55\x41\x89\xd5\x41\x54\x49\x89\xfc\x48\x89\xf7\x55\xbd\x00\x00\x00\x00\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x48\x8b\x1d\x00\x00\x00\x00\x48\x85\xdb\x75\x00\xe9\x00\x00\x00\x00\x66\x90",
            EngineFunction::SV_Shutdown => b"\x48\x8b\x05\x00\x00\x00\x00\x48\x85\xc0\x74\x00\x44\x8b\x50\x00\x45\x85\xd2\x75\x00\xf3\xc3",
            EngineFunction::SV_Map_f => b"\x41\x55\xbf\x00\x00\x00\x00\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00\xbf\x00\x00\x00\x00\x48\x89\xc5",
            EngineFunction::SV_ClientEnterWorld => b"\x41\x55\x31\xc0\x49\xbd\x00\x00\x00\x00\x00\x00\x00\x00\x41\x54\x49\x89\xf4\x48\x8d\xb7\x00\x00\x00\x00\x55\x53\x48\x89\xfb\xbf\x00\x00\x00\x00\x48\x89\xdd\x48\x83\xec\x00\xe8\x00\x00\x00\x00",
            EngineFunction::SV_SetConfigstring => b"\x41\x57\x41\x56\x41\x55\x41\x54\x41\x89\xfc\x55\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\x81\xff\x00\x00\x00\x00\x48\x89\x74\x24\x00",
            EngineFunction::SV_GetConfigstring => b"\x41\x54\x85\xd2\x49\x89\xf4\x55\x89\xd5\x53\x48\x63\xdf\x7e\x00\x81\xfb\x00\x00\x00\x00\x77\x00\x48\x8b\x34\xdd\x00\x00\x00\x00\x48\x85\xf6\x74\x00\x5b\x89\xea\x4c\x89\xe7\x5d\x41\x5c",
            EngineFunction::SV_DropClient => b"\x41\x54\x55\x48\x89\xfd\x53\x48\x83\xec\x00\x83\x3f\x00\x0f\x84\x00\x00\x00\x00",
            EngineFunction::Sys_SetModuleOffset => b"\x55\x48\x89\xf2\x31\xc0\x48\x89\xf5\x48\x89\xfe\x53\x48\x89\xfb\xbf\x00\x00\x00\x00\x48\x83\xec\x00\xe8\x00\x00\x00\x00\xbf\x00\x00\x00\x00\xb9\x00\x00\x00\x00\x48\x89\xde\xf3\xa6\x74\x00",
            EngineFunction::SV_SpawnServer => b"\x41\x55\x41\x54\x41\x89\xf4\x55\x48\x89\xfd\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00\x31\xc0\xbf\x00\x00\x00\x00",
            EngineFunction::Cmd_ExecuteString => b"\x41\x54\x49\x89\xfc\x55\x53\xe8\x00\x00\x00\x00\x44\x8b\x0d\x00\x00\x00\x00\x45\x85\xc9\x0f\x84\x00\x00\x00\x00\x48\x8b\x1d\x00\x00\x00\x00\xbd\x00\x00\x00\x00\x48\x85\xdb\x75\x00\xeb\x00\x90",
            #[cfg(any(all(target_os = "linux", feature = "steam-query-limit"), test))]
            EngineFunction::SV_HandleSteamPacket => b"\x8b\x15\x00\x00\x00\x00\x31\xc0\x85\xd2\x75\x00\xc3",
            #[cfg(any(all(target_os = "linux", feature = "zmq-rcon-fix"), test))]
            EngineFunction::Zsock_SetRouterMandatory => b"\x53\x48\x89\xfb\x48\x83\xec\x10\x48\x85\xff\x89\x74\x24\x0c\x0f\x84\x00\x00\x00\x00\xe8\x00\x00\x00\x00\x83\xf8\x06\x48\x89\xdf\x75\x00\xe8\x00\x00\x00\x00\x48\x8d\x54\x24\x0c\xb9\x04\x00\x00\x00\xbe\x21\x00\x00\x00\x48\x89\xc7\xe8\x00\x00\x00\x00\x85",
            #[cfg(any(all(target_os = "linux", feature = "zmq-rcon-fix"), test))]
            EngineFunction::Rcon_SocketInit => b"\xbf\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00\x48\x8b\x3d\x00\x00\x00\x00\xe8\x00\x00\x00\x00\x48\x89\x05\x00\x00\x00\x00\x5b",
            #[cfg(any(all(target_os = "linux", feature = "botlib-route-fix"), test))]
            EngineFunction::AAS_AreaRouteToGoalArea => b"\x8b\x05\x00\x00\x00\x00\x85\xc0\x74\x00\x41\x57\x41\x56\x4d\x89\xc6\x41\x55\x4d\x89\xcd\x41\x54\x55\x89\xd5\x53\x89\xfb\x48\x83\xec\x00\x39\xd7\x0f\x84\x00\x00\x00\x00\x85\xff\x7e\x00\x8b\x05\x00\x00\x00\x00\x39\xc7\x7d\x00\x85\xd2\x7e\x00\x39\xc2\x49\x89\xf7\x41\x89\xcc\x7c\x00",
            #[cfg(any(target_os = "linux", test))]
            EngineFunction::FS_ReadFile => b"\x41\x55\x41\x54\x55\x48\x89\xf5\x53\x48\x89\xfb\x48\x83\xec\x00\x48\x83\x3d\x00\x00\x00\x00\x00",
            #[cfg(any(target_os = "linux", test))]
            EngineFunction::FS_FreeFile => b"\x48\x83\x3d\x00\x00\x00\x00\x00\x53\x48\x89\xfb\x74\x00\x48\x85\xdb\x74\x00",
            #[cfg(any(target_os = "linux", test))]
            EngineFunction::FS_ListFilteredFiles => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x48\x89\xd5\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00",
            #[cfg(any(target_os = "linux", test))]
            EngineFunction::FS_FreeFileList => b"\x55\x48\x89\xfd\x53\x48\x83\xec\x00\x48\x83\x3d\x00\x00\x00\x00\x00\x74\x00\x48\x85\xed",
            #[cfg(any(target_os = "linux", test))]
            EngineFunction::Workshop_AddInstalledItem => b"\x41\x54\x41\xb8\x00\x00\x00\x00\x41\x89\xf4\x55\x53\x48\x89\xfb\x48\x89\xde\x48\x81\xec\x00\x00\x00\x00\x48\x8b\x3d\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\x48\xc7\x44\x24\x00\x00\x00\x00\x00\xc7\x44\x24\x00\x00\x00\x00\x00\x48\x8d\x54\x24\x00\x48\x8b\x07\x4c\x8d\x4c\x24\x00\x48\x8d\x4c\x24\x00\xff\x90\x00\x00\x00\x00\xb8\x00\x00\x00\x00\x31\xd2\xeb\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x83\xc2\x01\x48\x05\x08\x10\x00\x00\x81\xfa\x00\x01\x00\x00",
        }
}

#[cfg(any(target_os = "linux", test))]
fn game_pattern(function: &GameFunction) -> &'static [u8] {
    match function {
            GameFunction::ClientConnect => b"\x41\x57\x4c\x63\xff\x41\x56\x41\x89\xf6\x41\x55\x41\x54\x55\x4c\x89\xfd\x48\xc1\xe5\x00\x53\x89\xfb\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x2d\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00",
            GameFunction::G_StartKamikaze => b"\x41\x55\x31\xc0\x41\x54\x55\x48\x89\xfd\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00",
            GameFunction::ClientSpawn => b"\x41\x57\x41\x56\x49\x89\xfe\x41\x55\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\xbf\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0",
            GameFunction::G_Damage => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x89\xfb\x48\x81\xec\x00\x00\x00\x00\x44\x8b\x97\x00\x00\x00\x00\x48\x8b\xaf\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00",
            #[cfg(any(all(target_os = "linux", feature = "last-standing-fix"), test))]
            GameFunction::FtLastStanding => b"\x53\x89\xfb\x48\x83\xec\x10\xe8\x00\x00\x00\x00\x83\xf8\x03\x74\x0f\x48\x83\xc4\x10\x5b\xc3\x66\x0f\x1f\x84\x00\x00\x00\x00\x00\x48\x8b\x05\x00\x00\x00\x00\x44\x8b\x88\x9c\x1d\x00\x00\x45\x85",
            GameFunction::FireWeapon => b"\x41\x56\x41\x55\x41\x54\x55\x53\x48\x89\xfb\x48\x83\xec\x00\x48\x8b\xbf\x00\x00\x00\x00",
            GameFunction::G_StatsMedal => b"\x41\x57\x49\x89\xf7\x31\xf6\x41\x56\x41\x89\xd6\x41\x55\x41\x54",
            GameFunction::G_StatsFlagStatus => b"\x41\x57\x41\x56\x41\x89\xfe\x41\x55\x41\x54\x41\x89\xf4\x31\xf6",
            GameFunction::G_AddEvent => b"\x85\xf6\x74\x00\x48\x8b\x8f\x00\x00\x00\x00\x48\x85\xc9\x74\x00\x8b\x81\x00\x00\x00\x00\x25\x00\x00\x00\x00\x05\x00\x00\x00\x00\x25\x00\x00\x00\x00\x09\xf0\x89\x81\x00\x00\x00\x00",
            #[cfg(any(all(target_os = "linux", feature = "target-push-fix"), test))]
            GameFunction::G_Sound => b"\x53\x48\x81\xc7\x00\x00\x00\x00\x89\xd3\xbe\x00\x00\x00\x00\xe8\x00\x00\x00\x00\x89\x98\x00\x00\x00\x00\x5b\xc3",
            #[cfg(any(target_os = "linux", test))]
            GameFunction::CheckPrivileges => b"\x41\x56\x89\x15\x00\x00\x00\x00\x49\x89\xfe\x48\x8d\x3d\x00\x00\x00\x00\x41\x55\x41\x89\xd5\x41\x54\x49\x89\xf4\x55\x31\xed\x53\x48\x8d\x1d\x00\x00\x00\x00\xeb\x00\x0f\x1f\x80\x00\x00\x00\x00",
            GameFunction::Touch_Item => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x89\xf3\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x86\x00\x00\x00\x00\x4d\x85\xc0\x74\x00\x8b\x96\x00\x00\x00\x00\x85\xd2\x7e\x00\x4c\x8b\x35\x00\x00\x00\x00",
            GameFunction::LaunchItem => b"\x41\x55\x31\xc0\x49\x89\xf5\x41\x54\x49\x89\xd4\x55\x48\x89\xfd",
            #[cfg(any(target_os = "linux", test))]
            GameFunction::Drop_Item => b"\x41\x54\x31\xc9\x31\xd2\x49\x89\xf4\x55\x53\x48\x89\xfb\x48\x83\xec\x00",
            GameFunction::G_SpawnGEntityFromSpawnVars => b"\x41\x56\x31\xc0\x41\x55\x41\x54\x55\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00",
            GameFunction::G_FreeEntity => b"\x48\x8b\x05\x00\x00\x00\x00\x53\x48\x89\xfb\x48\x8b\x00\xff\x90\x00\x00\x00\x00\x8b\x83\x00\x00\x00\x00\x85\xc0\x74\x00\x5b\xc3",
            GameFunction::CaScoreboard => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x25\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xc6\x84\x24\x00\x00\x00\x00\x00\x41\x8b\x4c\x24\x00\x85\xc9\x0f\x8e\x00\x00\x00\x00\x48\x8d\x84\x24\x00\x00\x00\x00\x49\x8d\x5c\x24\x00\xc7\x44\x24\x00\x00\x00\x00\x00",
            GameFunction::CtfScoreboard => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x35\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\x48\x89\xbc\x24\x00\x00\x00\x00\xc6\x84\x24\x00\x00\x00\x00\x00\x45\x8b\x46\x00",
            GameFunction::FfaScoreboard => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x25\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xc6\x84\x24\x00\x00\x00\x00\x00\x45\x8b\x5c\x24\x00",
            GameFunction::FtScoreboard => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x35\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\x48\x89\xbc\x24\x00\x00\x00\x00\xc6\x84\x24\x00\x00\x00\x00\x00\x41\x8b\x4e\x00",
            GameFunction::RrScoreboard => b"\x41\x57\xb9\x00\x00\x00\x00\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x48\x8b\x1d\x00\x00\x00\x00",
            GameFunction::TdmScoreboard => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x35\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\x48\x89\xbc\x24\x00\x00\x00\x00\xc6\x84\x24\x00\x00\x00\x00\x00\x45\x8b\x4e\x00",
            #[cfg(any(all(target_os = "linux", feature = "clientkick-fix"), test))]
            GameFunction::Cmd_Callvote_f => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x48\x89\xfd\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00",
            #[cfg(any(all(target_os = "linux", feature = "race-hooks"), test))]
            GameFunction::RacePointTouch => b"\x41\x55\x41\x54\x55\x48\x89\xf5\x53\x48\x83\xec\x00\x48\x8b\x9e\x00\x00\x00\x00",
    }
}

#[cfg(any(target_os = "linux", test))]
fn engine_mask(function: &EngineFunction) -> &'static [u8] {
    match function {
        EngineFunction::Com_Printf => b"XXXXXXX----XXXXXX----XXXX----XXXX----XXXX----",
        EngineFunction::Cmd_AddCommand => b"XXXXXXXXXXXXXXX-XXX----XXXX-X-XXXXXXXXX-XXX-XXX",
        EngineFunction::Cmd_Args => b"XX----XX-----XX-XX----XXXXX-",
        EngineFunction::Cmd_Argv => b"XX----X----X-XXXXXXX----XX",
        EngineFunction::Cmd_Argc => b"XX----X",
        EngineFunction::Cmd_Tokenizestring => b"XXXXXX--------XXXXX----XXX",
        EngineFunction::Cbuf_ExecuteText => b"XX-X-XX-X-XXX-X----XXXXX----XXX-XXXX-XX-X-X----X",
        EngineFunction::Cvar_FindVar => b"XXXXXXXX-X----XXXX----XXXX-X-XXXXXX-XXXX-XXXXXX",
        EngineFunction::Cvar_Get => b"XXXXXXXXXXXXXXXXXXXXXX----XXXXX----XXXX----XX",
        EngineFunction::Cvar_GetLimit => b"XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX-X----XXXXXXXXX",
        EngineFunction::Cvar_Set2 => b"XXXXXXXXXXXXXXXXXXXXXXXXXXX----XXXX-X----XXXX----",
        EngineFunction::SV_SendServerCommand => {
            b"XXXXXXXXXXXX----XXXXXX----XXXX----XXXX----XXXX----"
        }
        EngineFunction::SV_ExecuteClientCommand => {
            b"XXXXXXXXXXXXXXX----XXXX-X----XXX----XXXX-X----XX"
        }
        EngineFunction::SV_Shutdown => b"XXX----XXXX-XXX-XXXX-XX",
        EngineFunction::SV_Map_f => b"XXX----XXXXXXX----XXXXX----XXXX----XXX----X----XXX",
        EngineFunction::SV_ClientEnterWorld => b"XXXXXX--------XXXXXXXX----XXXXXX----XXXXXX-X----",
        EngineFunction::SV_SetConfigstring => b"XXXXXXXXXXXXXXXX----XXXXX----XXXX----XXXX----XXXX-",
        EngineFunction::SV_GetConfigstring => b"XXXXXXXXXXXXXXX-XX----X-XXXX----XXXX-XXXXXXXXX",
        EngineFunction::SV_DropClient => b"XXXXXXXXXX-XX-XX----",
        EngineFunction::Sys_SetModuleOffset => b"XXXXXXXXXXXXXXXXX----XXX-X----X----X----XXXXXX-",
        EngineFunction::SV_SpawnServer => b"XXXXXXXXXXXXXXX----XXXXX----XXXX----XXX----XXX----",
        EngineFunction::Cmd_ExecuteString => b"XXXXXXXX----XXX----XXXXX----XXX----X----XXXX-X-X",
        #[cfg(any(all(target_os = "linux", feature = "steam-query-limit"), test))]
        EngineFunction::SV_HandleSteamPacket => b"XX----XXXXX-X",
        #[cfg(any(all(target_os = "linux", feature = "zmq-rcon-fix"), test))]
        EngineFunction::Zsock_SetRouterMandatory => {
            b"XXXXXXXXXXXXXXXXX----X----XXXXXXX-X----XXXXXXXXXXXXXXXXXXX----X"
        }
        #[cfg(any(all(target_os = "linux", feature = "zmq-rcon-fix"), test))]
        EngineFunction::Rcon_SocketInit => b"X----XXX----XXX----X----XXX----X",
        #[cfg(any(all(target_os = "linux", feature = "botlib-route-fix"), test))]
        EngineFunction::AAS_AreaRouteToGoalArea => {
            b"XX----XXX-XXXXXXXXXXXXXXXXXXXXXXX-XXXX----XXX-XX----XXX-XXX-XXXXXXXXX-"
        }
        #[cfg(any(target_os = "linux", test))]
        EngineFunction::FS_ReadFile => b"XXXXXXXXXXXXXXX-XXX-----",
        #[cfg(any(target_os = "linux", test))]
        EngineFunction::FS_FreeFile => b"XXX-----XXXXX-XXXX-",
        #[cfg(any(target_os = "linux", test))]
        EngineFunction::FS_ListFilteredFiles => b"XXXXXXXXXXXXXXXX----XXXXX----",
        #[cfg(any(target_os = "linux", test))]
        EngineFunction::FS_FreeFileList => b"XXXXXXXX-XXX-----X-XXX",
        #[cfg(any(target_os = "linux", test))]
        EngineFunction::Workshop_AddInstalledItem => {
            b"XXXX----XXXXXXXXXXXXXX----XXX----XXXXX----XXXX----XXXXXX-----XXX-----XXXX-XXXXXXX-XXXX-XX----X----XXX-----------XXXXXXXXXXXXXXX"
        }
    }
}

#[cfg(any(target_os = "linux", test))]
fn game_mask(function: &GameFunction) -> &'static [u8] {
    match function {
        GameFunction::ClientConnect => b"XXXXXXXXXXXXXXXXXXXXX-XXXXXX----XXX----XXXXX----",
        GameFunction::G_StartKamikaze => b"XXXXXXXXXXXXXX-X----",
        GameFunction::ClientSpawn => b"XXXXXXXXXXXXXXXX----XXX----XXXXX----XXXX----XX",
        GameFunction::G_Damage => b"XXXXXXXXXXXXXXXX----XXX----XXX----XXXXX----",
        #[cfg(any(all(target_os = "linux", feature = "last-standing-fix"), test))]
        GameFunction::FtLastStanding => b"XXXXXXXX----XXXXXXXXXXXXXXXXXXXXXXX----XXXXXXXXX",
        GameFunction::FireWeapon => b"XXXXXXXXXXXXXX-XXX----",
        GameFunction::G_StatsMedal => b"XXXXXXXXXXXXXXXX",
        GameFunction::G_StatsFlagStatus => b"XXXXXXXXXXXXXXXX",
        GameFunction::G_AddEvent => b"XXX-XXX----XXXX-XX----X----X----X----XXXX----",
        #[cfg(any(all(target_os = "linux", feature = "target-push-fix"), test))]
        GameFunction::G_Sound => b"XXXX----XXX----X----XX----XX",
        #[cfg(any(target_os = "linux", test))]
        GameFunction::CheckPrivileges => b"XXXX----XXXXXX----XXXXXXXXXXXXXXXXX----X-XXX----",
        GameFunction::Touch_Item => b"XXXXXXXXXXXXXXXX----XXX----XXXX-XX----XXX-XXX----",
        GameFunction::LaunchItem => b"XXXXXXXXXXXXXXXX",
        #[cfg(any(target_os = "linux", test))]
        GameFunction::Drop_Item => b"XXXXXXXXXXXXXXXXX-",
        GameFunction::G_SpawnGEntityFromSpawnVars => b"XXXXXXXXXXXXX-X----",
        GameFunction::G_FreeEntity => b"XXX----XXXXXXXXX----XX----XXX-XX",
        GameFunction::CaScoreboard => {
            b"XXXXXXXXXXXXX----XXX----XXXXX----XXXX----XXXXX-----XXXX-XXXX----XXXX----XXXX-XXX-----"
        }
        GameFunction::CtfScoreboard => {
            b"XXXXXXXXXXXXX----XXX----XXXXX----XXXX----XXXXXX----XXX-----XXX-"
        }
        GameFunction::FfaScoreboard => b"XXXXXXXXXXXXX----XXX----XXXXX----XXXX----XXXXX-----XXXX-",
        GameFunction::FtScoreboard => {
            b"XXXXXXXXXXXXX----XXX----XXXXX----XXXX----XXXXXX----XXX-----XXX-"
        }
        GameFunction::RrScoreboard => b"XXX----XXXXXXXXXXX----XXX----",
        GameFunction::TdmScoreboard => {
            b"XXXXXXXXXXXXX----XXX----XXXXX----XXXX----XXXXXX----XXX-----XXX-"
        }
        #[cfg(any(all(target_os = "linux", feature = "clientkick-fix"), test))]
        GameFunction::Cmd_Callvote_f => b"XXXXXXXXXXXXXXXX----XXXXX----XXXX----XXX----",
        #[cfg(any(all(target_os = "linux", feature = "race-hooks"), test))]
        GameFunction::RacePointTouch => b"XXXXXXXXXXXX-XXX----",
    }
}

#[cfg(any(target_os = "linux", test))]
impl<T: FunctionPattern> FunctionPattern for &T {
    fn pattern(&self) -> &[u8] {
        (**self).pattern()
    }

    fn mask(&self) -> &[u8] {
        (**self).mask()
    }
}

#[cfg(any(target_os = "linux", test))]
impl FunctionPattern for EngineFunction {
    fn pattern(&self) -> &[u8] {
        engine_pattern(self)
    }

    fn mask(&self) -> &[u8] {
        engine_mask(self)
    }
}

#[cfg(any(target_os = "linux", test))]
impl FunctionPattern for GameFunction {
    fn pattern(&self) -> &[u8] {
        game_pattern(self)
    }

    fn mask(&self) -> &[u8] {
        game_mask(self)
    }
}

#[cfg(test)]
mod quake_live_function_tests {
    use core::fmt::Display;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{
        EngineFunction, FunctionPattern, GameFunction, QuakeLiveSymbol, SearchError, VmEntry,
        pattern_search, pattern_search_module,
    };
    use crate::engine::modules::CodeSegment;
    use crate::prelude::InitError;

    const CMD_ARGC_BYTES: [u8; 7] = [0x8b, 0x05, 0x01, 0x02, 0x03, 0x04, 0xc3];

    fn segment_of(bytes: &[u8]) -> CodeSegment {
        CodeSegment {
            start: bytes.as_ptr() as usize,
            len: bytes.len(),
        }
    }

    fn search(bytes: &[u8], length: usize) -> Option<usize> {
        assert!(length <= bytes.len());
        // SAFETY: the slice is readable for `length` bytes.
        unsafe { pattern_search(bytes.as_ptr(), length, &EngineFunction::Cmd_Argc) }
    }

    #[test]
    fn pattern_search_finds_a_pattern_in_the_middle_of_the_region() {
        let mut bytes = vec![0x90; 16];
        bytes[5..12].copy_from_slice(&CMD_ARGC_BYTES);

        assert_eq!(search(&bytes, bytes.len()), Some(5));
    }

    #[test]
    fn pattern_search_finds_a_pattern_at_the_very_end_of_the_region() {
        let mut bytes = vec![0x90; 16];
        bytes[9..].copy_from_slice(&CMD_ARGC_BYTES);

        assert_eq!(search(&bytes, bytes.len()), Some(9));
    }

    #[test]
    fn pattern_search_does_not_match_a_pattern_reaching_beyond_the_region() {
        let mut bytes = vec![0x90; 16];
        bytes[9..].copy_from_slice(&CMD_ARGC_BYTES);

        assert_eq!(search(&bytes, bytes.len() - 1), None);
    }

    #[test]
    fn pattern_search_in_a_region_shorter_than_the_pattern_finds_nothing() {
        let bytes = [0x8b, 0x05, 0x01];

        assert_eq!(search(&bytes, bytes.len()), None);
    }

    #[test]
    fn pattern_search_module_searches_the_segments() {
        let mut bytes = vec![0x90; 16];
        bytes[5..12].copy_from_slice(&CMD_ARGC_BYTES);
        let segment = segment_of(&bytes);

        assert_eq!(
            pattern_search_module(&[segment], EngineFunction::Cmd_Argc),
            Ok(segment.start + 5)
        );
    }

    #[test]
    fn pattern_search_module_looks_in_every_segment() {
        let other = vec![0x90; 16];
        let mut bytes = vec![0x90; 16];
        bytes[2..9].copy_from_slice(&CMD_ARGC_BYTES);
        let segment = segment_of(&bytes);

        assert_eq!(
            pattern_search_module(&[segment_of(&other), segment], EngineFunction::Cmd_Argc),
            Ok(segment.start + 2)
        );
    }

    #[test]
    fn pattern_search_module_without_segments_finds_no_module() {
        assert_eq!(
            pattern_search_module(&[], EngineFunction::Cmd_Argc),
            Err(SearchError::NoModule)
        );
    }

    #[test]
    fn pattern_search_module_without_a_match_finds_nothing() {
        let bytes = vec![0x90; 16];

        assert_eq!(
            pattern_search_module(&[segment_of(&bytes)], EngineFunction::Cmd_Argc),
            Err(SearchError::NoMatch)
        );
    }

    #[test]
    fn a_failed_search_names_the_function_in_the_setup_error() {
        assert_eq!(
            SearchError::NoMatch.for_function(EngineFunction::Cmd_Argc),
            InitError::StaticFunctionNotFound(EngineFunction::Cmd_Argc.into())
        );
    }

    #[test]
    fn search_errors_can_be_formatted() {
        assert_eq!(
            SearchError::NoModule.to_string(),
            "the module has no code segments"
        );
        assert_eq!(
            SearchError::NoMatch.to_string(),
            "no code segment matches the pattern"
        );
    }

    #[rstest]
    #[case(EngineFunction::Com_Printf, "Com_Printf")]
    #[case(EngineFunction::Cmd_AddCommand, "Cmd_AddCommand")]
    #[case(EngineFunction::Cmd_Args, "Cmd_Args")]
    #[case(EngineFunction::Cmd_Argv, "Cmd_Argv")]
    #[case(EngineFunction::Cmd_Argc, "Cmd_Argc")]
    #[case(EngineFunction::Cmd_Tokenizestring, "Cmd_Tokenizestring")]
    #[case(EngineFunction::Cbuf_ExecuteText, "Cbuf_ExecuteText")]
    #[case(EngineFunction::Cvar_FindVar, "Cvar_FindVar")]
    #[case(EngineFunction::Cvar_Get, "Cvar_Get")]
    #[case(EngineFunction::Cvar_GetLimit, "Cvar_GetLimit")]
    #[case(EngineFunction::Cvar_Set2, "Cvar_Set2")]
    #[case(EngineFunction::SV_SendServerCommand, "SV_SendServerCommand")]
    #[case(EngineFunction::SV_ExecuteClientCommand, "SV_ExecuteClientCommand")]
    #[case(EngineFunction::SV_Shutdown, "SV_Shutdown")]
    #[case(EngineFunction::SV_Map_f, "SV_Map_f")]
    #[case(EngineFunction::SV_ClientEnterWorld, "SV_ClientEnterWorld")]
    #[case(EngineFunction::SV_SetConfigstring, "SV_SetConfigstring")]
    #[case(EngineFunction::SV_GetConfigstring, "SV_GetConfigstring")]
    #[case(EngineFunction::SV_DropClient, "SV_DropClient")]
    #[case(EngineFunction::Sys_SetModuleOffset, "Sys_SetModuleOffset")]
    #[case(EngineFunction::SV_SpawnServer, "SV_SpawnServer")]
    #[case(EngineFunction::Cmd_ExecuteString, "Cmd_ExecuteString")]
    #[case(VmEntry::G_InitGame, "G_InitGame")]
    #[case(VmEntry::G_ShutdownGame, "G_ShutdownGame")]
    #[case(VmEntry::G_RunFrame, "G_RunFrame")]
    #[case(GameFunction::ClientConnect, "ClientConnect")]
    #[case(GameFunction::G_StartKamikaze, "G_StartKamikaze")]
    #[case(GameFunction::ClientSpawn, "ClientSpawn")]
    #[case(GameFunction::G_Damage, "G_Damage")]
    #[case(GameFunction::FtLastStanding, "FtLastStanding")]
    #[case(GameFunction::FireWeapon, "FireWeapon")]
    #[case(GameFunction::G_StatsMedal, "G_StatsMedal")]
    #[case(GameFunction::G_StatsFlagStatus, "G_StatsFlagStatus")]
    #[case(GameFunction::G_AddEvent, "G_AddEvent")]
    #[case(GameFunction::G_Sound, "G_Sound")]
    #[case(GameFunction::CheckPrivileges, "CheckPrivileges")]
    #[case(GameFunction::Touch_Item, "Touch_Item")]
    #[case(GameFunction::LaunchItem, "LaunchItem")]
    #[case(GameFunction::Drop_Item, "Drop_Item")]
    #[case(GameFunction::G_FreeEntity, "G_FreeEntity")]
    #[case(
        GameFunction::G_SpawnGEntityFromSpawnVars,
        "G_SpawnGEntityFromSpawnVars"
    )]
    #[case(GameFunction::CaScoreboard, "CaScoreboard")]
    #[case(GameFunction::CtfScoreboard, "CtfScoreboard")]
    #[case(GameFunction::FfaScoreboard, "FfaScoreboard")]
    #[case(GameFunction::FtScoreboard, "FtScoreboard")]
    #[case(GameFunction::RrScoreboard, "RrScoreboard")]
    #[case(GameFunction::TdmScoreboard, "TdmScoreboard")]
    #[case(GameFunction::Cmd_Callvote_f, "Cmd_Callvote_f")]
    #[case(GameFunction::RacePointTouch, "RacePointTouch")]
    #[case(EngineFunction::SV_HandleSteamPacket, "SV_HandleSteamPacket")]
    #[case(EngineFunction::Zsock_SetRouterMandatory, "Zsock_SetRouterMandatory")]
    #[case(EngineFunction::Rcon_SocketInit, "Rcon_SocketInit")]
    #[case(EngineFunction::AAS_AreaRouteToGoalArea, "AAS_AreaRouteToGoalArea")]
    #[case(EngineFunction::FS_ReadFile, "FS_ReadFile")]
    #[case(EngineFunction::FS_FreeFile, "FS_FreeFile")]
    #[case(EngineFunction::FS_ListFilteredFiles, "FS_ListFilteredFiles")]
    #[case(EngineFunction::FS_FreeFileList, "FS_FreeFileList")]
    #[case(EngineFunction::Workshop_AddInstalledItem, "Workshop_AddInstalledItem")]
    fn function_can_be_formatted<F: Display>(#[case] func: F, #[case] output: &str) {
        let result = format!("{func}");
        assert_eq!(result, output);
    }

    #[rstest]
    #[case(EngineFunction::Com_Printf, b"\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x84\xc0\x48\x89\xb4\x24\x00\x00\x00\x00\x48\x89\x94\x24\x00\x00\x00\x00\x48\x89\x8c\x24\x00\x00\x00\x00\x4c\x89\x84\x24\x00\x00\x00\x00")]
    #[case(EngineFunction::Cmd_AddCommand, b"\x41\x55\x49\x89\xf5\x41\x54\x49\x89\xfc\x55\x53\x48\x83\xec\x00\x48\x8b\x1d\x00\x00\x00\x00\x48\x85\xdb\x75\x00\xeb\x00\x66\x90\x48\x8b\x1b\x48\x85\xdb\x74\x00\x48\x8b\x73\x00\x4c\x89\xe7")]
    #[case(EngineFunction::Cmd_Args, b"\x8b\x05\x00\x00\x00\x00\xc6\x05\x00\x00\x00\x00\x00\x83\xf8\x00\x0f\x8e\x00\x00\x00\x00\x41\x54\x44\x8d\x60\x00")]
    #[case(EngineFunction::Cmd_Argv, b"\x3b\x3d\x00\x00\x00\x00\xb8\x00\x00\x00\x00\x73\x00\x48\x63\xff\x48\x8b\x04\xfd\x00\x00\x00\x00\xf3\xc3")]
    #[case(EngineFunction::Cmd_Argc, b"\x8b\x05\x00\x00\x00\x00\xc3")]
    #[case(EngineFunction::Cmd_Tokenizestring, b"\x48\x85\xff\x53\xc7\x05\x00\x00\x00\x00\x00\x00\x00\x00\x48\x89\xfb\x0f\x84\x00\x00\x00\x00\x48\x89\xfe")]
    #[case(EngineFunction::Cbuf_ExecuteText, b"\x83\xff\x00\x74\x00\x83\xff\x00\x74\x00\x85\xff\x74\x00\xbe\x00\x00\x00\x00\x31\xff\x31\xc0\xe9\x00\x00\x00\x00\x0f\x1f\x40\x00\x48\x85\xf6\x74\x00\x80\x3e\x00\x75\x00\xe9\x00\x00\x00\x00\x90")]
    #[case(EngineFunction::Cvar_FindVar, b"\x55\x48\x89\xfd\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x48\x8b\x1c\xc5\x00\x00\x00\x00\x48\x85\xdb\x75\x00\xeb\x00\x0f\x1f\x00\x48\x8b\x5b\x00\x48\x85\xdb\x74\x00\x48\x8b\x33\x48\x89\xef")]
    #[case(EngineFunction::Cvar_Get, b"\x41\x56\x48\x85\xff\x41\x55\x41\x89\xd5\x41\x54\x49\x89\xf4\x55\x48\x89\xfd\x53\x0f\x84\x00\x00\x00\x00\x48\x85\xf6\x0f\x84\x00\x00\x00\x00\x48\x89\xef\xe8\x00\x00\x00\x00\x85\xc0")]
    #[case(EngineFunction::Cvar_GetLimit, b"\x41\x57\x45\x89\xc7\x41\x56\x49\x89\xd6\x41\x55\x49\x89\xcd\x41\x54\x49\x89\xf4\x31\xf6\x55\x48\x89\xfd\x48\x89\xd7\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x66\x0f\x14\xc0\x31\xf6\x4c\x89\xef")]
    #[case(EngineFunction::Cvar_Set2, b"\x41\x57\x31\xc0\x41\x56\x41\x89\xd6\x48\x89\xf2\x41\x55\x41\x54\x49\x89\xf4\x48\x89\xfe\x55\x48\x89\xfd\xbf\x00\x00\x00\x00\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x48\x89\xef\xe8\x00\x00\x00\x00")]
    #[case(EngineFunction::SV_SendServerCommand, b"\x41\x55\x41\x54\x55\x48\x89\xfd\x53\x48\x81\xec\x00\x00\x00\x00\x84\xc0\x48\x89\x94\x24\x00\x00\x00\x00\x48\x89\x8c\x24\x00\x00\x00\x00\x4c\x89\x84\x24\x00\x00\x00\x00\x4c\x89\x8c\x24\x00\x00\x00\x00")]
    #[case(EngineFunction::SV_ExecuteClientCommand, b"\x41\x55\x41\x89\xd5\x41\x54\x49\x89\xfc\x48\x89\xf7\x55\xbd\x00\x00\x00\x00\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x48\x8b\x1d\x00\x00\x00\x00\x48\x85\xdb\x75\x00\xe9\x00\x00\x00\x00\x66\x90")]
    #[case(EngineFunction::SV_Shutdown, b"\x48\x8b\x05\x00\x00\x00\x00\x48\x85\xc0\x74\x00\x44\x8b\x50\x00\x45\x85\xd2\x75\x00\xf3\xc3")]
    #[case(EngineFunction::SV_Map_f, b"\x41\x55\xbf\x00\x00\x00\x00\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00\xbf\x00\x00\x00\x00\x48\x89\xc5")]
    #[case(EngineFunction::SV_ClientEnterWorld, b"\x41\x55\x31\xc0\x49\xbd\x00\x00\x00\x00\x00\x00\x00\x00\x41\x54\x49\x89\xf4\x48\x8d\xb7\x00\x00\x00\x00\x55\x53\x48\x89\xfb\xbf\x00\x00\x00\x00\x48\x89\xdd\x48\x83\xec\x00\xe8\x00\x00\x00\x00")]
    #[case(EngineFunction::SV_SetConfigstring, b"\x41\x57\x41\x56\x41\x55\x41\x54\x41\x89\xfc\x55\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\x81\xff\x00\x00\x00\x00\x48\x89\x74\x24\x00")]
    #[case(EngineFunction::SV_GetConfigstring, b"\x41\x54\x85\xd2\x49\x89\xf4\x55\x89\xd5\x53\x48\x63\xdf\x7e\x00\x81\xfb\x00\x00\x00\x00\x77\x00\x48\x8b\x34\xdd\x00\x00\x00\x00\x48\x85\xf6\x74\x00\x5b\x89\xea\x4c\x89\xe7\x5d\x41\x5c")]
    #[case(
        EngineFunction::SV_DropClient,
        b"\x41\x54\x55\x48\x89\xfd\x53\x48\x83\xec\x00\x83\x3f\x00\x0f\x84\x00\x00\x00\x00"
    )]
    #[case(EngineFunction::Sys_SetModuleOffset, b"\x55\x48\x89\xf2\x31\xc0\x48\x89\xf5\x48\x89\xfe\x53\x48\x89\xfb\xbf\x00\x00\x00\x00\x48\x83\xec\x00\xe8\x00\x00\x00\x00\xbf\x00\x00\x00\x00\xb9\x00\x00\x00\x00\x48\x89\xde\xf3\xa6\x74\x00")]
    #[case(EngineFunction::SV_SpawnServer, b"\x41\x55\x41\x54\x41\x89\xf4\x55\x48\x89\xfd\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00\x31\xc0\xbf\x00\x00\x00\x00")]
    #[case(EngineFunction::Cmd_ExecuteString, b"\x41\x54\x49\x89\xfc\x55\x53\xe8\x00\x00\x00\x00\x44\x8b\x0d\x00\x00\x00\x00\x45\x85\xc9\x0f\x84\x00\x00\x00\x00\x48\x8b\x1d\x00\x00\x00\x00\xbd\x00\x00\x00\x00\x48\x85\xdb\x75\x00\xeb\x00\x90")]
    #[case(GameFunction::ClientConnect, b"\x41\x57\x4c\x63\xff\x41\x56\x41\x89\xf6\x41\x55\x41\x54\x55\x4c\x89\xfd\x48\xc1\xe5\x00\x53\x89\xfb\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x2d\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00")]
    #[case(
        GameFunction::G_StartKamikaze,
        b"\x41\x55\x31\xc0\x41\x54\x55\x48\x89\xfd\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00"
    )]
    #[case(GameFunction::ClientSpawn, b"\x41\x57\x41\x56\x49\x89\xfe\x41\x55\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\xbf\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0")]
    #[case(GameFunction::G_Damage, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x89\xfb\x48\x81\xec\x00\x00\x00\x00\x44\x8b\x97\x00\x00\x00\x00\x48\x8b\xaf\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00")]
    #[case(GameFunction::FtLastStanding, b"\x53\x89\xfb\x48\x83\xec\x10\xe8\x00\x00\x00\x00\x83\xf8\x03\x74\x0f\x48\x83\xc4\x10\x5b\xc3\x66\x0f\x1f\x84\x00\x00\x00\x00\x00\x48\x8b\x05\x00\x00\x00\x00\x44\x8b\x88\x9c\x1d\x00\x00\x45\x85")]
    #[case(
        GameFunction::FireWeapon,
        b"\x41\x56\x41\x55\x41\x54\x55\x53\x48\x89\xfb\x48\x83\xec\x00\x48\x8b\xbf\x00\x00\x00\x00"
    )]
    #[case(
        GameFunction::G_StatsMedal,
        b"\x41\x57\x49\x89\xf7\x31\xf6\x41\x56\x41\x89\xd6\x41\x55\x41\x54"
    )]
    #[case(
        GameFunction::G_StatsFlagStatus,
        b"\x41\x57\x41\x56\x41\x89\xfe\x41\x55\x41\x54\x41\x89\xf4\x31\xf6"
    )]
    #[case(GameFunction::G_AddEvent, b"\x85\xf6\x74\x00\x48\x8b\x8f\x00\x00\x00\x00\x48\x85\xc9\x74\x00\x8b\x81\x00\x00\x00\x00\x25\x00\x00\x00\x00\x05\x00\x00\x00\x00\x25\x00\x00\x00\x00\x09\xf0\x89\x81\x00\x00\x00\x00")]
    #[case(GameFunction::G_Sound, b"\x53\x48\x81\xc7\x00\x00\x00\x00\x89\xd3\xbe\x00\x00\x00\x00\xe8\x00\x00\x00\x00\x89\x98\x00\x00\x00\x00\x5b\xc3")]
    #[case(GameFunction::CheckPrivileges, b"\x41\x56\x89\x15\x00\x00\x00\x00\x49\x89\xfe\x48\x8d\x3d\x00\x00\x00\x00\x41\x55\x41\x89\xd5\x41\x54\x49\x89\xf4\x55\x31\xed\x53\x48\x8d\x1d\x00\x00\x00\x00\xeb\x00\x0f\x1f\x80\x00\x00\x00\x00")]
    #[case(GameFunction::Touch_Item, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x89\xf3\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x86\x00\x00\x00\x00\x4d\x85\xc0\x74\x00\x8b\x96\x00\x00\x00\x00\x85\xd2\x7e\x00\x4c\x8b\x35\x00\x00\x00\x00")]
    #[case(
        GameFunction::LaunchItem,
        b"\x41\x55\x31\xc0\x49\x89\xf5\x41\x54\x49\x89\xd4\x55\x48\x89\xfd"
    )]
    #[case(
        GameFunction::Drop_Item,
        b"\x41\x54\x31\xc9\x31\xd2\x49\x89\xf4\x55\x53\x48\x89\xfb\x48\x83\xec\x00"
    )]
    #[case(
        GameFunction::G_SpawnGEntityFromSpawnVars,
        b"\x41\x56\x31\xc0\x41\x55\x41\x54\x55\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00"
    )]
    #[case(GameFunction::G_FreeEntity, b"\x48\x8b\x05\x00\x00\x00\x00\x53\x48\x89\xfb\x48\x8b\x00\xff\x90\x00\x00\x00\x00\x8b\x83\x00\x00\x00\x00\x85\xc0\x74\x00\x5b\xc3")]
    #[case(GameFunction::CaScoreboard, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x25\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xc6\x84\x24\x00\x00\x00\x00\x00\x41\x8b\x4c\x24\x00\x85\xc9\x0f\x8e\x00\x00\x00\x00\x48\x8d\x84\x24\x00\x00\x00\x00\x49\x8d\x5c\x24\x00\xc7\x44\x24\x00\x00\x00\x00\x00")]
    #[case(GameFunction::CtfScoreboard, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x35\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\x48\x89\xbc\x24\x00\x00\x00\x00\xc6\x84\x24\x00\x00\x00\x00\x00\x45\x8b\x46\x00")]
    #[case(GameFunction::FfaScoreboard, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x25\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xc6\x84\x24\x00\x00\x00\x00\x00\x45\x8b\x5c\x24\x00")]
    #[case(GameFunction::FtScoreboard, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x35\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\x48\x89\xbc\x24\x00\x00\x00\x00\xc6\x84\x24\x00\x00\x00\x00\x00\x41\x8b\x4e\x00")]
    #[case(GameFunction::RrScoreboard, b"\x41\x57\xb9\x00\x00\x00\x00\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x48\x8b\x1d\x00\x00\x00\x00")]
    #[case(GameFunction::TdmScoreboard, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x35\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\x48\x89\xbc\x24\x00\x00\x00\x00\xc6\x84\x24\x00\x00\x00\x00\x00\x45\x8b\x4e\x00")]
    #[case(GameFunction::Cmd_Callvote_f, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x48\x89\xfd\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00")]
    #[case(
        GameFunction::RacePointTouch,
        b"\x41\x55\x41\x54\x55\x48\x89\xf5\x53\x48\x83\xec\x00\x48\x8b\x9e\x00\x00\x00\x00"
    )]
    #[case(
        EngineFunction::SV_HandleSteamPacket,
        b"\x8b\x15\x00\x00\x00\x00\x31\xc0\x85\xd2\x75\x00\xc3"
    )]
    #[case(EngineFunction::Zsock_SetRouterMandatory, b"\x53\x48\x89\xfb\x48\x83\xec\x10\x48\x85\xff\x89\x74\x24\x0c\x0f\x84\x00\x00\x00\x00\xe8\x00\x00\x00\x00\x83\xf8\x06\x48\x89\xdf\x75\x00\xe8\x00\x00\x00\x00\x48\x8d\x54\x24\x0c\xb9\x04\x00\x00\x00\xbe\x21\x00\x00\x00\x48\x89\xc7\xe8\x00\x00\x00\x00\x85")]
    #[case(EngineFunction::Rcon_SocketInit, b"\xbf\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00\x48\x8b\x3d\x00\x00\x00\x00\xe8\x00\x00\x00\x00\x48\x89\x05\x00\x00\x00\x00\x5b")]
    #[case(EngineFunction::AAS_AreaRouteToGoalArea, b"\x8b\x05\x00\x00\x00\x00\x85\xc0\x74\x00\x41\x57\x41\x56\x4d\x89\xc6\x41\x55\x4d\x89\xcd\x41\x54\x55\x89\xd5\x53\x89\xfb\x48\x83\xec\x00\x39\xd7\x0f\x84\x00\x00\x00\x00\x85\xff\x7e\x00\x8b\x05\x00\x00\x00\x00\x39\xc7\x7d\x00\x85\xd2\x7e\x00\x39\xc2\x49\x89\xf7\x41\x89\xcc\x7c\x00")]
    #[case(EngineFunction::FS_ReadFile, b"\x41\x55\x41\x54\x55\x48\x89\xf5\x53\x48\x89\xfb\x48\x83\xec\x00\x48\x83\x3d\x00\x00\x00\x00\x00")]
    #[case(
        EngineFunction::FS_FreeFile,
        b"\x48\x83\x3d\x00\x00\x00\x00\x00\x53\x48\x89\xfb\x74\x00\x48\x85\xdb\x74\x00"
    )]
    #[case(EngineFunction::FS_ListFilteredFiles, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x48\x89\xd5\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00")]
    #[case(
        EngineFunction::FS_FreeFileList,
        b"\x55\x48\x89\xfd\x53\x48\x83\xec\x00\x48\x83\x3d\x00\x00\x00\x00\x00\x74\x00\x48\x85\xed"
    )]
    #[case(
        EngineFunction::Workshop_AddInstalledItem,
        b"\x41\x54\x41\xb8\x00\x00\x00\x00\x41\x89\xf4\x55\x53\x48\x89\xfb\x48\x89\xde\x48\x81\xec\x00\x00\x00\x00\x48\x8b\x3d\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\x48\xc7\x44\x24\x00\x00\x00\x00\x00\xc7\x44\x24\x00\x00\x00\x00\x00\x48\x8d\x54\x24\x00\x48\x8b\x07\x4c\x8d\x4c\x24\x00\x48\x8d\x4c\x24\x00\xff\x90\x00\x00\x00\x00\xb8\x00\x00\x00\x00\x31\xd2\xeb\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x83\xc2\x01\x48\x05\x08\x10\x00\x00\x81\xfa\x00\x01\x00\x00"
    )]
    fn function_patterns<F: FunctionPattern>(#[case] func: F, #[case] expected_pattern: &[u8]) {
        assert_eq!(func.pattern(), expected_pattern);
    }

    #[rstest]
    #[case(
        EngineFunction::Com_Printf,
        b"XXXXXXX----XXXXXX----XXXX----XXXX----XXXX----"
    )]
    #[case(
        EngineFunction::Cmd_AddCommand,
        b"XXXXXXXXXXXXXXX-XXX----XXXX-X-XXXXXXXXX-XXX-XXX"
    )]
    #[case(EngineFunction::Cmd_Args, b"XX----XX-----XX-XX----XXXXX-")]
    #[case(EngineFunction::Cmd_Argv, b"XX----X----X-XXXXXXX----XX")]
    #[case(EngineFunction::Cmd_Argc, b"XX----X")]
    #[case(EngineFunction::Cmd_Tokenizestring, b"XXXXXX--------XXXXX----XXX")]
    #[case(
        EngineFunction::Cbuf_ExecuteText,
        b"XX-X-XX-X-XXX-X----XXXXX----XXX-XXXX-XX-X-X----X"
    )]
    #[case(
        EngineFunction::Cvar_FindVar,
        b"XXXXXXXX-X----XXXX----XXXX-X-XXXXXX-XXXX-XXXXXX"
    )]
    #[case(
        EngineFunction::Cvar_Get,
        b"XXXXXXXXXXXXXXXXXXXXXX----XXXXX----XXXX----XX"
    )]
    #[case(
        EngineFunction::Cvar_GetLimit,
        b"XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX-X----XXXXXXXXX"
    )]
    #[case(
        EngineFunction::Cvar_Set2,
        b"XXXXXXXXXXXXXXXXXXXXXXXXXXX----XXXX-X----XXXX----"
    )]
    #[case(
        EngineFunction::SV_SendServerCommand,
        b"XXXXXXXXXXXX----XXXXXX----XXXX----XXXX----XXXX----"
    )]
    #[case(
        EngineFunction::SV_ExecuteClientCommand,
        b"XXXXXXXXXXXXXXX----XXXX-X----XXX----XXXX-X----XX"
    )]
    #[case(EngineFunction::SV_Shutdown, b"XXX----XXXX-XXX-XXXX-XX")]
    #[case(
        EngineFunction::SV_Map_f,
        b"XXX----XXXXXXX----XXXXX----XXXX----XXX----X----XXX"
    )]
    #[case(
        EngineFunction::SV_ClientEnterWorld,
        b"XXXXXX--------XXXXXXXX----XXXXXX----XXXXXX-X----"
    )]
    #[case(
        EngineFunction::SV_SetConfigstring,
        b"XXXXXXXXXXXXXXXX----XXXXX----XXXX----XXXX----XXXX-"
    )]
    #[case(
        EngineFunction::SV_GetConfigstring,
        b"XXXXXXXXXXXXXXX-XX----X-XXXX----XXXX-XXXXXXXXX"
    )]
    #[case(EngineFunction::SV_DropClient, b"XXXXXXXXXX-XX-XX----")]
    #[case(
        EngineFunction::Sys_SetModuleOffset,
        b"XXXXXXXXXXXXXXXXX----XXX-X----X----X----XXXXXX-"
    )]
    #[case(
        EngineFunction::SV_SpawnServer,
        b"XXXXXXXXXXXXXXX----XXXXX----XXXX----XXX----XXX----"
    )]
    #[case(
        EngineFunction::Cmd_ExecuteString,
        b"XXXXXXXX----XXX----XXXXX----XXX----X----XXXX-X-X"
    )]
    #[case(
        GameFunction::ClientConnect,
        b"XXXXXXXXXXXXXXXXXXXXX-XXXXXX----XXX----XXXXX----"
    )]
    #[case(GameFunction::G_StartKamikaze, b"XXXXXXXXXXXXXX-X----")]
    #[case(
        GameFunction::ClientSpawn,
        b"XXXXXXXXXXXXXXXX----XXX----XXXXX----XXXX----XX"
    )]
    #[case(GameFunction::G_Damage, b"XXXXXXXXXXXXXXXX----XXX----XXX----XXXXX----")]
    #[case(
        GameFunction::FtLastStanding,
        b"XXXXXXXX----XXXXXXXXXXXXXXXXXXXXXXX----XXXXXXXXX"
    )]
    #[case(GameFunction::FireWeapon, b"XXXXXXXXXXXXXX-XXX----")]
    #[case(GameFunction::G_StatsMedal, b"XXXXXXXXXXXXXXXX")]
    #[case(GameFunction::G_StatsFlagStatus, b"XXXXXXXXXXXXXXXX")]
    #[case(
        GameFunction::G_AddEvent,
        b"XXX-XXX----XXXX-XX----X----X----X----XXXX----"
    )]
    #[case(GameFunction::G_Sound, b"XXXX----XXX----X----XX----XX")]
    #[case(
        GameFunction::CheckPrivileges,
        b"XXXX----XXXXXX----XXXXXXXXXXXXXXXXX----X-XXX----"
    )]
    #[case(
        GameFunction::Touch_Item,
        b"XXXXXXXXXXXXXXXX----XXX----XXXX-XX----XXX-XXX----"
    )]
    #[case(GameFunction::LaunchItem, b"XXXXXXXXXXXXXXXX")]
    #[case(GameFunction::Drop_Item, b"XXXXXXXXXXXXXXXXX-")]
    #[case(GameFunction::G_FreeEntity, b"XXX----XXXXXXXXX----XX----XXX-XX")]
    #[case(GameFunction::G_SpawnGEntityFromSpawnVars, b"XXXXXXXXXXXXX-X----")]
    #[case(
        GameFunction::CaScoreboard,
        b"XXXXXXXXXXXXX----XXX----XXXXX----XXXX----XXXXX-----XXXX-XXXX----XXXX----XXXX-XXX-----"
    )]
    #[case(
        GameFunction::CtfScoreboard,
        b"XXXXXXXXXXXXX----XXX----XXXXX----XXXX----XXXXXX----XXX-----XXX-"
    )]
    #[case(
        GameFunction::FfaScoreboard,
        b"XXXXXXXXXXXXX----XXX----XXXXX----XXXX----XXXXX-----XXXX-"
    )]
    #[case(
        GameFunction::FtScoreboard,
        b"XXXXXXXXXXXXX----XXX----XXXXX----XXXX----XXXXXX----XXX-----XXX-"
    )]
    #[case(GameFunction::RrScoreboard, b"XXX----XXXXXXXXXXX----XXX----")]
    #[case(
        GameFunction::TdmScoreboard,
        b"XXXXXXXXXXXXX----XXX----XXXXX----XXXX----XXXXXX----XXX-----XXX-"
    )]
    #[case(
        GameFunction::Cmd_Callvote_f,
        b"XXXXXXXXXXXXXXXX----XXXXX----XXXX----XXX----"
    )]
    #[case(GameFunction::RacePointTouch, b"XXXXXXXXXXXX-XXX----")]
    #[case(EngineFunction::SV_HandleSteamPacket, b"XX----XXXXX-X")]
    #[case(
        EngineFunction::Zsock_SetRouterMandatory,
        b"XXXXXXXXXXXXXXXXX----X----XXXXXXX-X----XXXXXXXXXXXXXXXXXXX----X"
    )]
    #[case(EngineFunction::Rcon_SocketInit, b"X----XXX----XXX----X----XXX----X")]
    #[case(
        EngineFunction::AAS_AreaRouteToGoalArea,
        b"XX----XXX-XXXXXXXXXXXXXXXXXXXXXXX-XXXX----XXX-XX----XXX-XXX-XXXXXXXXX-"
    )]
    #[case(EngineFunction::FS_ReadFile, b"XXXXXXXXXXXXXXX-XXX-----")]
    #[case(EngineFunction::FS_FreeFile, b"XXX-----XXXXX-XXXX-")]
    #[case(EngineFunction::FS_ListFilteredFiles, b"XXXXXXXXXXXXXXXX----XXXXX----")]
    #[case(EngineFunction::FS_FreeFileList, b"XXXXXXXX-XXX-----X-XXX")]
    #[case(
        EngineFunction::Workshop_AddInstalledItem,
        b"XXXX----XXXXXXXXXXXXXX----XXX----XXXXX----XXXX----XXXXXX-----XXX-----XXXX-XXXXXXX-XXXX-XX----X----XXX-----------XXXXXXXXXXXXXXX"
    )]
    fn function_masks<F: FunctionPattern>(#[case] func: F, #[case] expected_mask: &[u8]) {
        assert_eq!(func.mask(), expected_mask);
    }

    fn original_test_func() -> String {
        "original".into()
    }

    fn replacement_test_func() -> String {
        "replacement".into()
    }

    #[rstest]
    #[case(EngineFunction::AAS_AreaRouteToGoalArea)]
    #[case(EngineFunction::SV_HandleSteamPacket)]
    #[case(EngineFunction::Rcon_SocketInit)]
    fn pattern_and_mask_have_the_same_length_and_match_any_byte_at_wildcards(
        #[case] func: EngineFunction,
    ) {
        let (pattern, mask) = (func.pattern(), func.mask());
        assert_eq!(pattern.len(), mask.len());
        let code: Vec<u8> = pattern
            .iter()
            .zip(mask)
            .map(|(byte, mask)| if *mask == b'X' { *byte } else { 0xaa })
            .collect();

        // SAFETY: the vector is readable for its whole length.
        let found = unsafe { pattern_search(code.as_ptr(), code.len(), &func) };

        assert_eq!(found, Some(0));
    }

    #[test]
    #[cfg_attr(any(miri, target_os = "macos"), ignore)]
    fn sets_up_and_activates_replacement_function() {
        let ql_func = EngineFunction::Com_Printf;
        let result = ql_func.create_and_enable_generic_detour(
            original_test_func as fn() -> String,
            replacement_test_func as fn() -> String,
        );
        assert!(result.is_ok_and(|detour| detour.is_enabled() && detour.call() == "original"));
    }
}

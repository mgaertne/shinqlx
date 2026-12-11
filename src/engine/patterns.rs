use core::ptr;

use derive_more::Display;
use detour::{Function, HookableWith, TypedDetour};
#[cfg(target_os = "linux")]
use {
    core::borrow::Borrow,
    procfs::process::{MMPermissions, MemoryMap},
};

use crate::prelude::*;

#[cfg(target_os = "linux")]
pub(crate) fn pattern_search_module<T>(module_info: &[&MemoryMap], ql_func: T) -> Option<usize>
where
    T: Borrow<QuakeLiveFunction>,
{
    module_info
        .iter()
        .filter(|memory_map| {
            memory_map
                .perms
                .contains(MMPermissions::READ | MMPermissions::EXECUTE)
        })
        .filter_map(|memory_map| {
            let (start, end) = (memory_map.address.0 as usize, memory_map.address.1 as usize);
            let code = ptr::with_exposed_provenance::<u8>(start);
            // SAFETY: the memory map lists the region as readable code of the engine.
            unsafe { pattern_search(code, end - start, ql_func.borrow()) }
                .map(|offset| start + offset)
        })
        .take(1)
        .next()
}

#[cfg(target_os = "linux")]
/// The offset of the first match in the `length` bytes at `code`.
///
/// # Safety
///
/// `code` must be readable for `length` bytes.
unsafe fn pattern_search<T>(code: *const u8, length: usize, ql_func: T) -> Option<usize>
where
    T: Borrow<QuakeLiveFunction>,
{
    let pattern = ql_func.borrow().pattern();
    let mask = ql_func.borrow().mask();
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
pub enum QuakeLiveFunction {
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
    G_InitGame,
    G_ShutdownGame,
    G_RunFrame,
    ClientConnect,
    G_StartKamikaze,
    ClientSpawn,
    G_Damage,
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
}

impl QuakeLiveFunction {
    /// Creates a detour of the engine function and enables it right away.
    #[inline]
    pub fn create_and_enable_generic_detour<T, D>(
        &self,
        function: T,
        replacement: D,
    ) -> Result<TypedDetour<T>, QuakeLiveEngineError>
    where
        T: HookableWith<D>,
        D: Function,
    {
        // SAFETY: the original and the replacement are functions with the same signature.
        let detour = unsafe { TypedDetour::new(function, replacement) }
            .map_err(QuakeLiveEngineError::detour_not_created(*self))?;
        // SAFETY: the detour was created from valid function addresses of the engine.
        unsafe {
            detour
                .enable()
                .map_err(QuakeLiveEngineError::detour_not_enabled(*self))?
        };

        Ok(detour)
    }

    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn pattern(&self) -> &[u8] {
        match self {
            QuakeLiveFunction::Com_Printf => b"\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x84\xc0\x48\x89\xb4\x24\x00\x00\x00\x00\x48\x89\x94\x24\x00\x00\x00\x00\x48\x89\x8c\x24\x00\x00\x00\x00\x4c\x89\x84\x24\x00\x00\x00\x00",
            QuakeLiveFunction::Cmd_AddCommand => b"\x41\x55\x49\x89\xf5\x41\x54\x49\x89\xfc\x55\x53\x48\x83\xec\x00\x48\x8b\x1d\x00\x00\x00\x00\x48\x85\xdb\x75\x00\xeb\x00\x66\x90\x48\x8b\x1b\x48\x85\xdb\x74\x00\x48\x8b\x73\x00\x4c\x89\xe7",
            QuakeLiveFunction::Cmd_Args => b"\x8b\x05\x00\x00\x00\x00\xc6\x05\x00\x00\x00\x00\x00\x83\xf8\x00\x0f\x8e\x00\x00\x00\x00\x41\x54\x44\x8d\x60\x00\x83\xe8\x00\x55\x48\x8d\x68\x00\x53\x31\xdb\x66\x0f\x1f\x84\x00\x00\x00\x00\x00",
            QuakeLiveFunction::Cmd_Argv => b"\x3b\x3d\x00\x00\x00\x00\xb8\x00\x00\x00\x00\x73\x00\x48\x63\xff\x48\x8b\x04\xfd\x00\x00\x00\x00\xf3\xc3",
            QuakeLiveFunction::Cmd_Argc => b"\x8b\x05\x00\x00\x00\x00\xc3",
            QuakeLiveFunction::Cmd_Tokenizestring => b"\x48\x85\xff\x53\xc7\x05\x00\x00\x44\x00\x00\x00\x00\x00\x48\x89\xfb\x0f\x84\x00\x00\x00\x00\x48\x89\xfe\xba\x00\x00\x00\x00\xbf\x00\x00\x00\x00\xe8\x00\x00\x00\x00\x8b\x0d\x00\x00\x00\x00",
            QuakeLiveFunction::Cbuf_ExecuteText => b"\x83\xff\x00\x74\x00\x83\xff\x00\x74\x00\x85\xff\x74\x00\xbe\x00\x00\x00\x00\x31\xff\x31\xc0\xe9\x00\x00\x00\x00\x0f\x1f\x40\x00\x48\x85\xf6\x74\x00\x80\x3e\x00\x75\x00\xe9\x00\x00\x00\x00\x90",
            QuakeLiveFunction::Cvar_FindVar => b"\x55\x48\x89\xfd\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x48\x8b\x1c\xc5\x00\x00\x00\x00\x48\x85\xdb\x75\x00\xeb\x00\x0f\x1f\x00\x48\x8b\x5b\x00\x48\x85\xdb\x74\x00\x48\x8b\x33\x48\x89\xef",
            QuakeLiveFunction::Cvar_Get => b"\x41\x56\x48\x85\xff\x41\x55\x41\x89\xd5\x41\x54\x49\x89\xf4\x55\x48\x89\xfd\x53\x0f\x84\x00\x00\x00\x00\x48\x85\xf6\x0f\x84\x00\x00\x00\x00\x48\x89\xef\xe8\x00\x00\x00\x00\x85\xc0",
            QuakeLiveFunction::Cvar_GetLimit => b"\x41\x57\x45\x89\xc7\x41\x56\x49\x89\xd6\x41\x55\x49\x89\xcd\x41\x54\x49\x89\xf4\x31\xf6\x55\x48\x89\xfd\x48\x89\xd7\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x66\x0f\x14\xc0\x31\xf6\x4c\x89\xef",
            QuakeLiveFunction::Cvar_Set2 => b"\x41\x57\x31\xc0\x41\x56\x41\x89\xd6\x48\x89\xf2\x41\x55\x41\x54\x49\x89\xf4\x48\x89\xfe\x55\x48\x89\xfd\xbf\x00\x00\x00\x00\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x48\x89\xef\xe8\x00\x00\x00\x00",
            QuakeLiveFunction::SV_SendServerCommand => b"\x41\x55\x41\x54\x55\x48\x89\xfd\x53\x48\x81\xec\x00\x00\x00\x00\x84\xc0\x48\x89\x94\x24\x00\x00\x00\x00\x48\x89\x8c\x24\x00\x00\x00\x00\x4c\x89\x84\x24\x00\x00\x00\x00\x4c\x89\x8c\x24\x00\x00\x00\x00",
            QuakeLiveFunction::SV_ExecuteClientCommand => b"\x41\x55\x41\x89\xd5\x41\x54\x49\x89\xfc\x48\x89\xf7\x55\xbd\x00\x00\x00\x00\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x48\x8b\x1d\x00\x00\x00\x00\x48\x85\xdb\x75\x00\xe9\x00\x00\x00\x00\x66\x90",
            QuakeLiveFunction::SV_Shutdown => b"\x48\x8b\x05\x00\x00\x00\x00\x48\x85\xc0\x74\x00\x44\x8b\x50\x00\x45\x85\xd2\x75\x00\xf3\xc3",
            QuakeLiveFunction::SV_Map_f => b"\x41\x55\xbf\x00\x00\x00\x00\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00\xbf\x00\x00\x00\x00\x48\x89\xc5",
            QuakeLiveFunction::SV_ClientEnterWorld => b"\x41\x55\x31\xc0\x49\xbd\x00\x00\x00\x00\x00\x00\x00\x00\x41\x54\x49\x89\xf4\x48\x8d\xb7\x00\x00\x00\x00\x55\x53\x48\x89\xfb\xbf\x00\x00\x00\x00\x48\x89\xdd\x48\x83\xec\x00\xe8\x00\x00\x00\x00",
            QuakeLiveFunction::SV_SetConfigstring => b"\x41\x57\x41\x56\x41\x55\x41\x54\x41\x89\xfc\x55\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\x81\xff\x00\x00\x00\x00\x48\x89\x74\x24\x00",
            QuakeLiveFunction::SV_GetConfigstring => b"\x41\x54\x85\xd2\x49\x89\xf4\x55\x89\xd5\x53\x48\x63\xdf\x7e\x00\x81\xfb\x00\x00\x00\x00\x77\x00\x48\x8b\x34\xdd\x00\x00\x00\x00\x48\x85\xf6\x74\x00\x5b\x89\xea\x4c\x89\xe7\x5d\x41\x5c",
            QuakeLiveFunction::SV_DropClient => b"\x41\x54\x55\x48\x89\xfd\x53\x48\x83\xec\x00\x83\x3f\x00\x0f\x84\x00\x00\x00\x00\x48\x8b\x87\x00\x00\x00\x00\x49\x89\xf4\x48\x85\xc0\x74\x00\xf6\x80\xe0\x01\x00\x00\x00\x75\x00\xbb\x00\x00\x00\x00",
            QuakeLiveFunction::Sys_SetModuleOffset => b"\x55\x48\x89\xf2\x31\xc0\x48\x89\xf5\x48\x89\xfe\x53\x48\x89\xfb\xbf\x00\x00\x00\x00\x48\x83\xec\x00\xe8\x00\x00\x00\x00\xbf\x00\x00\x00\x00\xb9\x00\x00\x00\x00\x48\x89\xde\xf3\xa6\x74\x00",
            QuakeLiveFunction::SV_SpawnServer => b"\x41\x55\x41\x54\x41\x89\xf4\x55\x48\x89\xfd\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00\x31\xc0\xbf\x00\x00\x00\x00",
            QuakeLiveFunction::Cmd_ExecuteString => b"\x41\x54\x49\x89\xfc\x55\x53\xe8\x00\x00\x00\x00\x44\x8b\x0d\x00\x00\x00\x00\x45\x85\xc9\x0f\x84\x00\x00\x00\x00\x48\x8b\x1d\x00\x00\x00\x00\xbd\x00\x00\x00\x00\x48\x85\xdb\x75\x00\xeb\x00\x90",
            QuakeLiveFunction::G_InitGame => b"\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x84\xc0\x48\x89\xb4\x24\x00\x00\x00\x00\x48\x89\x94\x24\x00\x00\x00\x00\x48\x89\x8c\x24\x00\x00\x00\x00\x4c\x89\x84\x24\x00\x00\x00\x00",
            QuakeLiveFunction::G_ShutdownGame => b"",
            QuakeLiveFunction::G_RunFrame => b"\x8b\x05\x00\x00\x00\x00\x85\xc0\x74\x00\xf3\xc3",
            QuakeLiveFunction::ClientConnect => b"\x41\x57\x4c\x63\xff\x41\x56\x41\x89\xf6\x41\x55\x41\x54\x55\x4c\x89\xfd\x48\xc1\xe5\x00\x53\x89\xfb\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x2d\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00",
            QuakeLiveFunction::G_StartKamikaze => b"\x41\x55\x31\xc0\x41\x54\x55\x48\x89\xfd\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x4c\x8b\x25\x00\x00\x00\x00\xc7\x40\x04\x00\x00\x00\x00\x48\x89\xc3\x41\x8b\x44\x00\x24\x89\x83\x00\x00\x00\x00",
            QuakeLiveFunction::ClientSpawn => b"\x41\x57\x41\x56\x49\x89\xfe\x41\x55\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\xbf\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0",
            QuakeLiveFunction::G_Damage => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x89\xfb\x48\x81\xec\x00\x00\x00\x00\x44\x8b\x97\x00\x00\x00\x00\x48\x8b\xaf\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00",
            QuakeLiveFunction::FireWeapon => b"\x41\x56\x41\x55\x41\x54\x55\x53\x48\x89\xfb\x48\x83\xec\x20\x48\x8b\xbf\x40\x02\x00\x00\xe8\x00\x00\x00\x00\x85\xc0\x0f\x84\x00\x00\x00\x00\x48\x8b\x05\x00\x00\x00\x00\xf3\x0f\x2a\x40\x0c",
            QuakeLiveFunction::G_StatsMedal => b"\x41\x57\x49\x89\xf7\x31\xf6\x41\x56\x41\x89\xd6\x41\x55\x41\x54\x55\x48\x89\xfd\x53\x48\x81\xec\x00\x00\x00\x00\x48\x89\xe7\x48\x89\xe3\x64\x48\x8b\x04\x25\x28\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00",
            QuakeLiveFunction::G_StatsFlagStatus => b"\x41\x57\x41\x56\x41\x89\xfe\x41\x55\x41\x54\x41\x89\xf4\x31\xf6\x55\x48\x89\xd5\x53\x48\x81\xec\x00\x00\x00\x00\x48\x89\xe7\x48\x89\xe3\x64\x48\x8b\x04\x25\x28\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00",
            QuakeLiveFunction::G_AddEvent => b"\x85\xf6\x74\x00\x48\x8b\x8f\x00\x00\x00\x00\x48\x85\xc9\x74\x00\x8b\x81\x00\x00\x00\x00\x25\x00\x00\x00\x00\x05\x00\x00\x00\x00\x25\x00\x00\x00\x00\x09\xf0\x89\x81\x00\x00\x00\x00",
            #[cfg(any(all(target_os = "linux", feature = "target-push-fix"), test))]
            QuakeLiveFunction::G_Sound => b"\x53\x48\x81\xc7\x20\x02\x00\x00\x89\xd3\xbe\x2a\x00\x00\x00\xe8\x00\x00\x00\x00\x89\x98\xc0\x00\x00\x00\x5b\xc3",
            #[cfg(any(target_os = "linux", test))]
            QuakeLiveFunction::CheckPrivileges => b"\x41\x56\x89\x15\x00\x00\x00\x00\x49\x89\xfe\x48\x8d\x3d\x00\x00\x00\x00\x41\x55\x41\x89\xd5\x41\x54\x49\x89\xf4\x55\x31\xed\x53\x48\x8d\x1d\x00\x00\x00\x00\xeb\x00\x0f\x1f\x80\x00\x00\x00\x00",
            QuakeLiveFunction::Touch_Item => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x89\xf3\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x86\x00\x00\x00\x00\x4d\x85\xc0\x74\x00\x8b\x96\x00\x00\x00\x00\x85\xd2\x7e\x00\x4c\x8b\x35\x00\x00\x00\x00",
            QuakeLiveFunction::LaunchItem => b"\x41\x55\x31\xc0\x49\x89\xf5\x41\x54\x49\x89\xd4\x55\x48\x89\xfd\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\xc7\x40\x04\x00\x00\x00\x00\x48\x89\xc3\x48\x89\xe8\x48\x2b\x05\x00\x00\x00\x00",
            #[cfg(any(target_os = "linux", test))]
            QuakeLiveFunction::Drop_Item => b"\x41\x54\x31\xc9\x31\xd2\x49\x89\xf4\x55\x53\x48\x89\xfb\x48\x83\xec\x00\xf3\x0f\x10\x4f\x00\x48\x8d\x6c\x24\x00\xc7\x44\x24\x20\x00\x00\x00\x00\xf3\x0f\x58\xc8\xf3\x0f\x10\x57\x00\x48\x8d\x7c\x24\x00",
            QuakeLiveFunction::G_SpawnGEntityFromSpawnVars => b"\x41\x56\x31\xc0\x41\x55\x41\x54\x55\x53\x48\x83\xec\x10\xe8\x00\x00\x00\x00\x48\x8b\x1d\x00\x00\x00\x00\x31\xc9\x48\x89\xc5\xc7\x44\x24\x04\x00\x00\x00\x00\x44\x8b\x83\x94\x09\x00\x00",
            QuakeLiveFunction::G_FreeEntity => b"\x48\x8b\x05\x00\x00\x00\x00\x53\x48\x89\xfb\x48\x8b\x00\xff\x90\x00\x00\x00\x00\x8b\x83\x00\x00\x00\x00\x85\xc0\x74\x00\x5b\xc3",
            QuakeLiveFunction::CaScoreboard => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x98\x08\x00\x00\x4c\x8b\x25\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x28\x00\x00\x00\x48\x89\x84\x24\x88\x08\x00\x00\x31\xc0\xc6\x84\x24\x80\x04\x00\x00\x00\x41\x8b\x4c\x24\x54",
            QuakeLiveFunction::CtfScoreboard => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\xb8\x09\x00\x00\x4c\x8b\x35\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x28\x00\x00\x00\x48\x89\x84\x24\xa8\x09\x00\x00\x31\xc0\x48\x89\xbc\x24\x78\x01\x00\x00\xc6\x84\x24\xa0\x05\x00\x00\x00\x45\x8b\x46\x54",
            QuakeLiveFunction::FfaScoreboard => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\xa8\x08\x00\x00\x4c\x8b\x25\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x28\x00\x00\x00\x48\x89\x84\x24\x98\x08\x00\x00\x31\xc0\xc6\x84\x24\x90\x04\x00\x00\x00\x45\x8b\x5c\x24\x54",
            QuakeLiveFunction::FtScoreboard => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x88\x09\x00\x00\x4c\x8b\x35\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x28\x00\x00\x00\x48\x89\x84\x24\x78\x09\x00\x00\x31\xc0\x48\x89\xbc\x24\x58\x01\x00\x00\xc6\x84\x24\x70\x05\x00\x00\x00\x41\x8b\x4e\x54",
            QuakeLiveFunction::RrScoreboard => b"\x41\x57\xb9\x80\x00\x00\x00\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\xb8\x08\x00\x00\x48\x8b\x1d\x00\x00\x00\x00\x4c\x8d\xa4\x24\xa0\x00\x00\x00",
            QuakeLiveFunction::TdmScoreboard => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x88\x09\x00\x00\x4c\x8b\x35\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x28\x00\x00\x00\x48\x89\x84\x24\x78\x09\x00\x00\x31\xc0\x48\x89\xbc\x24\x58\x01\x00\x00\xc6\x84\x24\x70\x05\x00\x00\x00\x45\x8b\x4e\x54",
            #[cfg(any(all(target_os = "linux", feature = "clientkick-fix"), test))]
            QuakeLiveFunction::Cmd_Callvote_f => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x48\x89\xfd\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00",
            #[cfg(any(all(target_os = "linux", feature = "race-hooks"), test))]
            QuakeLiveFunction::RacePointTouch => b"\x41\x55\x41\x54\x55\x48\x89\xf5\x53\x48\x83\xec\x08\x48\x8b\x9e\x40\x02\x00\x00\x48\x85\xdb\x74\x00\x4c\x8b\x25\x00\x00\x00\x00\x45\x8b\x44\x24\x18\x45\x85\xc0\x7e\x00",
            #[cfg(any(all(target_os = "linux", feature = "steam-query-limit"), test))]
            QuakeLiveFunction::SV_HandleSteamPacket => b"\x8b\x15\x00\x00\x00\x00\x31\xc0\x85\xd2\x75\x00\xc3\x0f\x1f\x00\x41\x54\x55\x48\x89\xf5\x53\x0f\xb6\x57\x04\x48\x89\xfb\x0f\xb6\x47\x05\x0f\xb6\x4f\x07\xc1\xe2\x18\xc1\xe0\x10\x01\xc2\x0f\xb6\x47\x06",
            #[cfg(any(all(target_os = "linux", feature = "zmq-rcon-fix"), test))]
            QuakeLiveFunction::Zsock_SetRouterMandatory => b"\x53\x48\x89\xfb\x48\x83\xec\x10\x48\x85\xff\x89\x74\x24\x0c\x0f\x84\x00\x00\x00\x00\xe8\x00\x00\x00\x00\x83\xf8\x06\x48\x89\xdf\x75\x00\xe8\x00\x00\x00\x00\x48\x8d\x54\x24\x0c\xb9\x04\x00\x00\x00\xbe\x21\x00\x00\x00\x48\x89\xc7\xe8\x00\x00\x00\x00\x85",
            #[cfg(any(all(target_os = "linux", feature = "zmq-rcon-fix"), test))]
            QuakeLiveFunction::Rcon_SocketInit => b"\xbf\xe5\x20\x51\x00\x31\xc0\xe8\x00\x00\x00\x00\x48\x8b\x3d\x00\x00\x00\x00\xe8\x00\x00\x00\x00\x48\x89\x05\x00\x00\x00\x00\x5b\xc3",
            #[cfg(any(all(target_os = "linux", feature = "botlib-route-fix"), test))]
            QuakeLiveFunction::AAS_AreaRouteToGoalArea => b"\x8b\x05\x00\x00\x00\x00\x85\xc0\x74\x00\x41\x57\x41\x56\x4d\x89\xc6\x41\x55\x4d\x89\xcd\x41\x54\x55\x89\xd5\x53\x89\xfb\x48\x83\xec\x00\x39\xd7\x0f\x84\x00\x00\x00\x00\x85\xff\x7e\x00\x8b\x05\x00\x00\x00\x00\x39\xc7\x7d\x00\x85\xd2\x7e\x00\x39\xc2\x49\x89\xf7\x41\x89\xcc\x7c\x00",
            #[cfg(any(target_os = "linux", test))]
            QuakeLiveFunction::FS_ReadFile => b"\x41\x55\x41\x54\x55\x48\x89\xf5\x53\x48\x89\xfb\x48\x83\xec\x18\x48\x83\x3d\x00\x00\x00\x00\x00\x0f\x84\x00\x00\x00\x00\x48\x85\xdb\x0f\x84\x00\x00\x00\x00",
            #[cfg(any(target_os = "linux", test))]
            QuakeLiveFunction::FS_FreeFile => b"\x48\x83\x3d\x00\x00\x00\x00\x00\x53\x48\x89\xfb\x74\x00\x48\x85\xdb\x74\x00\x48\x89\xdf\x83\x2d\x00\x00\x00\x00\x01\xe8\x00\x00\x00\x00\x8b\x05\x00\x00\x00\x00\x85\xc0",
            #[cfg(any(target_os = "linux", test))]
            QuakeLiveFunction::FS_ListFilteredFiles => b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x48\x89\xd5\x53\x48\x81\xec\x68\x81\x00\x00\x64\x48\x8b\x04\x25\x28\x00\x00\x00\x48\x89\x84\x24\x58\x81\x00\x00\x31\xc0\x48\x83\x3d\x00\x00\x00\x00\x00",
            #[cfg(any(target_os = "linux", test))]
            QuakeLiveFunction::FS_FreeFileList => b"\x55\x48\x89\xfd\x53\x48\x83\xec\x08\x48\x83\x3d\x00\x00\x00\x00\x00\x74\x00\x48\x85\xed\x74\x00\x48\x8b\x7d\x00\x48\x8d\x5d\x08\x48\x85\xff\x74\x00\x0f\x1f\x00\x48\x83\xc3\x08\xe8\x00\x00\x00\x00",
        }
    }

    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn mask(&self) -> &[u8] {
        match self {
            QuakeLiveFunction::Com_Printf => b"XXXXXXX----XXXXXX----XXXX----XXXX----XXXX----",
            QuakeLiveFunction::Cmd_AddCommand => b"XXXXXXXXXXXXXXX-XXX----XXXX-X-XXXXXXXXX-XXX-XXX",
            QuakeLiveFunction::Cmd_Args => b"XX----XX----XXX-XX----XXXXX-XX-XXXX-XXXXXXX----X",
            QuakeLiveFunction::Cmd_Argv => b"XX----X----X-XXXXXXX----XX",
            QuakeLiveFunction::Cmd_Argc => b"XX----X",
            QuakeLiveFunction::Cmd_Tokenizestring => {
                b"XXXXXX--X----XXXXXX----XXXX----X----X----XX----"
            }
            QuakeLiveFunction::Cbuf_ExecuteText => {
                b"XX-X-XX-X-XXX-X----XXXXX----XXX-XXXX-XX-X-X----X"
            }
            QuakeLiveFunction::Cvar_FindVar => b"XXXXXXXX-X----XXXX----XXXX-X-XXXXXX-XXXX-XXXXXX",
            QuakeLiveFunction::Cvar_Get => b"XXXXXXXXXXXXXXXXXXXXXX----XXXXX----XXXX----XX",
            QuakeLiveFunction::Cvar_GetLimit => b"XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX-X----XXXXXXXXX",
            QuakeLiveFunction::Cvar_Set2 => b"XXXXXXXXXXXXXXXXXXXXXXXXXXX----XXXX-X----XXXX----",
            QuakeLiveFunction::SV_SendServerCommand => {
                b"XXXXXXXXXXXX----XXXXXX----XXXX----XXXX----XXXX----"
            }
            QuakeLiveFunction::SV_ExecuteClientCommand => {
                b"XXXXXXXXXXXXXXX----XXXX-X----XXX----XXXX-X----XX"
            }
            QuakeLiveFunction::SV_Shutdown => b"XXX----XXXX-XXX-XXXX-XX",
            QuakeLiveFunction::SV_Map_f => b"XXX----XXXXXXX----XXXXX----XXXX----XXX----X----XXX",
            QuakeLiveFunction::SV_ClientEnterWorld => {
                b"XXXXXX--------XXXXXXXX----XXXXXX----XXXXXX-X----"
            }
            QuakeLiveFunction::SV_SetConfigstring => {
                b"XXXXXXXXXXXXXXXX----XXXXX----XXXX----XXXX----XXXX-"
            }
            QuakeLiveFunction::SV_GetConfigstring => {
                b"XXXXXXXXXXXXXXX-XX----X-XXXX----XXXX-XXXXXXXXX"
            }
            QuakeLiveFunction::SV_DropClient => {
                b"XXXXXXXXXX-XX-XX----XXX----XXXXXXX-XXXXXX-X-X----"
            }
            QuakeLiveFunction::Sys_SetModuleOffset => {
                b"XXXXXXXXXXXXXXXXX----XXX-X----X----X----XXXXXX-"
            }
            QuakeLiveFunction::SV_SpawnServer => {
                b"XXXXXXXXXXXXXXX----XXXXX----XXXX----XXX----XXX----"
            }
            QuakeLiveFunction::Cmd_ExecuteString => {
                b"XXXXXXXX----XXX----XXXXX----XXX----X----XXXX-X-X"
            }
            QuakeLiveFunction::G_InitGame => b"XXXXXXX----XXXXXX----XXXX----XXXX----XXXX----",
            QuakeLiveFunction::G_ShutdownGame => b"",
            QuakeLiveFunction::G_RunFrame => b"XX----XXX-XX",
            QuakeLiveFunction::ClientConnect => b"XXXXXXXXXXXXXXXXXXXXX-XXXXXX----XXX----XXXXX----",
            QuakeLiveFunction::G_StartKamikaze => {
                b"XXXXXXXXXXXXXX-X----XXX----XXX----XXXXXX-XXX----"
            }
            QuakeLiveFunction::ClientSpawn => b"XXXXXXXXXXXXXXXX----XXX----XXXXX----XXXX----XX",
            QuakeLiveFunction::G_Damage => b"XXXXXXXXXXXXXXXX----XXX----XXX----XXXXX----",
            QuakeLiveFunction::FireWeapon => b"XXXXXXXXXXXXXXXXXXXXXXX----XXXX----XXX----XXXXX",
            QuakeLiveFunction::G_StatsMedal | QuakeLiveFunction::G_StatsFlagStatus => {
                b"XXXXXXXXXXXXXXXXXXXXXXXX----XXXXXXXXXXXXXXXXXXX----XXX----"
            }
            QuakeLiveFunction::G_AddEvent => b"XXX-XXX----XXXX-XX----X----X----X----XXXX----",
            #[cfg(any(all(target_os = "linux", feature = "target-push-fix"), test))]
            QuakeLiveFunction::G_Sound => b"XXXXXXXXXXXXXXXX----XXXXXXXX",
            #[cfg(any(target_os = "linux", test))]
            QuakeLiveFunction::CheckPrivileges => {
                b"XXXX----XXXXXX----XXXXXXXXXXXXXXXXX----X-XXX----"
            }
            QuakeLiveFunction::Touch_Item => b"XXXXXXXXXXXXXXXX----XXX----XXXX-XX----XXX-XXX----",
            QuakeLiveFunction::LaunchItem => b"XXXXXXXXXXXXXXXXXXXX-X----XXX----XXXXXXXXX----",
            #[cfg(any(target_os = "linux", test))]
            QuakeLiveFunction::Drop_Item => b"XXXXXXXXXXXXXXXXX-XXXX-XXXX-XXXX----XXXXXXXX-XXXX-",
            QuakeLiveFunction::G_SpawnGEntityFromSpawnVars => {
                b"XXXXXXXXXXXXXXX----XXX----XXXXXXXXXXXXXXXXXXXX"
            }
            QuakeLiveFunction::G_FreeEntity => b"XXX----XXXXXXXXX----XX----XXX-XX",
            QuakeLiveFunction::CaScoreboard => {
                b"XXXXXXXXXXXXXXXXXXXX----XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX"
            }
            QuakeLiveFunction::CtfScoreboard => {
                b"XXXXXXXXXXXXXXXXXXXX----XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX"
            }
            QuakeLiveFunction::FfaScoreboard => {
                b"XXXXXXXXXXXXXXXXXXXX----XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX"
            }
            QuakeLiveFunction::FtScoreboard => {
                b"XXXXXXXXXXXXXXXXXXXX----XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX"
            }
            QuakeLiveFunction::RrScoreboard => b"XXXXXXXXXXXXXXXXXXXXXXXXX----XXXXXXXX",
            QuakeLiveFunction::TdmScoreboard => {
                b"XXXXXXXXXXXXXXXXXXXX----XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX"
            }
            #[cfg(any(all(target_os = "linux", feature = "clientkick-fix"), test))]
            QuakeLiveFunction::Cmd_Callvote_f => b"XXXXXXXXXXXXXXXX----XXXXX----XXXX----XXX----",
            #[cfg(any(all(target_os = "linux", feature = "race-hooks"), test))]
            QuakeLiveFunction::RacePointTouch => b"XXXXXXXXXXXXXXXXXXXXXXXX-XXX----XXXXXXXXX-",
            #[cfg(any(all(target_os = "linux", feature = "steam-query-limit"), test))]
            QuakeLiveFunction::SV_HandleSteamPacket => {
                b"XX----XXXXX-XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX"
            }
            #[cfg(any(all(target_os = "linux", feature = "zmq-rcon-fix"), test))]
            QuakeLiveFunction::Zsock_SetRouterMandatory => {
                b"XXXXXXXXXXXXXXXXX----X----XXXXXXX-X----XXXXXXXXXXXXXXXXXXX----X"
            }
            #[cfg(any(all(target_os = "linux", feature = "zmq-rcon-fix"), test))]
            QuakeLiveFunction::Rcon_SocketInit => b"XXXXXXXX----XXX----X----XXX----XX",
            #[cfg(any(all(target_os = "linux", feature = "botlib-route-fix"), test))]
            QuakeLiveFunction::AAS_AreaRouteToGoalArea => {
                b"XX----XXX-XXXXXXXXXXXXXXXXXXXXXXX-XXXX----XXX-XX----XXX-XXX-XXXXXXXXX-"
            }
            #[cfg(any(target_os = "linux", test))]
            QuakeLiveFunction::FS_ReadFile => b"XXXXXXXXXXXXXXXXXXX----XXX----XXXXX----",
            #[cfg(any(target_os = "linux", test))]
            QuakeLiveFunction::FS_FreeFile => b"XXX----XXXXXX-XXXX-XXXXX----XX----XX----XX",
            #[cfg(any(target_os = "linux", test))]
            QuakeLiveFunction::FS_ListFilteredFiles => {
                b"XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX----X"
            }
            #[cfg(any(target_os = "linux", test))]
            QuakeLiveFunction::FS_FreeFileList => {
                b"XXXXXXXXXXXX----XX-XXXX-XXXXXXXXXXXX-XXXXXXXX----"
            }
        }
    }
}

#[cfg(test)]
mod quake_live_function_tests {
    use pretty_assertions::assert_eq;
    use procfs::process::{MMPermissions, MMapExtension, MMapPath, MemoryMap};
    use rstest::rstest;

    use super::{QuakeLiveFunction, pattern_search, pattern_search_module};

    const CMD_ARGC_BYTES: [u8; 7] = [0x8b, 0x05, 0x01, 0x02, 0x03, 0x04, 0xc3];

    fn region_bounds(bytes: &[u8]) -> (usize, usize) {
        let start = bytes.as_ptr() as usize;
        (start, start + bytes.len())
    }

    fn search(bytes: &[u8], length: usize) -> Option<usize> {
        assert!(length <= bytes.len());
        // SAFETY: the slice is readable for `length` bytes.
        unsafe { pattern_search(bytes.as_ptr(), length, QuakeLiveFunction::Cmd_Argc) }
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

    fn memory_map_of(bytes: &[u8], perms: MMPermissions) -> MemoryMap {
        let (start, end) = region_bounds(bytes);
        MemoryMap {
            address: (start as u64, end as u64),
            perms,
            offset: 0,
            dev: (0, 0),
            inode: 0,
            pathname: MMapPath::Anonymous,
            extension: MMapExtension::default(),
        }
    }

    #[test]
    fn pattern_search_module_skips_regions_that_are_not_executable() {
        let mut bytes = vec![0x90; 16];
        bytes[5..12].copy_from_slice(&CMD_ARGC_BYTES);
        let data_map = memory_map_of(&bytes, MMPermissions::READ | MMPermissions::WRITE);

        assert_eq!(
            pattern_search_module(&[&data_map], QuakeLiveFunction::Cmd_Argc),
            None
        );
    }

    #[test]
    fn pattern_search_module_searches_readable_executable_regions() {
        let mut bytes = vec![0x90; 16];
        bytes[5..12].copy_from_slice(&CMD_ARGC_BYTES);
        let code_map = memory_map_of(&bytes, MMPermissions::READ | MMPermissions::EXECUTE);
        let (start, _) = region_bounds(&bytes);

        assert_eq!(
            pattern_search_module(&[&code_map], QuakeLiveFunction::Cmd_Argc),
            Some(start + 5)
        );
    }

    #[rstest]
    #[case(QuakeLiveFunction::Com_Printf, "Com_Printf")]
    #[case(QuakeLiveFunction::Cmd_AddCommand, "Cmd_AddCommand")]
    #[case(QuakeLiveFunction::Cmd_Args, "Cmd_Args")]
    #[case(QuakeLiveFunction::Cmd_Argv, "Cmd_Argv")]
    #[case(QuakeLiveFunction::Cmd_Argc, "Cmd_Argc")]
    #[case(QuakeLiveFunction::Cmd_Tokenizestring, "Cmd_Tokenizestring")]
    #[case(QuakeLiveFunction::Cbuf_ExecuteText, "Cbuf_ExecuteText")]
    #[case(QuakeLiveFunction::Cvar_FindVar, "Cvar_FindVar")]
    #[case(QuakeLiveFunction::Cvar_Get, "Cvar_Get")]
    #[case(QuakeLiveFunction::Cvar_GetLimit, "Cvar_GetLimit")]
    #[case(QuakeLiveFunction::Cvar_Set2, "Cvar_Set2")]
    #[case(QuakeLiveFunction::SV_SendServerCommand, "SV_SendServerCommand")]
    #[case(QuakeLiveFunction::SV_ExecuteClientCommand, "SV_ExecuteClientCommand")]
    #[case(QuakeLiveFunction::SV_Shutdown, "SV_Shutdown")]
    #[case(QuakeLiveFunction::SV_Map_f, "SV_Map_f")]
    #[case(QuakeLiveFunction::SV_ClientEnterWorld, "SV_ClientEnterWorld")]
    #[case(QuakeLiveFunction::SV_SetConfigstring, "SV_SetConfigstring")]
    #[case(QuakeLiveFunction::SV_GetConfigstring, "SV_GetConfigstring")]
    #[case(QuakeLiveFunction::SV_DropClient, "SV_DropClient")]
    #[case(QuakeLiveFunction::Sys_SetModuleOffset, "Sys_SetModuleOffset")]
    #[case(QuakeLiveFunction::SV_SpawnServer, "SV_SpawnServer")]
    #[case(QuakeLiveFunction::Cmd_ExecuteString, "Cmd_ExecuteString")]
    #[case(QuakeLiveFunction::G_InitGame, "G_InitGame")]
    #[case(QuakeLiveFunction::G_ShutdownGame, "G_ShutdownGame")]
    #[case(QuakeLiveFunction::G_RunFrame, "G_RunFrame")]
    #[case(QuakeLiveFunction::ClientConnect, "ClientConnect")]
    #[case(QuakeLiveFunction::G_StartKamikaze, "G_StartKamikaze")]
    #[case(QuakeLiveFunction::ClientSpawn, "ClientSpawn")]
    #[case(QuakeLiveFunction::G_Damage, "G_Damage")]
    #[case(QuakeLiveFunction::FireWeapon, "FireWeapon")]
    #[case(QuakeLiveFunction::G_StatsMedal, "G_StatsMedal")]
    #[case(QuakeLiveFunction::G_StatsFlagStatus, "G_StatsFlagStatus")]
    #[case(QuakeLiveFunction::G_AddEvent, "G_AddEvent")]
    #[case(QuakeLiveFunction::G_Sound, "G_Sound")]
    #[case(QuakeLiveFunction::CheckPrivileges, "CheckPrivileges")]
    #[case(QuakeLiveFunction::Touch_Item, "Touch_Item")]
    #[case(QuakeLiveFunction::LaunchItem, "LaunchItem")]
    #[case(QuakeLiveFunction::Drop_Item, "Drop_Item")]
    #[case(QuakeLiveFunction::G_FreeEntity, "G_FreeEntity")]
    #[case(
        QuakeLiveFunction::G_SpawnGEntityFromSpawnVars,
        "G_SpawnGEntityFromSpawnVars"
    )]
    #[case(QuakeLiveFunction::CaScoreboard, "CaScoreboard")]
    #[case(QuakeLiveFunction::CtfScoreboard, "CtfScoreboard")]
    #[case(QuakeLiveFunction::FfaScoreboard, "FfaScoreboard")]
    #[case(QuakeLiveFunction::FtScoreboard, "FtScoreboard")]
    #[case(QuakeLiveFunction::RrScoreboard, "RrScoreboard")]
    #[case(QuakeLiveFunction::TdmScoreboard, "TdmScoreboard")]
    #[case(QuakeLiveFunction::Cmd_Callvote_f, "Cmd_Callvote_f")]
    #[case(QuakeLiveFunction::RacePointTouch, "RacePointTouch")]
    #[case(QuakeLiveFunction::SV_HandleSteamPacket, "SV_HandleSteamPacket")]
    #[case(
        QuakeLiveFunction::Zsock_SetRouterMandatory,
        "Zsock_SetRouterMandatory"
    )]
    #[case(QuakeLiveFunction::Rcon_SocketInit, "Rcon_SocketInit")]
    #[case(QuakeLiveFunction::AAS_AreaRouteToGoalArea, "AAS_AreaRouteToGoalArea")]
    #[case(QuakeLiveFunction::FS_ReadFile, "FS_ReadFile")]
    #[case(QuakeLiveFunction::FS_FreeFile, "FS_FreeFile")]
    #[case(QuakeLiveFunction::FS_ListFilteredFiles, "FS_ListFilteredFiles")]
    #[case(QuakeLiveFunction::FS_FreeFileList, "FS_FreeFileList")]
    fn function_can_be_formatted(#[case] func: QuakeLiveFunction, #[case] output: &str) {
        let result = format!("{func}");
        assert_eq!(result, output);
    }

    #[rstest]
    #[case(QuakeLiveFunction::Com_Printf, b"\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x84\xc0\x48\x89\xb4\x24\x00\x00\x00\x00\x48\x89\x94\x24\x00\x00\x00\x00\x48\x89\x8c\x24\x00\x00\x00\x00\x4c\x89\x84\x24\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::Cmd_AddCommand, b"\x41\x55\x49\x89\xf5\x41\x54\x49\x89\xfc\x55\x53\x48\x83\xec\x00\x48\x8b\x1d\x00\x00\x00\x00\x48\x85\xdb\x75\x00\xeb\x00\x66\x90\x48\x8b\x1b\x48\x85\xdb\x74\x00\x48\x8b\x73\x00\x4c\x89\xe7")]
    #[case(QuakeLiveFunction::Cmd_Args, b"\x8b\x05\x00\x00\x00\x00\xc6\x05\x00\x00\x00\x00\x00\x83\xf8\x00\x0f\x8e\x00\x00\x00\x00\x41\x54\x44\x8d\x60\x00\x83\xe8\x00\x55\x48\x8d\x68\x00\x53\x31\xdb\x66\x0f\x1f\x84\x00\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::Cmd_Argv, b"\x3b\x3d\x00\x00\x00\x00\xb8\x00\x00\x00\x00\x73\x00\x48\x63\xff\x48\x8b\x04\xfd\x00\x00\x00\x00\xf3\xc3")]
    #[case(QuakeLiveFunction::Cmd_Argc, b"\x8b\x05\x00\x00\x00\x00\xc3")]
    #[case(QuakeLiveFunction::Cmd_Tokenizestring, b"\x48\x85\xff\x53\xc7\x05\x00\x00\x44\x00\x00\x00\x00\x00\x48\x89\xfb\x0f\x84\x00\x00\x00\x00\x48\x89\xfe\xba\x00\x00\x00\x00\xbf\x00\x00\x00\x00\xe8\x00\x00\x00\x00\x8b\x0d\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::Cbuf_ExecuteText, b"\x83\xff\x00\x74\x00\x83\xff\x00\x74\x00\x85\xff\x74\x00\xbe\x00\x00\x00\x00\x31\xff\x31\xc0\xe9\x00\x00\x00\x00\x0f\x1f\x40\x00\x48\x85\xf6\x74\x00\x80\x3e\x00\x75\x00\xe9\x00\x00\x00\x00\x90")]
    #[case(QuakeLiveFunction::Cvar_FindVar, b"\x55\x48\x89\xfd\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x48\x8b\x1c\xc5\x00\x00\x00\x00\x48\x85\xdb\x75\x00\xeb\x00\x0f\x1f\x00\x48\x8b\x5b\x00\x48\x85\xdb\x74\x00\x48\x8b\x33\x48\x89\xef")]
    #[case(QuakeLiveFunction::Cvar_Get, b"\x41\x56\x48\x85\xff\x41\x55\x41\x89\xd5\x41\x54\x49\x89\xf4\x55\x48\x89\xfd\x53\x0f\x84\x00\x00\x00\x00\x48\x85\xf6\x0f\x84\x00\x00\x00\x00\x48\x89\xef\xe8\x00\x00\x00\x00\x85\xc0")]
    #[case(QuakeLiveFunction::Cvar_GetLimit, b"\x41\x57\x45\x89\xc7\x41\x56\x49\x89\xd6\x41\x55\x49\x89\xcd\x41\x54\x49\x89\xf4\x31\xf6\x55\x48\x89\xfd\x48\x89\xd7\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x66\x0f\x14\xc0\x31\xf6\x4c\x89\xef")]
    #[case(QuakeLiveFunction::Cvar_Set2, b"\x41\x57\x31\xc0\x41\x56\x41\x89\xd6\x48\x89\xf2\x41\x55\x41\x54\x49\x89\xf4\x48\x89\xfe\x55\x48\x89\xfd\xbf\x00\x00\x00\x00\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x48\x89\xef\xe8\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::SV_SendServerCommand, b"\x41\x55\x41\x54\x55\x48\x89\xfd\x53\x48\x81\xec\x00\x00\x00\x00\x84\xc0\x48\x89\x94\x24\x00\x00\x00\x00\x48\x89\x8c\x24\x00\x00\x00\x00\x4c\x89\x84\x24\x00\x00\x00\x00\x4c\x89\x8c\x24\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::SV_ExecuteClientCommand, b"\x41\x55\x41\x89\xd5\x41\x54\x49\x89\xfc\x48\x89\xf7\x55\xbd\x00\x00\x00\x00\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x48\x8b\x1d\x00\x00\x00\x00\x48\x85\xdb\x75\x00\xe9\x00\x00\x00\x00\x66\x90")]
    #[case(QuakeLiveFunction::SV_Shutdown, b"\x48\x8b\x05\x00\x00\x00\x00\x48\x85\xc0\x74\x00\x44\x8b\x50\x00\x45\x85\xd2\x75\x00\xf3\xc3")]
    #[case(QuakeLiveFunction::SV_Map_f, b"\x41\x55\xbf\x00\x00\x00\x00\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00\xbf\x00\x00\x00\x00\x48\x89\xc5")]
    #[case(QuakeLiveFunction::SV_ClientEnterWorld, b"\x41\x55\x31\xc0\x49\xbd\x00\x00\x00\x00\x00\x00\x00\x00\x41\x54\x49\x89\xf4\x48\x8d\xb7\x00\x00\x00\x00\x55\x53\x48\x89\xfb\xbf\x00\x00\x00\x00\x48\x89\xdd\x48\x83\xec\x00\xe8\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::SV_SetConfigstring, b"\x41\x57\x41\x56\x41\x55\x41\x54\x41\x89\xfc\x55\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\x81\xff\x00\x00\x00\x00\x48\x89\x74\x24\x00")]
    #[case(QuakeLiveFunction::SV_GetConfigstring, b"\x41\x54\x85\xd2\x49\x89\xf4\x55\x89\xd5\x53\x48\x63\xdf\x7e\x00\x81\xfb\x00\x00\x00\x00\x77\x00\x48\x8b\x34\xdd\x00\x00\x00\x00\x48\x85\xf6\x74\x00\x5b\x89\xea\x4c\x89\xe7\x5d\x41\x5c")]
    #[case(QuakeLiveFunction::SV_DropClient, b"\x41\x54\x55\x48\x89\xfd\x53\x48\x83\xec\x00\x83\x3f\x00\x0f\x84\x00\x00\x00\x00\x48\x8b\x87\x00\x00\x00\x00\x49\x89\xf4\x48\x85\xc0\x74\x00\xf6\x80\xe0\x01\x00\x00\x00\x75\x00\xbb\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::Sys_SetModuleOffset, b"\x55\x48\x89\xf2\x31\xc0\x48\x89\xf5\x48\x89\xfe\x53\x48\x89\xfb\xbf\x00\x00\x00\x00\x48\x83\xec\x00\xe8\x00\x00\x00\x00\xbf\x00\x00\x00\x00\xb9\x00\x00\x00\x00\x48\x89\xde\xf3\xa6\x74\x00")]
    #[case(QuakeLiveFunction::SV_SpawnServer, b"\x41\x55\x41\x54\x41\x89\xf4\x55\x48\x89\xfd\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00\x31\xc0\xbf\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::Cmd_ExecuteString, b"\x41\x54\x49\x89\xfc\x55\x53\xe8\x00\x00\x00\x00\x44\x8b\x0d\x00\x00\x00\x00\x45\x85\xc9\x0f\x84\x00\x00\x00\x00\x48\x8b\x1d\x00\x00\x00\x00\xbd\x00\x00\x00\x00\x48\x85\xdb\x75\x00\xeb\x00\x90")]
    #[case(QuakeLiveFunction::G_InitGame, b"\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x84\xc0\x48\x89\xb4\x24\x00\x00\x00\x00\x48\x89\x94\x24\x00\x00\x00\x00\x48\x89\x8c\x24\x00\x00\x00\x00\x4c\x89\x84\x24\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::G_ShutdownGame, b"")]
    #[case(
        QuakeLiveFunction::G_RunFrame,
        b"\x8b\x05\x00\x00\x00\x00\x85\xc0\x74\x00\xf3\xc3"
    )]
    #[case(QuakeLiveFunction::ClientConnect, b"\x41\x57\x4c\x63\xff\x41\x56\x41\x89\xf6\x41\x55\x41\x54\x55\x4c\x89\xfd\x48\xc1\xe5\x00\x53\x89\xfb\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x2d\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::G_StartKamikaze, b"\x41\x55\x31\xc0\x41\x54\x55\x48\x89\xfd\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\x4c\x8b\x25\x00\x00\x00\x00\xc7\x40\x04\x00\x00\x00\x00\x48\x89\xc3\x41\x8b\x44\x00\x24\x89\x83\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::ClientSpawn, b"\x41\x57\x41\x56\x49\x89\xfe\x41\x55\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\xbf\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0")]
    #[case(QuakeLiveFunction::G_Damage, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x89\xfb\x48\x81\xec\x00\x00\x00\x00\x44\x8b\x97\x00\x00\x00\x00\x48\x8b\xaf\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::FireWeapon, b"\x41\x56\x41\x55\x41\x54\x55\x53\x48\x89\xfb\x48\x83\xec\x20\x48\x8b\xbf\x40\x02\x00\x00\xe8\x00\x00\x00\x00\x85\xc0\x0f\x84\x00\x00\x00\x00\x48\x8b\x05\x00\x00\x00\x00\xf3\x0f\x2a\x40\x0c")]
    #[case(QuakeLiveFunction::G_StatsMedal, b"\x41\x57\x49\x89\xf7\x31\xf6\x41\x56\x41\x89\xd6\x41\x55\x41\x54\x55\x48\x89\xfd\x53\x48\x81\xec\x00\x00\x00\x00\x48\x89\xe7\x48\x89\xe3\x64\x48\x8b\x04\x25\x28\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::G_StatsFlagStatus, b"\x41\x57\x41\x56\x41\x89\xfe\x41\x55\x41\x54\x41\x89\xf4\x31\xf6\x55\x48\x89\xd5\x53\x48\x81\xec\x00\x00\x00\x00\x48\x89\xe7\x48\x89\xe3\x64\x48\x8b\x04\x25\x28\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::G_AddEvent, b"\x85\xf6\x74\x00\x48\x8b\x8f\x00\x00\x00\x00\x48\x85\xc9\x74\x00\x8b\x81\x00\x00\x00\x00\x25\x00\x00\x00\x00\x05\x00\x00\x00\x00\x25\x00\x00\x00\x00\x09\xf0\x89\x81\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::G_Sound, b"\x53\x48\x81\xc7\x20\x02\x00\x00\x89\xd3\xbe\x2a\x00\x00\x00\xe8\x00\x00\x00\x00\x89\x98\xc0\x00\x00\x00\x5b\xc3")]
    #[case(QuakeLiveFunction::CheckPrivileges, b"\x41\x56\x89\x15\x00\x00\x00\x00\x49\x89\xfe\x48\x8d\x3d\x00\x00\x00\x00\x41\x55\x41\x89\xd5\x41\x54\x49\x89\xf4\x55\x31\xed\x53\x48\x8d\x1d\x00\x00\x00\x00\xeb\x00\x0f\x1f\x80\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::Touch_Item, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x89\xf3\x48\x81\xec\x00\x00\x00\x00\x4c\x8b\x86\x00\x00\x00\x00\x4d\x85\xc0\x74\x00\x8b\x96\x00\x00\x00\x00\x85\xd2\x7e\x00\x4c\x8b\x35\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::LaunchItem, b"\x41\x55\x31\xc0\x49\x89\xf5\x41\x54\x49\x89\xd4\x55\x48\x89\xfd\x53\x48\x83\xec\x00\xe8\x00\x00\x00\x00\xc7\x40\x04\x00\x00\x00\x00\x48\x89\xc3\x48\x89\xe8\x48\x2b\x05\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::Drop_Item, b"\x41\x54\x31\xc9\x31\xd2\x49\x89\xf4\x55\x53\x48\x89\xfb\x48\x83\xec\x00\xf3\x0f\x10\x4f\x00\x48\x8d\x6c\x24\x00\xc7\x44\x24\x20\x00\x00\x00\x00\xf3\x0f\x58\xc8\xf3\x0f\x10\x57\x00\x48\x8d\x7c\x24\x00")]
    #[case(
        QuakeLiveFunction::G_SpawnGEntityFromSpawnVars,
        b"\x41\x56\x31\xc0\x41\x55\x41\x54\x55\x53\x48\x83\xec\x10\xe8\x00\x00\x00\x00\x48\x8b\x1d\x00\x00\x00\x00\x31\xc9\x48\x89\xc5\xc7\x44\x24\x04\x00\x00\x00\x00\x44\x8b\x83\x94\x09\x00\x00"
    )]
    #[case(QuakeLiveFunction::G_FreeEntity, b"\x48\x8b\x05\x00\x00\x00\x00\x53\x48\x89\xfb\x48\x8b\x00\xff\x90\x00\x00\x00\x00\x8b\x83\x00\x00\x00\x00\x85\xc0\x74\x00\x5b\xc3")]
    #[case(QuakeLiveFunction::CaScoreboard, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x98\x08\x00\x00\x4c\x8b\x25\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x28\x00\x00\x00\x48\x89\x84\x24\x88\x08\x00\x00\x31\xc0\xc6\x84\x24\x80\x04\x00\x00\x00\x41\x8b\x4c\x24\x54")]
    #[case(QuakeLiveFunction::CtfScoreboard, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\xb8\x09\x00\x00\x4c\x8b\x35\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x28\x00\x00\x00\x48\x89\x84\x24\xa8\x09\x00\x00\x31\xc0\x48\x89\xbc\x24\x78\x01\x00\x00\xc6\x84\x24\xa0\x05\x00\x00\x00\x45\x8b\x46\x54")]
    #[case(QuakeLiveFunction::FfaScoreboard, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\xa8\x08\x00\x00\x4c\x8b\x25\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x28\x00\x00\x00\x48\x89\x84\x24\x98\x08\x00\x00\x31\xc0\xc6\x84\x24\x90\x04\x00\x00\x00\x45\x8b\x5c\x24\x54")]
    #[case(QuakeLiveFunction::FtScoreboard, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x88\x09\x00\x00\x4c\x8b\x35\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x28\x00\x00\x00\x48\x89\x84\x24\x78\x09\x00\x00\x31\xc0\x48\x89\xbc\x24\x58\x01\x00\x00\xc6\x84\x24\x70\x05\x00\x00\x00\x41\x8b\x4e\x54")]
    #[case(QuakeLiveFunction::RrScoreboard, b"\x41\x57\xb9\x80\x00\x00\x00\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\xb8\x08\x00\x00\x48\x8b\x1d\x00\x00\x00\x00\x4c\x8d\xa4\x24\xa0\x00\x00\x00")]
    #[case(QuakeLiveFunction::TdmScoreboard, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x53\x48\x81\xec\x88\x09\x00\x00\x4c\x8b\x35\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x28\x00\x00\x00\x48\x89\x84\x24\x78\x09\x00\x00\x31\xc0\x48\x89\xbc\x24\x58\x01\x00\x00\xc6\x84\x24\x70\x05\x00\x00\x00\x45\x8b\x4e\x54")]
    #[case(QuakeLiveFunction::Cmd_Callvote_f, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x48\x89\xfd\x53\x48\x81\xec\x00\x00\x00\x00\x64\x48\x8b\x04\x25\x00\x00\x00\x00\x48\x89\x84\x24\x00\x00\x00\x00\x31\xc0\xe8\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::RacePointTouch, b"\x41\x55\x41\x54\x55\x48\x89\xf5\x53\x48\x83\xec\x08\x48\x8b\x9e\x40\x02\x00\x00\x48\x85\xdb\x74\x00\x4c\x8b\x25\x00\x00\x00\x00\x45\x8b\x44\x24\x18\x45\x85\xc0\x7e\x00")]
    #[case(QuakeLiveFunction::SV_HandleSteamPacket, b"\x8b\x15\x00\x00\x00\x00\x31\xc0\x85\xd2\x75\x00\xc3\x0f\x1f\x00\x41\x54\x55\x48\x89\xf5\x53\x0f\xb6\x57\x04\x48\x89\xfb\x0f\xb6\x47\x05\x0f\xb6\x4f\x07\xc1\xe2\x18\xc1\xe0\x10\x01\xc2\x0f\xb6\x47\x06")]
    #[case(QuakeLiveFunction::Zsock_SetRouterMandatory, b"\x53\x48\x89\xfb\x48\x83\xec\x10\x48\x85\xff\x89\x74\x24\x0c\x0f\x84\x00\x00\x00\x00\xe8\x00\x00\x00\x00\x83\xf8\x06\x48\x89\xdf\x75\x00\xe8\x00\x00\x00\x00\x48\x8d\x54\x24\x0c\xb9\x04\x00\x00\x00\xbe\x21\x00\x00\x00\x48\x89\xc7\xe8\x00\x00\x00\x00\x85")]
    #[case(QuakeLiveFunction::Rcon_SocketInit, b"\xbf\xe5\x20\x51\x00\x31\xc0\xe8\x00\x00\x00\x00\x48\x8b\x3d\x00\x00\x00\x00\xe8\x00\x00\x00\x00\x48\x89\x05\x00\x00\x00\x00\x5b\xc3")]
    #[case(QuakeLiveFunction::AAS_AreaRouteToGoalArea, b"\x8b\x05\x00\x00\x00\x00\x85\xc0\x74\x00\x41\x57\x41\x56\x4d\x89\xc6\x41\x55\x4d\x89\xcd\x41\x54\x55\x89\xd5\x53\x89\xfb\x48\x83\xec\x00\x39\xd7\x0f\x84\x00\x00\x00\x00\x85\xff\x7e\x00\x8b\x05\x00\x00\x00\x00\x39\xc7\x7d\x00\x85\xd2\x7e\x00\x39\xc2\x49\x89\xf7\x41\x89\xcc\x7c\x00")]
    #[case(QuakeLiveFunction::FS_ReadFile, b"\x41\x55\x41\x54\x55\x48\x89\xf5\x53\x48\x89\xfb\x48\x83\xec\x18\x48\x83\x3d\x00\x00\x00\x00\x00\x0f\x84\x00\x00\x00\x00\x48\x85\xdb\x0f\x84\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::FS_FreeFile, b"\x48\x83\x3d\x00\x00\x00\x00\x00\x53\x48\x89\xfb\x74\x00\x48\x85\xdb\x74\x00\x48\x89\xdf\x83\x2d\x00\x00\x00\x00\x01\xe8\x00\x00\x00\x00\x8b\x05\x00\x00\x00\x00\x85\xc0")]
    #[case(QuakeLiveFunction::FS_ListFilteredFiles, b"\x41\x57\x41\x56\x41\x55\x41\x54\x55\x48\x89\xd5\x53\x48\x81\xec\x68\x81\x00\x00\x64\x48\x8b\x04\x25\x28\x00\x00\x00\x48\x89\x84\x24\x58\x81\x00\x00\x31\xc0\x48\x83\x3d\x00\x00\x00\x00\x00")]
    #[case(QuakeLiveFunction::FS_FreeFileList, b"\x55\x48\x89\xfd\x53\x48\x83\xec\x08\x48\x83\x3d\x00\x00\x00\x00\x00\x74\x00\x48\x85\xed\x74\x00\x48\x8b\x7d\x00\x48\x8d\x5d\x08\x48\x85\xff\x74\x00\x0f\x1f\x00\x48\x83\xc3\x08\xe8\x00\x00\x00\x00")]
    fn function_patterns(#[case] func: QuakeLiveFunction, #[case] expected_pattern: &[u8]) {
        assert_eq!(func.pattern(), expected_pattern);
    }

    #[rstest]
    #[case(
        QuakeLiveFunction::Com_Printf,
        b"XXXXXXX----XXXXXX----XXXX----XXXX----XXXX----"
    )]
    #[case(
        QuakeLiveFunction::Cmd_AddCommand,
        b"XXXXXXXXXXXXXXX-XXX----XXXX-X-XXXXXXXXX-XXX-XXX"
    )]
    #[case(
        QuakeLiveFunction::Cmd_Args,
        b"XX----XX----XXX-XX----XXXXX-XX-XXXX-XXXXXXX----X"
    )]
    #[case(QuakeLiveFunction::Cmd_Argv, b"XX----X----X-XXXXXXX----XX")]
    #[case(QuakeLiveFunction::Cmd_Argc, b"XX----X")]
    #[case(
        QuakeLiveFunction::Cmd_Tokenizestring,
        b"XXXXXX--X----XXXXXX----XXXX----X----X----XX----"
    )]
    #[case(
        QuakeLiveFunction::Cbuf_ExecuteText,
        b"XX-X-XX-X-XXX-X----XXXXX----XXX-XXXX-XX-X-X----X"
    )]
    #[case(
        QuakeLiveFunction::Cvar_FindVar,
        b"XXXXXXXX-X----XXXX----XXXX-X-XXXXXX-XXXX-XXXXXX"
    )]
    #[case(
        QuakeLiveFunction::Cvar_Get,
        b"XXXXXXXXXXXXXXXXXXXXXX----XXXXX----XXXX----XX"
    )]
    #[case(
        QuakeLiveFunction::Cvar_GetLimit,
        b"XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX-X----XXXXXXXXX"
    )]
    #[case(
        QuakeLiveFunction::Cvar_Set2,
        b"XXXXXXXXXXXXXXXXXXXXXXXXXXX----XXXX-X----XXXX----"
    )]
    #[case(
        QuakeLiveFunction::SV_SendServerCommand,
        b"XXXXXXXXXXXX----XXXXXX----XXXX----XXXX----XXXX----"
    )]
    #[case(
        QuakeLiveFunction::SV_ExecuteClientCommand,
        b"XXXXXXXXXXXXXXX----XXXX-X----XXX----XXXX-X----XX"
    )]
    #[case(QuakeLiveFunction::SV_Shutdown, b"XXX----XXXX-XXX-XXXX-XX")]
    #[case(
        QuakeLiveFunction::SV_Map_f,
        b"XXX----XXXXXXX----XXXXX----XXXX----XXX----X----XXX"
    )]
    #[case(
        QuakeLiveFunction::SV_ClientEnterWorld,
        b"XXXXXX--------XXXXXXXX----XXXXXX----XXXXXX-X----"
    )]
    #[case(
        QuakeLiveFunction::SV_SetConfigstring,
        b"XXXXXXXXXXXXXXXX----XXXXX----XXXX----XXXX----XXXX-"
    )]
    #[case(
        QuakeLiveFunction::SV_GetConfigstring,
        b"XXXXXXXXXXXXXXX-XX----X-XXXX----XXXX-XXXXXXXXX"
    )]
    #[case(
        QuakeLiveFunction::SV_DropClient,
        b"XXXXXXXXXX-XX-XX----XXX----XXXXXXX-XXXXXX-X-X----"
    )]
    #[case(
        QuakeLiveFunction::Sys_SetModuleOffset,
        b"XXXXXXXXXXXXXXXXX----XXX-X----X----X----XXXXXX-"
    )]
    #[case(
        QuakeLiveFunction::SV_SpawnServer,
        b"XXXXXXXXXXXXXXX----XXXXX----XXXX----XXX----XXX----"
    )]
    #[case(
        QuakeLiveFunction::Cmd_ExecuteString,
        b"XXXXXXXX----XXX----XXXXX----XXX----X----XXXX-X-X"
    )]
    #[case(
        QuakeLiveFunction::G_InitGame,
        b"XXXXXXX----XXXXXX----XXXX----XXXX----XXXX----"
    )]
    #[case(QuakeLiveFunction::G_ShutdownGame, b"")]
    #[case(QuakeLiveFunction::G_RunFrame, b"XX----XXX-XX")]
    #[case(
        QuakeLiveFunction::ClientConnect,
        b"XXXXXXXXXXXXXXXXXXXXX-XXXXXX----XXX----XXXXX----"
    )]
    #[case(
        QuakeLiveFunction::G_StartKamikaze,
        b"XXXXXXXXXXXXXX-X----XXX----XXX----XXXXXX-XXX----"
    )]
    #[case(
        QuakeLiveFunction::ClientSpawn,
        b"XXXXXXXXXXXXXXXX----XXX----XXXXX----XXXX----XX"
    )]
    #[case(
        QuakeLiveFunction::G_Damage,
        b"XXXXXXXXXXXXXXXX----XXX----XXX----XXXXX----"
    )]
    #[case(
        QuakeLiveFunction::FireWeapon,
        b"XXXXXXXXXXXXXXXXXXXXXXX----XXXX----XXX----XXXXX"
    )]
    #[case(
        QuakeLiveFunction::G_StatsMedal,
        b"XXXXXXXXXXXXXXXXXXXXXXXX----XXXXXXXXXXXXXXXXXXX----XXX----"
    )]
    #[case(
        QuakeLiveFunction::G_StatsFlagStatus,
        b"XXXXXXXXXXXXXXXXXXXXXXXX----XXXXXXXXXXXXXXXXXXX----XXX----"
    )]
    #[case(
        QuakeLiveFunction::G_AddEvent,
        b"XXX-XXX----XXXX-XX----X----X----X----XXXX----"
    )]
    #[case(QuakeLiveFunction::G_Sound, b"XXXXXXXXXXXXXXXX----XXXXXXXX")]
    #[case(
        QuakeLiveFunction::CheckPrivileges,
        b"XXXX----XXXXXX----XXXXXXXXXXXXXXXXX----X-XXX----"
    )]
    #[case(
        QuakeLiveFunction::Touch_Item,
        b"XXXXXXXXXXXXXXXX----XXX----XXXX-XX----XXX-XXX----"
    )]
    #[case(
        QuakeLiveFunction::LaunchItem,
        b"XXXXXXXXXXXXXXXXXXXX-X----XXX----XXXXXXXXX----"
    )]
    #[case(
        QuakeLiveFunction::Drop_Item,
        b"XXXXXXXXXXXXXXXXX-XXXX-XXXX-XXXX----XXXXXXXX-XXXX-"
    )]
    #[case(QuakeLiveFunction::G_FreeEntity, b"XXX----XXXXXXXXX----XX----XXX-XX")]
    #[case(
        QuakeLiveFunction::G_SpawnGEntityFromSpawnVars,
        b"XXXXXXXXXXXXXXX----XXX----XXXXXXXXXXXXXXXXXXXX"
    )]
    #[case(
        QuakeLiveFunction::CaScoreboard,
        b"XXXXXXXXXXXXXXXXXXXX----XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX"
    )]
    #[case(
        QuakeLiveFunction::CtfScoreboard,
        b"XXXXXXXXXXXXXXXXXXXX----XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX"
    )]
    #[case(
        QuakeLiveFunction::FfaScoreboard,
        b"XXXXXXXXXXXXXXXXXXXX----XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX"
    )]
    #[case(
        QuakeLiveFunction::FtScoreboard,
        b"XXXXXXXXXXXXXXXXXXXX----XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX"
    )]
    #[case(
        QuakeLiveFunction::RrScoreboard,
        b"XXXXXXXXXXXXXXXXXXXXXXXXX----XXXXXXXX"
    )]
    #[case(
        QuakeLiveFunction::TdmScoreboard,
        b"XXXXXXXXXXXXXXXXXXXX----XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX"
    )]
    #[case(
        QuakeLiveFunction::Cmd_Callvote_f,
        b"XXXXXXXXXXXXXXXX----XXXXX----XXXX----XXX----"
    )]
    #[case(
        QuakeLiveFunction::RacePointTouch,
        b"XXXXXXXXXXXXXXXXXXXXXXXX-XXX----XXXXXXXXX-"
    )]
    #[case(
        QuakeLiveFunction::SV_HandleSteamPacket,
        b"XX----XXXXX-XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX"
    )]
    #[case(
        QuakeLiveFunction::Zsock_SetRouterMandatory,
        b"XXXXXXXXXXXXXXXXX----X----XXXXXXX-X----XXXXXXXXXXXXXXXXXXX----X"
    )]
    #[case(
        QuakeLiveFunction::Rcon_SocketInit,
        b"XXXXXXXX----XXX----X----XXX----XX"
    )]
    #[case(
        QuakeLiveFunction::AAS_AreaRouteToGoalArea,
        b"XX----XXX-XXXXXXXXXXXXXXXXXXXXXXX-XXXX----XXX-XX----XXX-XXX-XXXXXXXXX-"
    )]
    #[case(
        QuakeLiveFunction::FS_ReadFile,
        b"XXXXXXXXXXXXXXXXXXX----XXX----XXXXX----"
    )]
    #[case(
        QuakeLiveFunction::FS_FreeFile,
        b"XXX----XXXXXX-XXXX-XXXXX----XX----XX----XX"
    )]
    #[case(
        QuakeLiveFunction::FS_ListFilteredFiles,
        b"XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX----X"
    )]
    #[case(
        QuakeLiveFunction::FS_FreeFileList,
        b"XXXXXXXXXXXX----XX-XXXX-XXXXXXXXXXXX-XXXXXXXX----"
    )]
    fn function_masks(#[case] func: QuakeLiveFunction, #[case] expected_mask: &[u8]) {
        assert_eq!(func.mask(), expected_mask);
    }

    fn original_test_func() -> String {
        "original".into()
    }

    fn replacement_test_func() -> String {
        "replacement".into()
    }

    #[rstest]
    #[case(QuakeLiveFunction::AAS_AreaRouteToGoalArea)]
    #[case(QuakeLiveFunction::SV_HandleSteamPacket)]
    #[case(QuakeLiveFunction::Rcon_SocketInit)]
    fn pattern_and_mask_have_the_same_length_and_match_any_byte_at_wildcards(
        #[case] func: QuakeLiveFunction,
    ) {
        let (pattern, mask) = (func.pattern(), func.mask());
        assert_eq!(pattern.len(), mask.len());
        let code: Vec<u8> = pattern
            .iter()
            .zip(mask)
            .map(|(byte, mask)| if *mask == b'X' { *byte } else { 0xaa })
            .collect();

        // SAFETY: the vector is readable for its whole length.
        let found = unsafe { pattern_search(code.as_ptr(), code.len(), func) };

        assert_eq!(found, Some(0));
    }

    #[test]
    #[cfg_attr(any(miri, target_os = "macos"), ignore)]
    fn sets_up_and_activates_replacement_function() {
        let ql_func = QuakeLiveFunction::Com_Printf;
        let result = ql_func.create_and_enable_generic_detour(
            original_test_func as fn() -> String,
            replacement_test_func as fn() -> String,
        );
        assert!(result.is_ok_and(|detour| detour.is_enabled() && detour.call() == "original"));
    }
}

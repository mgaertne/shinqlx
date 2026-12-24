#![cfg_attr(
    test,
    allow(
        dead_code,
        reason = "only called from the running game process, not from tests"
    )
)]
//! Keeps the routing of the bots out of the cache slot of areas without a cluster.
//!
//! The botlib of the engine keeps its routing caches in `clusterareacache[cluster][clusterareanum]`.
//! Cluster 0 holds the areas outside of every cluster and has no areas itself, so the lists of
//! cluster 0 and cluster 1 start at the same address. A route to an area without a cluster creates a
//! cache of 88 bytes without the arrays for travel times and reachabilities in that list, and a later
//! route to the first area of cluster 1 with the same travel flags is served from it. The reachability
//! numbers read behind the end of the block make `AAS_PredictRoute` fault on `BotAIPredictObstacles`.
//!
//! The replacement of `AAS_AreaRouteToGoalArea` reports no route whenever one of the areas has no
//! cluster. The engine already finds no route from such a start area, and the caches it creates for
//! such a goal area carry no data, so nothing that worked is lost.

use core::ffi::c_int;
use core::hint::cold_path;
use core::ptr;
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use detour::TypedDetour;
use log::{debug, error, info};
#[cfg(target_os = "linux")]
use {
    super::relative_target,
    crate::engine::modules::CodeSegment,
    crate::engine::{InitError, patterns, patterns::EngineFunction},
    core::fmt,
};

const NO_CLUSTER: c_int = 0;
const NO_ROUTE: c_int = 0;

const AREA_SETTINGS_SIZE: usize = 28;
const CLUSTER_OFFSET: usize = 12;

#[cfg(any(target_os = "linux", test))]
const LOADED_DISPLACEMENT_OFFSET: usize = 2;
#[cfg(any(target_os = "linux", test))]
const LOADED_INSTRUCTION_END: usize = 6;
#[cfg(any(target_os = "linux", test))]
const AREA_COUNT_DISPLACEMENT_OFFSET: usize = 0x30;
#[cfg(any(target_os = "linux", test))]
const AREA_COUNT_INSTRUCTION_END: usize = 0x34;
#[cfg(any(target_os = "linux", test))]
const AREA_SETTINGS_INSTRUCTION_OFFSET: usize = 0xca;
#[cfg(any(target_os = "linux", test))]
const AREA_SETTINGS_LOAD: [u8; 3] = [0x48, 0x8b, 0x05];
#[cfg(any(target_os = "linux", test))]
const AREA_SETTINGS_DISPLACEMENT_OFFSET: usize = 0xcd;
#[cfg(any(target_os = "linux", test))]
const AREA_SETTINGS_INSTRUCTION_END: usize = 0xd1;

type AreaRouteToGoalArea =
    extern "C" fn(c_int, *const f32, c_int, c_int, *mut c_int, *mut c_int) -> c_int;

/// The area table of the loaded AAS file, read from the statics of the engine.
#[derive(Clone, Copy, Debug)]
struct AasWorld {
    loaded: *const c_int,
    area_count: *const c_int,
    area_settings: *const *const u8,
}

// SAFETY: the pointers refer to statics of the engine that are only read.
unsafe impl Send for AasWorld {}
// SAFETY: see `Send`; sharing the reference gives no access beyond reading the statics.
unsafe impl Sync for AasWorld {}

impl AasWorld {
    /// The cluster of the area, or `None` if no AAS file is loaded or the area number is invalid.
    fn cluster_of(&self, area: c_int) -> Option<c_int> {
        // SAFETY: the pointers are statics of the engine that hold an int and a table pointer.
        let (loaded, area_count, settings) = unsafe {
            (
                ptr::read_volatile(self.loaded),
                ptr::read_volatile(self.area_count),
                ptr::read_volatile(self.area_settings),
            )
        };
        if loaded == 0 || settings.is_null() || area <= 0 || area >= area_count {
            return None;
        }
        let index = usize::try_from(area).ok()?;
        // SAFETY: `area` lies inside the table of `area_count` entries of the loaded AAS file.
        Some(unsafe {
            settings
                .add(index * AREA_SETTINGS_SIZE + CLUSTER_OFFSET)
                .cast::<c_int>()
                .read_unaligned()
        })
    }
}

/// Whether a route between the two areas has to be refused, given their clusters.
fn is_unroutable(
    area: c_int,
    goal: c_int,
    area_cluster: Option<c_int>,
    goal_cluster: Option<c_int>,
) -> bool {
    area != goal && (area_cluster == Some(NO_CLUSTER) || goal_cluster == Some(NO_CLUSTER))
}

struct RouteFix {
    world: AasWorld,
    detour: TypedDetour<AreaRouteToGoalArea>,
}

static ROUTE_FIX: OnceLock<RouteFix> = OnceLock::new();
static REFUSAL_REPORTED: AtomicBool = AtomicBool::new(false);

extern "C" fn shinqlx_aas_area_route_to_goal_area(
    area: c_int,
    origin: *const f32,
    goal: c_int,
    travel_flags: c_int,
    travel_time: *mut c_int,
    reachability: *mut c_int,
) -> c_int {
    let Some(fix) = ROUTE_FIX.get() else {
        cold_path();
        return NO_ROUTE;
    };
    if is_unroutable(
        area,
        goal,
        fix.world.cluster_of(area),
        fix.world.cluster_of(goal),
    ) {
        if !REFUSAL_REPORTED.swap(true, Ordering::Relaxed) {
            cold_path();
            info!(target: "shinqlx", func = "aas_area_route_to_goal_area"; "Refused a bot route from area {area} to area {goal}, which has no cluster. Further refusals are not logged.");
        }
        return NO_ROUTE;
    }
    fix.detour
        .call(area, origin, goal, travel_flags, travel_time, reachability)
}

/// Why the route fix could not be installed.
#[cfg(target_os = "linux")]
#[derive(Debug)]
enum InstallError {
    /// The function or the code around it is not the one the fix was written for.
    Engine(InitError),
    /// The code at the pattern match does not load the area table where it is expected.
    UnexpectedCode,
}

#[cfg(target_os = "linux")]
impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Engine(err) => write!(f, "{err:?}"),
            Self::UnexpectedCode => {
                write!(f, "the area table is not loaded where the fix expects it")
            }
        }
    }
}

/// Reads where the function finds the AAS statics.
///
/// # Safety
///
/// `function` must be the start of a pattern match of `AAS_AreaRouteToGoalArea` in readable code.
#[cfg(any(target_os = "linux", test))]
unsafe fn world_of(function: *const u8) -> Option<AasWorld> {
    // SAFETY: the function is longer than the offsets read here.
    let settings_load = unsafe {
        function
            .add(AREA_SETTINGS_INSTRUCTION_OFFSET)
            .cast::<[u8; 3]>()
            .read_unaligned()
    };
    if settings_load != AREA_SETTINGS_LOAD {
        return None;
    }
    // SAFETY: the displacements lie inside the code of the function.
    unsafe {
        Some(AasWorld {
            loaded: relative_target(function, LOADED_DISPLACEMENT_OFFSET, LOADED_INSTRUCTION_END)
                .cast(),
            area_count: relative_target(
                function,
                AREA_COUNT_DISPLACEMENT_OFFSET,
                AREA_COUNT_INSTRUCTION_END,
            )
            .cast(),
            area_settings: relative_target(
                function,
                AREA_SETTINGS_DISPLACEMENT_OFFSET,
                AREA_SETTINGS_INSTRUCTION_END,
            )
            .cast(),
        })
    }
}

#[cfg(target_os = "linux")]
fn enable_route_fix(maps: &[CodeSegment]) -> Result<(), InstallError> {
    let address = patterns::pattern_search_module(maps, EngineFunction::AAS_AreaRouteToGoalArea)
        .map_err(|err| {
            InstallError::Engine(err.for_function(EngineFunction::AAS_AreaRouteToGoalArea))
        })?;
    let function = ptr::with_exposed_provenance::<u8>(address);
    // SAFETY: the address starts a pattern match in the readable code of the engine.
    let world = unsafe { world_of(function) }.ok_or(InstallError::UnexpectedCode)?;
    // SAFETY: the pattern identifies `AAS_AreaRouteToGoalArea`, which has the signature of the type.
    let original = unsafe { core::mem::transmute::<*const u8, AreaRouteToGoalArea>(function) };
    // SAFETY: original and replacement are functions of the same signature.
    let detour = unsafe { TypedDetour::new(original, shinqlx_aas_area_route_to_goal_area) }
        .map_err(InitError::detour_not_created(
            EngineFunction::AAS_AreaRouteToGoalArea,
        ))
        .map_err(InstallError::Engine)?;
    let fix = ROUTE_FIX.get_or_init(|| RouteFix { world, detour });
    // SAFETY: the detour was created from the address of the engine function.
    unsafe { fix.detour.enable() }
        .map_err(InitError::detour_not_enabled(
            EngineFunction::AAS_AreaRouteToGoalArea,
        ))
        .map_err(InstallError::Engine)
}

/// Searches the engine for the routing function of the botlib and replaces it.
///
/// The fix is not essential for the game, so a changed engine only leaves the bots as they were.
#[cfg(target_os = "linux")]
pub(crate) fn install(maps: &[CodeSegment]) {
    match enable_route_fix(maps) {
        Ok(()) => {
            debug!(target: "shinqlx", func = "search_static_functions"; "Bot route fix installed");
        }
        Err(err) => {
            cold_path();
            error!(target: "shinqlx", func = "search_static_functions"; "{err}");
            error!(
                target: "shinqlx",
                func = "search_static_functions"; "Bot route fix not installed. \
                The server can crash when bots route to areas without a cluster."
            );
        }
    }
}

#[cfg(test)]
mod botlib_route_fix_tests {
    use core::ffi::c_int;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{
        AREA_SETTINGS_INSTRUCTION_OFFSET, AREA_SETTINGS_LOAD, AasWorld, is_unroutable, world_of,
    };

    #[rstest]
    #[case(5, 9, Some(1), Some(1), false)]
    #[case(5, 9, Some(1), Some(0), true)]
    #[case(5, 9, Some(0), Some(1), true)]
    #[case(5, 9, Some(0), Some(0), true)]
    #[case(5, 5, Some(0), Some(0), false)]
    #[case(5, 9, Some(-3), Some(1), false)]
    #[case(5, 9, Some(1), Some(-3), false)]
    #[case(5, 9, None, Some(0), true)]
    #[case(5, 9, Some(0), None, true)]
    #[case(5, 9, None, None, false)]
    #[case(5, 9, Some(2), None, false)]
    fn refuses_routes_that_touch_an_area_without_a_cluster(
        #[case] area: c_int,
        #[case] goal: c_int,
        #[case] area_cluster: Option<c_int>,
        #[case] goal_cluster: Option<c_int>,
        #[case] expected: bool,
    ) {
        assert_eq!(
            is_unroutable(area, goal, area_cluster, goal_cluster),
            expected
        );
    }

    fn settings_with_clusters(clusters: &[c_int]) -> Vec<c_int> {
        clusters
            .iter()
            .flat_map(|cluster| [0, 0, 0, *cluster, 0, 0, 0])
            .collect()
    }

    #[rstest]
    #[case(0, None)]
    #[case(1, Some(0))]
    #[case(2, Some(4))]
    #[case(3, Some(-2))]
    #[case(4, None)]
    #[case(-1, None)]
    fn reads_the_cluster_of_a_valid_area(#[case] area: c_int, #[case] expected: Option<c_int>) {
        let settings = settings_with_clusters(&[7, 0, 4, -2]);
        let table = settings.as_ptr().cast::<u8>();
        let (loaded, area_count) = (1, 4);
        let world = AasWorld {
            loaded: &loaded,
            area_count: &area_count,
            area_settings: &table,
        };

        assert_eq!(world.cluster_of(area), expected);
    }

    #[test]
    fn knows_no_cluster_without_a_loaded_aas_file() {
        let settings = settings_with_clusters(&[7, 0, 4, -2]);
        let table = settings.as_ptr().cast::<u8>();
        let (loaded, area_count) = (0, 4);
        let world = AasWorld {
            loaded: &loaded,
            area_count: &area_count,
            area_settings: &table,
        };

        assert_eq!(world.cluster_of(1), None);
    }

    #[test]
    fn knows_no_cluster_without_an_area_table() {
        let table: *const u8 = core::ptr::null();
        let (loaded, area_count) = (1, 4);
        let world = AasWorld {
            loaded: &loaded,
            area_count: &area_count,
            area_settings: &table,
        };

        assert_eq!(world.cluster_of(1), None);
    }

    #[test]
    fn world_is_not_read_from_unexpected_code() {
        let code = [0x90_u8; 0xe0];

        // SAFETY: the buffer is longer than every offset the function reads.
        assert!(unsafe { world_of(code.as_ptr()) }.is_none());
    }

    #[test]
    fn the_replacement_reports_no_route_before_the_fix_is_installed() {
        let route = super::shinqlx_aas_area_route_to_goal_area(
            1,
            core::ptr::null(),
            2,
            0,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        );

        assert_eq!(route, super::NO_ROUTE);
    }

    #[cfg(target_os = "linux")]
    mod installation {
        use pretty_assertions::assert_eq;

        use super::super::{InstallError, enable_route_fix, install};

        #[test]
        fn the_fix_is_not_enabled_without_a_code_segment_of_the_engine() {
            assert!(matches!(
                enable_route_fix(&[]),
                Err(InstallError::Engine(_))
            ));
        }

        #[test]
        fn installing_without_a_code_segment_leaves_the_engine_as_it_was() {
            install(&[]);

            assert!(enable_route_fix(&[]).is_err());
        }

        #[test]
        fn unexpected_code_is_reported_with_the_reason() {
            assert_eq!(
                InstallError::UnexpectedCode.to_string(),
                "the area table is not loaded where the fix expects it"
            );
        }

        #[test]
        fn an_engine_error_is_reported_with_its_details() {
            let error = enable_route_fix(&[]).expect_err("there is no engine to search");

            assert!(!error.to_string().is_empty());
        }
    }

    #[test]
    fn world_follows_the_displacements_of_the_code() {
        let mut code = [0x90_u8; 0xe0];
        code[AREA_SETTINGS_INSTRUCTION_OFFSET..AREA_SETTINGS_INSTRUCTION_OFFSET + 3]
            .copy_from_slice(&AREA_SETTINGS_LOAD);
        code[2..6].copy_from_slice(&0x10_i32.to_le_bytes());
        code[0x30..0x34].copy_from_slice(&0x20_i32.to_le_bytes());
        code[0xcd..0xd1].copy_from_slice(&0x30_i32.to_le_bytes());
        let base = code.as_ptr();

        // SAFETY: the buffer is longer than every offset the function reads.
        let world = unsafe { world_of(base) }.expect("the settings load is in place");

        assert_eq!(world.loaded, base.wrapping_add(6 + 0x10).cast());
        assert_eq!(world.area_count, base.wrapping_add(0x34 + 0x20).cast());
        assert_eq!(world.area_settings, base.wrapping_add(0xd1 + 0x30).cast());
    }
}

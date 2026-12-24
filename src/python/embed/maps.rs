use pyo3::exceptions::PyValueError;
use pyo3::types::PyTuple;

use crate::gametypes::GameTypes;
use crate::maps::{loader, name, store};
use crate::python::prelude::*;
use crate::python::{FactoryInfo, MapInfo};

/// The installed maps, one `MapInfo` per map, sorted by name.
#[pyfunction]
#[pyo3(name = "maps", signature = (gametype = None), text_signature = "(gametype=None)")]
pub(crate) fn pyshinqlx_maps<'py>(
    py: Python<'py>,
    gametype: Option<&str>,
) -> PyResult<Bound<'py, PyTuple>> {
    if let Some(gametype) = gametype
        && !GameTypes::ALL
            .iter()
            .any(|known| known.type_short() == gametype)
    {
        return Err(PyValueError::new_err(format!(
            "unknown game type '{gametype}', use a short name of GameTypes."
        )));
    }

    let infos = store::current().map_or_else(Vec::new, |snapshot| {
        snapshot
            .maps
            .values()
            .filter(|map| {
                gametype.is_none_or(|gametype| {
                    map.gametypes()
                        .iter()
                        .any(|known| known.type_short() == gametype)
                })
            })
            .cloned()
            .map(MapInfo)
            .collect()
    });
    let infos = infos
        .into_iter()
        .map(|info| Bound::new(py, info))
        .collect::<PyResult<Vec<_>>>()?;
    PyTuple::new(py, infos)
}

/// Whether a scan of the maps has finished, so that the catalog can be read.
#[pyfunction]
#[pyo3(name = "catalog_ready")]
pub(crate) fn pyshinqlx_catalog_ready() -> bool {
    store::has_snapshot()
}

/// Every map that is installed or can be mounted from a workshop item on the disk, sorted by name.
#[pyfunction]
#[pyo3(name = "catalog_maps", signature = (gametype = None), text_signature = "(gametype=None)")]
pub(crate) fn pyshinqlx_catalog_maps<'py>(
    py: Python<'py>,
    gametype: Option<&str>,
) -> PyResult<Bound<'py, PyTuple>> {
    if let Some(gametype) = gametype
        && !GameTypes::ALL
            .iter()
            .any(|known| known.type_short() == gametype)
    {
        return Err(PyValueError::new_err(format!(
            "unknown game type '{gametype}', use a short name of GameTypes."
        )));
    }

    let infos = store::current().map_or_else(Vec::new, |snapshot| {
        snapshot
            .catalog_maps()
            .into_values()
            .filter(|map| {
                gametype.is_none_or(|gametype| {
                    map.gametypes()
                        .iter()
                        .any(|known| known.type_short() == gametype)
                })
            })
            .map(MapInfo)
            .collect()
    });
    let infos = infos
        .into_iter()
        .map(|info| Bound::new(py, info))
        .collect::<PyResult<Vec<_>>>()?;
    PyTuple::new(py, infos)
}

/// The information about one map of the catalog, wherever it comes from.
#[pyfunction]
#[pyo3(name = "catalog_map_info")]
pub(crate) fn pyshinqlx_catalog_map_info(name: &str) -> Option<MapInfo> {
    store::current()?
        .catalog_map(&name::map_key(name))
        .map(MapInfo)
}

/// The information about one map.
#[pyfunction]
#[pyo3(name = "map_info")]
pub(crate) fn pyshinqlx_map_info(name: &str) -> Option<MapInfo> {
    store::current()?
        .maps
        .get(&name::map_key(name))
        .cloned()
        .map(MapInfo)
}

/// The factories of all installed `.factories` files, the most important first.
#[pyfunction]
#[pyo3(name = "factories")]
pub(crate) fn pyshinqlx_factories(py: Python<'_>) -> PyResult<Bound<'_, PyTuple>> {
    let factories = store::current().map_or_else(Vec::new, |snapshot| {
        snapshot
            .factories
            .iter()
            .cloned()
            .map(FactoryInfo)
            .collect()
    });
    let factories = factories
        .into_iter()
        .map(|factory| Bound::new(py, factory))
        .collect::<PyResult<Vec<_>>>()?;
    PyTuple::new(py, factories)
}

/// The factory with an id.
#[pyfunction]
#[pyo3(name = "factory_info")]
pub(crate) fn pyshinqlx_factory_info(factory_id: &str) -> Option<FactoryInfo> {
    store::current()?
        .factories
        .iter()
        .find(|info| info.factory.id.eq_ignore_ascii_case(factory_id))
        .cloned()
        .map(FactoryInfo)
}

/// Asks for a new scan of the maps in the background and returns at once.
#[pyfunction]
#[pyo3(name = "reload_maps")]
pub(crate) fn pyshinqlx_reload_maps() -> bool {
    loader::request_refresh()
}

#[cfg(test)]
mod maps_tests {
    use pretty_assertions::assert_eq;
    use pyo3::intern;
    use pyo3::types::PyTuple;
    use rstest::rstest;
    use serial_test::serial;

    use super::*;
    use crate::maps::block;
    use crate::maps::factory::Factory;
    use crate::maps::model::{
        ArenaInfo as CoreArena, FactoryInfo as CoreFactory, MapInfo as CoreMap, MapSource,
    };
    use crate::maps::scan::Snapshot;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::test_prelude::{MemoryWorkshopMounts, replace_workshop_mounts};

    fn map(name: &str, tokens: Option<&str>) -> CoreMap {
        let arenas = tokens
            .into_iter()
            .filter_map(|tokens| {
                CoreArena::from_block(
                    &block::parse_blocks(&format!(r#"{{ map "{name}" type "{tokens}" }}"#)).blocks
                        [0],
                    None,
                )
            })
            .collect();
        CoreMap::assemble(name, None, arenas, Vec::new())
    }

    fn factory(id: &str, title: &str) -> CoreFactory {
        CoreFactory {
            factory: Factory {
                id: id.to_owned(),
                title: Some(title.to_owned()),
                author: None,
                description: None,
                basegt: None,
                cvars: Default::default(),
            },
            source: None,
        }
    }

    fn publish_sample() {
        let mut snapshot = Snapshot::default();
        for info in [
            map("Campgrounds", Some("ffa ca")),
            map("aerowalk", Some("duel")),
            map("bare", None),
        ] {
            snapshot.maps.insert(info.key(), info);
        }
        snapshot.factories = vec![factory("ca2", "first"), factory("CA2", "second")];
        store::publish(snapshot);
    }

    fn names(py: Python<'_>, result: &Bound<'_, PyTuple>) -> Vec<String> {
        result
            .iter()
            .map(|info| {
                info.getattr(intern!(py, "name"))
                    .and_then(|name| name.extract::<String>())
                    .expect("a name")
            })
            .collect()
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn maps_lists_every_map_sorted_by_name_and_filters_by_game_type(_pyshinqlx_setup: ()) {
        publish_sample();

        Python::attach(|py| {
            let all = pyshinqlx_maps(py, None).expect("maps");
            assert_eq!(names(py, &all), vec!["aerowalk", "bare", "Campgrounds"]);

            let ca = pyshinqlx_maps(py, Some("ca")).expect("maps");
            assert_eq!(names(py, &ca), vec!["bare", "Campgrounds"]);

            let duel = pyshinqlx_maps(py, Some("duel")).expect("maps");
            assert_eq!(names(py, &duel), vec!["aerowalk", "bare"]);
        });
    }

    fn map_from(name: &str, found_in: &str) -> CoreMap {
        let source = MapSource::from_found_in(found_in, "/nowhere");
        CoreMap::assemble(name, None, Vec::new(), vec![source])
    }

    fn publish_with_catalog() {
        let mut snapshot = Snapshot::default();
        for info in [
            map_from("campgrounds", "/srv/qlds/baseq3/pak00.pk3"),
            map_from(
                "mounted",
                "/srv/qlds/steamapps/workshop/content/282440/100/a.pk3",
            ),
        ] {
            snapshot.maps.insert(info.key(), info);
        }
        for info in [
            map_from(
                "mounted",
                "/srv/qlds/steamapps/workshop/content/282440/100/a.pk3",
            ),
            map_from(
                "cold",
                "/srv/qlds/steamapps/workshop/content/282440/200/b.pk3",
            ),
            map_from(
                "campgrounds",
                "/srv/qlds/steamapps/workshop/content/282440/300/c.pk3",
            ),
        ] {
            snapshot.catalog.insert(info.key(), info);
        }
        store::publish(snapshot);
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn catalog_maps_adds_the_maps_of_items_that_are_not_mounted(_pyshinqlx_setup: ()) {
        publish_with_catalog();

        Python::attach(|py| {
            let catalog = pyshinqlx_catalog_maps(py, None).expect("catalog");
            assert_eq!(names(py, &catalog), vec!["campgrounds", "cold", "mounted"]);

            let installed = pyshinqlx_maps(py, None).expect("maps");
            assert_eq!(names(py, &installed), vec!["campgrounds", "mounted"]);
        });
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn the_catalog_is_ready_once_a_scan_has_been_published(_pyshinqlx_setup: ()) {
        publish_with_catalog();

        assert!(pyshinqlx_catalog_ready());
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn catalog_maps_rejects_an_unknown_game_type(_pyshinqlx_setup: ()) {
        publish_with_catalog();

        Python::attach(|py| {
            assert!(pyshinqlx_catalog_maps(py, Some("nonsense")).is_err());
        });
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn catalog_maps_filters_by_game_type(_pyshinqlx_setup: ()) {
        let mut snapshot = Snapshot::default();
        for (name, tokens) in [("duels", "duel"), ("flags", "ctf")] {
            snapshot
                .catalog
                .insert(name.to_owned(), map(name, Some(tokens)));
        }
        store::publish(snapshot);

        Python::attach(|py| {
            let duel = pyshinqlx_catalog_maps(py, Some("duel")).expect("catalog");
            assert_eq!(names(py, &duel), vec!["duels"]);
        });
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn the_catalog_tells_the_items_and_whether_the_map_is_mounted_now(_pyshinqlx_setup: ()) {
        publish_with_catalog();
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&[100]));

        Python::attach(|py| {
            let read = |name: &str| {
                let info = Bound::new(py, pyshinqlx_catalog_map_info(name).expect("a map"))
                    .expect("an object");
                let ids = info
                    .getattr(intern!(py, "workshop_ids"))
                    .and_then(|ids| ids.extract::<Vec<u64>>())
                    .expect("ids");
                let mounted = info
                    .getattr(intern!(py, "mounted"))
                    .and_then(|mounted| mounted.extract::<bool>())
                    .expect("a flag");
                (ids, mounted)
            };

            assert_eq!(read("cold"), (vec![200], false));
            assert_eq!(read("mounted"), (vec![100], true));
            assert_eq!(read("Campgrounds"), (vec![300], true));
        });
        assert!(pyshinqlx_catalog_map_info("missing").is_none());
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn mounting_the_item_changes_the_answer_without_a_new_scan(_pyshinqlx_setup: ()) {
        publish_with_catalog();
        let mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&[100]));

        let mounted_now = || {
            Python::attach(|py| {
                let info = Bound::new(py, pyshinqlx_catalog_map_info("cold").expect("a map"))
                    .expect("an object");
                info.getattr(intern!(py, "mounted"))
                    .and_then(|mounted| mounted.extract::<bool>())
                    .expect("a flag")
            })
        };

        assert!(!mounted_now());
        drop(mounts);
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&[100, 200]));
        assert!(mounted_now());
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn maps_takes_a_member_of_game_types(_pyshinqlx_setup: ()) {
        publish_sample();

        Python::attach(|py| {
            let module = py.import("shinqlx").expect("the module");
            let member = module
                .getattr("GameTypes")
                .and_then(|class| class.getattr("CLAN_ARENA"))
                .expect("a member");

            let ca = module
                .getattr("maps")
                .and_then(|maps| maps.call1((member,)))
                .and_then(|result| result.cast_into::<PyTuple>().map_err(PyErr::from))
                .expect("maps");

            assert_eq!(names(py, &ca), vec!["bare", "Campgrounds"]);
        });
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn reload_maps_requests_a_scan_only_when_the_search_paths_are_known(_pyshinqlx_setup: ()) {
        loader::clear_refresh_request();
        let configured = loader::is_configured();

        let requested = pyshinqlx_reload_maps();

        assert_eq!(requested, configured);
        assert_eq!(loader::refresh_requested(), configured);
        loader::clear_refresh_request();
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn maps_refuses_an_unknown_game_type(_pyshinqlx_setup: ()) {
        publish_sample();

        Python::attach(|py| {
            let result = pyshinqlx_maps(py, Some("banana"));

            assert!(result.is_err_and(|error| error.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn map_info_finds_a_map_ignoring_case(_pyshinqlx_setup: ()) {
        publish_sample();

        Python::attach(|_py| {
            let found = pyshinqlx_map_info("CAMPGROUNDS").expect("the map is installed");
            assert_eq!(found.0.name, "Campgrounds");
            assert!(pyshinqlx_map_info("nowhere").is_none());
        });
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn factory_info_takes_the_first_factory_with_the_id_ignoring_case(_pyshinqlx_setup: ()) {
        publish_sample();

        Python::attach(|py| {
            let found = pyshinqlx_factory_info("Ca2").expect("a factory");
            assert_eq!(found.0.factory.title.as_deref(), Some("first"));
            assert!(pyshinqlx_factory_info("none").is_none());
            assert_eq!(pyshinqlx_factories(py).expect("factories").len(), 2);
        });
    }
}

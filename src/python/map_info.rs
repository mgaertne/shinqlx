//! The Python classes for what the scan of the installed maps found.
//!
//! They only hold plain Rust data, so there are no references to Python objects to take care of for the garbage
//! collector; the tuples and mappings they return are made on access.

use pyo3::pyclass_init::PyClassInitializer;
use pyo3::types::{PyDict, PyString, PyTuple};
use pyo3::{PyClass, intern};

use super::string_enums::{Factories, MapSourceKind};
use super::{GameTypes, embed};
use crate::composition;
use crate::maps::model::SourceKind;
use crate::maps::{model, store};
use crate::python::prelude::*;

/// A value as Python writes it, `None` for a missing one.
pub(super) fn repr_option<T: core::fmt::Debug>(value: Option<&T>) -> String {
    value.map_or_else(|| "None".to_owned(), |value| format!("{value:?}"))
}

fn kind_name(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::Base => MapSourceKind::Base,
        SourceKind::Home => MapSourceKind::Home,
        SourceKind::Workshop => MapSourceKind::Workshop,
    }
    .as_str()
}

/// The member of the Python enumeration `class` of the module `shinqlx` for `value`.
pub(super) fn enum_member<'py>(
    py: Python<'py>,
    class: &str,
    value: &str,
) -> PyResult<Bound<'py, PyAny>> {
    py.import(intern!(py, "shinqlx"))?
        .getattr(class)?
        .call1((value,))
}

/// The member of `class` for `value` if `known`, otherwise `value` as the plain string the file has.
fn enum_or_text<'py>(
    py: Python<'py>,
    class: &str,
    known: bool,
    value: &str,
) -> PyResult<Bound<'py, PyAny>> {
    if known {
        enum_member(py, class, value)
    } else {
        Ok(PyString::new(py, value).into_any())
    }
}

fn gametype_members<'py>(
    py: Python<'py>,
    gametypes: &[GameTypes],
) -> PyResult<Bound<'py, PyTuple>> {
    let members = gametypes
        .iter()
        .map(|gametype| enum_member(py, "GameTypes", gametype.type_short()))
        .collect::<PyResult<Vec<_>>>()?;
    PyTuple::new(py, members)
}

fn read_only_mapping<'py, 'a>(
    py: Python<'py>,
    entries: impl IntoIterator<Item = (&'a String, &'a String)>,
) -> PyResult<Bound<'py, PyAny>> {
    let dict = PyDict::new(py);
    entries
        .into_iter()
        .try_for_each(|(key, value)| dict.set_item(key, value))?;
    py.import(intern!(py, "types"))?
        .getattr(intern!(py, "MappingProxyType"))?
        .call1((dict,))
}

pub(super) fn tuple_of<'py, T: PyClass + Into<PyClassInitializer<T>>>(
    py: Python<'py>,
    items: impl IntoIterator<Item = T>,
) -> PyResult<Bound<'py, PyTuple>> {
    let items = items
        .into_iter()
        .map(|item| Bound::new(py, item))
        .collect::<PyResult<Vec<_>>>()?;
    PyTuple::new(py, items)
}

/// The archive or directory that a file of the map information comes from.
#[pyclass(module = "_shinqlx", name = "MapSource", frozen, eq)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MapSource {
    pub(crate) kind: String,
    pub(crate) pk3_path: String,
    pub(crate) workshop_id: Option<u64>,
    pub(crate) has_aas: bool,
    pub(crate) has_levelshot: bool,
    pub(crate) has_preview: bool,
}

#[pymethods]
impl MapSource {
    /// Where it lies: the base game, the home directory or a workshop item.
    #[getter]
    fn kind<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        enum_member(py, "MapSourceKind", &self.kind)
    }

    /// The archive, e.g. `"pak00.pk3"`, or the directory, e.g. `"baseq3"`.
    #[getter]
    fn pk3_path(&self) -> &str {
        &self.pk3_path
    }

    /// The id of the workshop item, if the file comes from one.
    #[getter]
    fn workshop_id(&self) -> Option<u64> {
        self.workshop_id
    }

    /// Whether the bot file of the map, as the game uses it, comes from here.
    #[getter]
    fn has_aas(&self) -> bool {
        self.has_aas
    }

    /// Whether the levelshot picture of the map comes from here.
    #[getter]
    fn has_levelshot(&self) -> bool {
        self.has_levelshot
    }

    /// Whether the picture for the map-end vote comes from here.
    #[getter]
    fn has_preview(&self) -> bool {
        self.has_preview
    }

    fn __repr__(&self) -> String {
        format!(
            "MapSource(kind={:?}, pk3_path={:?}, workshop_id={})",
            self.kind,
            self.pk3_path,
            repr_option(self.workshop_id.as_ref())
        )
    }
}

impl From<&model::MapSource> for MapSource {
    fn from(source: &model::MapSource) -> Self {
        Self {
            kind: kind_name(source.kind).to_owned(),
            pk3_path: source.workshop_id.map_or_else(
                || source.file_name.clone(),
                |id| format!("{id}/{}", source.file_name),
            ),
            has_aas: source.has_aas,
            has_levelshot: source.has_levelshot,
            has_preview: source.has_preview,
            workshop_id: source.workshop_id,
        }
    }
}

/// One arena block of a map, as a `.arena` file or `arenas.txt` has it.
#[pyclass(module = "_shinqlx", name = "ArenaInfo", frozen, eq)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ArenaInfo(pub(crate) model::ArenaInfo);

#[pymethods]
impl ArenaInfo {
    /// The short name of the map the block is for.
    #[getter]
    fn map(&self) -> &str {
        &self.0.map
    }

    /// The long name of the block, if it has one.
    #[getter]
    fn longname(&self) -> Option<&str> {
        self.0.longname.as_deref()
    }

    /// The author of the block, if it has one.
    #[getter]
    fn author(&self) -> Option<&str> {
        self.0.author.as_deref()
    }

    /// The second author line of the block, if it has one.
    #[getter]
    fn author2(&self) -> Option<&str> {
        self.0.author2.as_deref()
    }

    /// The game types the block names that the game understands, without repeats.
    #[getter]
    fn gametypes<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        gametype_members(py, &self.0.gametypes)
    }

    /// All tokens of the `type` value as written.
    #[getter]
    fn type_tokens<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        PyTuple::new(py, &self.0.type_tokens)
    }

    /// The frag limit of the block, if it has one.
    #[getter]
    fn fraglimit(&self) -> Option<i32> {
        self.0.fraglimit
    }

    /// The time limit of the block, if it has one.
    #[getter]
    fn timelimit(&self) -> Option<i32> {
        self.0.timelimit
    }

    /// The capture limit of the block, if it has one.
    #[getter]
    fn capturelimit(&self) -> Option<i32> {
        self.0.capturelimit
    }

    /// Every key of the block as written, as a read-only mapping.
    #[getter]
    fn raw<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        read_only_mapping(py, &self.0.raw)
    }

    /// The file the block comes from, if known.
    #[getter]
    fn source(&self) -> Option<MapSource> {
        self.0.source.as_ref().map(MapSource::from)
    }

    fn __repr__(&self) -> String {
        format!(
            "ArenaInfo(map={:?}, longname={})",
            self.0.map,
            repr_option(self.0.longname.as_ref())
        )
    }
}

/// A workshop item of the Steam workshop, known by its id, whether it is mounted or only on the disk.
#[pyclass(module = "_shinqlx", name = "WorkshopItem", frozen, eq, hash)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct WorkshopItem(pub(crate) u64);

#[pymethods]
impl WorkshopItem {
    #[new]
    #[pyo3(signature = (item_id), text_signature = "(item_id)")]
    fn py_new(item_id: u64) -> Self {
        Self(item_id)
    }

    /// The id of the item.
    #[getter]
    fn id(&self) -> u64 {
        self.0
    }

    /// Whether the engine has the item mounted now.
    #[getter]
    fn mounted(&self) -> bool {
        composition::workshop_mounts().mounted().contains(&self.0)
    }

    /// The maps of the catalog that the item brings, sorted by name; empty if the item has none or the first scan has
    /// not finished.
    #[getter]
    fn maps<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        let id = self.0;
        let maps =
            store::current().map_or_else(Vec::new, |snapshot| snapshot.catalog_maps_of_item(id));
        tuple_of(py, maps.into_iter().map(MapInfo))
    }

    /// Mounts the item, see :func:`mount_workshop_item`.
    fn mount(&self, py: Python<'_>) -> bool {
        py.detach(|| embed::mount_workshop_item(self.0))
    }

    /// Takes the item out of the table of mounted items, see :func:`unmount_workshop_item`.
    fn unmount(&self) -> bool {
        composition::workshop_mounts().unmount(self.0)
    }

    fn __repr__(&self) -> String {
        format!("WorkshopItem({})", self.0)
    }
}

/// Everything known about an installed map.
#[pyclass(module = "_shinqlx", name = "MapInfo", frozen, eq)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MapInfo(pub(crate) model::MapInfo);

#[pymethods]
impl MapInfo {
    /// The name as the archive spells it.
    #[getter]
    fn name(&self) -> &str {
        &self.0.name
    }

    /// The long name, e.g. `"Campgrounds"`; the name of the map if no file has one.
    #[getter]
    fn longname(&self) -> &str {
        &self.0.longname
    }

    /// The author of the map, if a file names one.
    #[getter]
    fn author(&self) -> Option<&str> {
        self.0.author.as_deref()
    }

    /// The second author line of the map, if a file has one.
    #[getter]
    fn author2(&self) -> Option<&str> {
        self.0.author2.as_deref()
    }

    /// The game types the map runs in: those of the first arena block, every game type for a map without one.
    #[getter]
    fn gametypes<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        gametype_members(py, self.0.gametypes())
    }

    /// The `type` tokens of the first arena block as written, including the ones the game ignores.
    #[getter]
    fn type_tokens<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        PyTuple::new(py, self.0.type_tokens())
    }

    /// All arena blocks of the map, the most important first.
    #[getter]
    fn arenas<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        tuple_of(py, self.0.arenas.iter().cloned().map(ArenaInfo))
    }

    /// The archives that contain the BSP of the map, the most important first.
    #[getter]
    fn sources<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        tuple_of(py, self.0.sources.iter().map(MapSource::from))
    }

    /// The ids of the workshop items that bring the map, the most important first; empty for a base game map.
    #[getter]
    fn workshop_ids(&self) -> Vec<u64> {
        self.0.workshop_ids()
    }

    /// The workshop items that bring the map, the most important first; empty for a base game map.
    #[getter]
    fn items<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        tuple_of(py, self.0.workshop_ids().into_iter().map(WorkshopItem))
    }

    /// Whether the engine can load the map now.
    #[getter]
    fn mounted(&self) -> bool {
        self.0.is_mounted(&composition::workshop_mounts().mounted())
    }

    /// Makes the map loadable by mounting the first of its items that can be mounted.
    fn mount(&self, py: Python<'_>) -> bool {
        py.detach(|| embed::mount_map(&self.0))
    }

    /// Whether a levelshot picture exists for the map.
    #[getter]
    fn has_levelshot(&self) -> bool {
        self.0.has_levelshot
    }

    /// Whether a picture for the map-end vote exists for the map.
    #[getter]
    fn has_preview(&self) -> bool {
        self.0.has_preview
    }

    /// Whether the bot file `maps/<name>.aas` exists, without which the map has no bot support.
    #[getter]
    fn has_aas(&self) -> bool {
        self.0.has_aas
    }

    fn __repr__(&self) -> String {
        format!(
            "MapInfo(name={:?}, longname={:?})",
            self.0.name, self.0.longname
        )
    }
}

/// A factory of a `.factories` file: a game type with changed settings.
#[pyclass(module = "_shinqlx", name = "FactoryInfo", frozen, eq)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FactoryInfo(pub(crate) model::FactoryInfo);

#[pymethods]
impl FactoryInfo {
    /// The id that `map <name> <id>` takes.
    #[getter]
    fn id<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let id = self.0.factory.id.as_str();
        let known = Factories::MEMBERS.iter().any(|(_, value)| *value == id);
        enum_or_text(py, "Factories", known, id)
    }

    /// The title of the factory, if it has one.
    #[getter]
    fn title(&self) -> Option<&str> {
        self.0.factory.title.as_deref()
    }

    /// The author of the factory, if it has one.
    #[getter]
    fn author(&self) -> Option<&str> {
        self.0.factory.author.as_deref()
    }

    /// The description of the factory, if it has one.
    #[getter]
    fn description(&self) -> Option<&str> {
        self.0.factory.description.as_deref()
    }

    /// The game type the factory is based on.
    #[getter]
    fn basegt<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.0
            .factory
            .basegt
            .as_deref()
            .map(|basegt| {
                let known = GameTypes::ALL
                    .iter()
                    .any(|gametype| gametype.type_short() == basegt);
                enum_or_text(py, "GameTypes", known, basegt)
            })
            .transpose()
    }

    /// The cvars the factory sets, as a read-only mapping.
    #[getter]
    fn cvars<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        read_only_mapping(py, &self.0.factory.cvars)
    }

    /// The file the factory comes from, if known.
    #[getter]
    fn source(&self) -> Option<MapSource> {
        self.0.source.as_ref().map(MapSource::from)
    }

    fn __repr__(&self) -> String {
        format!(
            "FactoryInfo(id={:?}, title={})",
            self.0.factory.id,
            repr_option(self.0.factory.title.as_ref())
        )
    }
}

#[cfg(test)]
mod map_info_tests {
    use pretty_assertions::assert_eq;
    use pyo3::intern;
    use pyo3::types::PyTuple;
    use rstest::rstest;
    use serial_test::serial;

    use super::*;
    use crate::maps::block;
    use crate::maps::factory::Factory;
    use crate::maps::model::{ArenaInfo as CoreArena, MapInfo as CoreMap, WorldSpawn};
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::test_prelude::{
        MemoryConsole, MemoryWorkshopMounts, replace_console, replace_workshop_mounts,
    };

    fn source() -> model::MapSource {
        model::MapSource {
            kind: SourceKind::Workshop,
            file_name: "map-x.pk3".to_owned(),
            has_aas: true,
            has_levelshot: false,
            has_preview: false,
            workshop_id: Some(42),
        }
    }

    fn map_info() -> MapInfo {
        let arena = CoreArena::from_block(
            &block::parse_blocks(
                r#"{ map x longname "X Arena" type "ca ffa" fraglimit 30 bots "a b" }"#,
            )
            .blocks[0],
            Some(source()),
        )
        .expect("a block with a map");
        MapInfo(CoreMap::assemble(
            "X",
            Some(WorldSpawn {
                message: Some("^1X".to_owned()),
                author: None,
                author2: None,
            }),
            vec![arena],
            vec![source()],
        ))
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn every_getter_reports_what_the_core_holds(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let map = Bound::new(py, map_info()).expect("could not create the map info");
            let text = |object: &Bound<'_, PyAny>, name: &str| {
                object
                    .getattr(name)
                    .and_then(|value| value.extract::<Option<String>>())
                    .expect(name)
            };
            let flag = |object: &Bound<'_, PyAny>, name: &str| {
                object
                    .getattr(name)
                    .and_then(|value| value.extract::<bool>())
                    .expect(name)
            };

            assert_eq!(text(&map, "name").as_deref(), Some("X"));
            assert_eq!(text(&map, "author"), None);
            assert_eq!(text(&map, "author2"), None);
            assert!(!flag(&map, "has_levelshot"));
            assert!(!flag(&map, "has_preview"));
            assert!(!flag(&map, "has_aas"));
            assert_eq!(
                map.getattr("type_tokens")
                    .and_then(|tokens| tokens.extract::<Vec<String>>())
                    .expect("type_tokens"),
                vec!["ca", "ffa"]
            );

            let arena = map
                .getattr("arenas")
                .and_then(|arenas| arenas.get_item(0))
                .expect("an arena");
            assert_eq!(text(&arena, "map").as_deref(), Some("x"));
            assert_eq!(text(&arena, "longname").as_deref(), Some("X Arena"));
            assert_eq!(text(&arena, "author"), None);
            assert_eq!(text(&arena, "author2"), None);
            assert_eq!(
                arena
                    .getattr("fraglimit")
                    .and_then(|value| value.extract::<Option<i32>>())
                    .expect("fraglimit"),
                Some(30)
            );
            assert_eq!(
                arena
                    .getattr("timelimit")
                    .and_then(|value| value.extract::<Option<i32>>())
                    .expect("timelimit"),
                None
            );
            assert_eq!(
                arena
                    .getattr("capturelimit")
                    .and_then(|value| value.extract::<Option<i32>>())
                    .expect("capturelimit"),
                None
            );
            assert_eq!(
                arena
                    .getattr("raw")
                    .and_then(|raw| raw.get_item("bots"))
                    .and_then(|value| value.extract::<String>())
                    .expect("raw"),
                "a b"
            );
            assert!(
                arena
                    .getattr("type_tokens")
                    .and_then(|tokens| tokens.extract::<Vec<String>>())
                    .is_ok_and(|tokens| tokens == ["ca", "ffa"])
            );

            let arena_source = arena.getattr("source").expect("source");
            assert_eq!(
                text(&arena_source, "pk3_path").as_deref(),
                Some("42/map-x.pk3")
            );
            assert!(flag(&arena_source, "has_aas"));
            assert!(!flag(&arena_source, "has_levelshot"));
            assert!(!flag(&arena_source, "has_preview"));
            assert_eq!(
                arena_source
                    .getattr("workshop_id")
                    .and_then(|id| id.extract::<Option<u64>>())
                    .expect("workshop_id"),
                Some(42)
            );
            assert!(
                arena_source
                    .getattr("kind")
                    .and_then(|kind| kind.extract::<String>())
                    .is_ok_and(|kind| kind == "workshop")
            );

            let factory = Bound::new(
                py,
                FactoryInfo(model::FactoryInfo {
                    factory: Factory {
                        id: "ca".to_owned(),
                        title: Some("Clan Arena".to_owned()),
                        author: Some("a".to_owned()),
                        description: Some("d".to_owned()),
                        basegt: None,
                        cvars: Default::default(),
                    },
                    source: Some(source()),
                }),
            )
            .expect("could not create the factory info");
            assert_eq!(text(&factory, "title").as_deref(), Some("Clan Arena"));
            assert_eq!(text(&factory, "author").as_deref(), Some("a"));
            assert_eq!(text(&factory, "description").as_deref(), Some("d"));
            assert_eq!(text(&factory, "basegt"), None);
            assert_eq!(
                text(&factory.getattr("source").expect("source"), "pk3_path").as_deref(),
                Some("42/map-x.pk3")
            );
            assert!(format!("{:?}", factory.repr().expect("repr")).contains("FactoryInfo"));
            assert!(format!("{:?}", map.repr().expect("repr")).contains("MapInfo"));
            assert!(format!("{:?}", arena.repr().expect("repr")).contains("ArenaInfo"));
        });
    }

    #[test]
    fn source_reports_the_kind_as_the_string_of_a_member() {
        let source = MapSource::from(&source());

        assert_eq!(source.kind, "workshop");
        assert_eq!(source.workshop_id, Some(42));
        assert_eq!(
            source.__repr__(),
            r#"MapSource(kind="workshop", pk3_path="42/map-x.pk3", workshop_id=42)"#
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn map_info_returns_tuples_and_read_only_mappings(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let map = Bound::new(py, map_info()).expect("could not create the map info");

            let gametypes = map.getattr(intern!(py, "gametypes")).expect("gametypes");
            assert!(gametypes.cast::<PyTuple>().is_ok());
            assert_eq!(
                gametypes.extract::<Vec<String>>().expect("strings"),
                vec!["ca".to_owned(), "ffa".to_owned()]
            );
            let game_types_class = py
                .import("shinqlx")
                .and_then(|module| module.getattr("GameTypes"))
                .expect("GameTypes");
            assert!(gametypes.try_iter().expect("iterable").all(|member| {
                member
                    .and_then(|member| member.is_instance(&game_types_class))
                    .expect("isinstance")
            }));
            assert_eq!(
                map.getattr("longname")
                    .and_then(|v| v.extract::<String>())
                    .expect("longname"),
                "^1X"
            );

            let arena = map
                .getattr(intern!(py, "arenas"))
                .and_then(|arenas| arenas.get_item(0))
                .expect("an arena");
            let raw = arena.getattr(intern!(py, "raw")).expect("raw");
            assert_eq!(
                raw.get_item("bots")
                    .and_then(|v| v.extract::<String>())
                    .expect("bots"),
                "a b"
            );
            assert!(raw.set_item("x", "y").is_err());
            assert_eq!(
                arena
                    .getattr("fraglimit")
                    .and_then(|v| v.extract::<i32>())
                    .expect("fraglimit"),
                30
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn factory_info_keeps_the_cvars_read_only(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let factory = Bound::new(
                py,
                FactoryInfo(model::FactoryInfo {
                    factory: Factory {
                        id: "ca2".to_owned(),
                        title: Some("CA 2".to_owned()),
                        author: None,
                        description: None,
                        basegt: Some("ca".to_owned()),
                        cvars: [("g_roundlimit".to_owned(), "5".to_owned())].into(),
                    },
                    source: None,
                }),
            )
            .expect("could not create the factory info");

            let cvars = factory.getattr(intern!(py, "cvars")).expect("cvars");
            assert_eq!(
                cvars
                    .get_item("g_roundlimit")
                    .and_then(|v| v.extract::<String>())
                    .expect("a value"),
                "5"
            );
            assert!(cvars.set_item("a", "b").is_err());
            assert!(factory.setattr("id", "x").is_err());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn factory_ids_of_the_base_game_are_members_of_factories(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let info = |id: &str, basegt: &str| {
                Bound::new(
                    py,
                    FactoryInfo(model::FactoryInfo {
                        factory: Factory {
                            id: id.to_owned(),
                            title: None,
                            author: None,
                            description: None,
                            basegt: Some(basegt.to_owned()),
                            cvars: Default::default(),
                        },
                        source: None,
                    }),
                )
                .expect("could not create the factory info")
            };
            let module = py.import("shinqlx").expect("the module");
            let is_member = |value: Bound<'_, PyAny>, class: &str| {
                let class = module.getattr(class).expect("the class");
                value.is_instance(&class).expect("isinstance")
            };

            let ca = info("ca", "ca");
            assert!(is_member(ca.getattr("id").expect("id"), "Factories"));
            assert!(is_member(
                ca.getattr("basegt").expect("basegt"),
                "GameTypes"
            ));

            let own = info("my_ca", "my_gametype");
            let own_id = own.getattr("id").expect("id");
            assert!(!is_member(own_id.clone(), "Factories"));
            assert_eq!(own_id.extract::<String>().expect("a string"), "my_ca");
            let own_base = own.getattr("basegt").expect("basegt");
            assert!(!is_member(own_base, "GameTypes"));
        });
    }

    fn publish_catalog_with_items() {
        use crate::maps::scan::Snapshot;

        let from = |name: &str, item: u64| {
            let path = format!("/srv/qlds/steamapps/workshop/content/282440/{item}/map.pk3");
            CoreMap::assemble(
                name,
                None,
                Vec::new(),
                vec![model::MapSource::from_found_in(&path, "/nowhere")],
            )
        };
        let mut snapshot = Snapshot::default();
        for info in [
            from("coldone", 200),
            from("coldtwo", 200),
            from("other", 300),
        ] {
            snapshot.catalog.insert(info.key(), info);
        }
        store::publish(snapshot);
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn a_workshop_item_tells_its_id_whether_it_is_mounted_and_its_maps(_pyshinqlx_setup: ()) {
        publish_catalog_with_items();
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&[100]));
        let item = WorkshopItem(200);

        assert_eq!(item.id(), 200);
        assert!(!item.mounted());
        Python::attach(|py| {
            let maps = item.maps(py).expect("maps");
            let names = maps
                .iter()
                .map(|map| {
                    map.getattr(intern!(py, "name"))
                        .and_then(|name| name.extract::<String>())
                        .expect("a name")
                })
                .collect::<Vec<_>>();
            assert_eq!(names, ["coldone", "coldtwo"]);
        });

        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&[100, 200]));
        assert!(item.mounted());
    }

    #[test]
    fn workshop_items_with_the_same_id_are_equal_and_have_a_readable_repr() {
        assert_eq!(WorkshopItem(7), WorkshopItem(7));
        assert_ne!(WorkshopItem(7), WorkshopItem(8));
        assert_eq!(WorkshopItem(7).__repr__(), "WorkshopItem(7)");
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn a_workshop_item_is_created_from_python_with_its_id(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let item = py.get_type::<WorkshopItem>().call1((7,)).expect("an item");

            assert_eq!(item.cast::<WorkshopItem>().expect("an item").get().0, 7);
        });
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn mounting_an_item_that_is_mounted_runs_no_command_and_succeeds(_pyshinqlx_setup: ()) {
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&[7]));
        let _console = replace_console(MemoryConsole::default());

        assert!(Python::attach(|py| WorkshopItem(7).mount(py)));
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn unmounting_an_item_takes_it_out_of_the_table(_pyshinqlx_setup: ()) {
        let mounts = MemoryWorkshopMounts::with_items(&[7, 8]);
        let _mounts = replace_workshop_mounts(mounts);

        assert!(WorkshopItem(7).unmount());
        assert!(!WorkshopItem(7).mounted());
        assert!(!WorkshopItem(7).unmount());
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn a_map_names_its_items_and_mounts_the_first_that_the_engine_gets(_pyshinqlx_setup: ()) {
        publish_catalog_with_items();
        let info = store::current()
            .expect("a snapshot")
            .catalog_maps()
            .remove("coldone")
            .map(MapInfo)
            .expect("the map");

        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&[100]));
        let console = MemoryConsole::default().expecting("steam_downloadugc 200", 1);
        let _console = replace_console(console);
        Python::attach(|py| {
            let items = info.items(py).expect("items");
            assert_eq!(items.len(), 1);
            let first = items.get_item(0).expect("an item");
            assert_eq!(
                *first.cast::<WorkshopItem>().expect("a WorkshopItem").get(),
                WorkshopItem(200)
            );
            assert!(!info.mount(py));
        });

        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&[100, 200]));
        let _console = replace_console(MemoryConsole::default());
        assert!(info.mounted());
        assert!(Python::attach(|py| info.mount(py)));
    }

    #[rstest]
    #[case(SourceKind::Base, MapSourceKind::Base)]
    #[case(SourceKind::Home, MapSourceKind::Home)]
    #[case(SourceKind::Workshop, MapSourceKind::Workshop)]
    fn every_source_kind_has_the_name_of_its_member(
        #[case] kind: SourceKind,
        #[case] member: MapSourceKind,
    ) {
        assert_eq!(kind_name(kind), member.as_str());
    }

    #[rstest]
    #[serial]
    #[cfg_attr(miri, ignore)]
    fn the_classes_of_the_maps_are_usable_from_python(_pyshinqlx_setup: ()) {
        publish_catalog_with_items();
        let _mounts = replace_workshop_mounts(MemoryWorkshopMounts::with_items(&[200]));
        let _console =
            replace_console(MemoryConsole::default().expecting("steam_downloadugc 42", 1));

        Python::attach(|py| {
            let globals = PyDict::new(py);
            globals
                .set_item("item", Bound::new(py, WorkshopItem(200)).expect("an item"))
                .expect("set");
            globals
                .set_item("map", Bound::new(py, map_info()).expect("a map"))
                .expect("set");
            py.run(
                c"
assert item.id == 200
assert item.mounted
assert [found.name for found in item.maps] == ['coldone', 'coldtwo']
assert item == item
assert hash(item) == hash(item)
assert repr(item) == 'WorkshopItem(200)'
assert item.unmount()
assert not item.unmount()
assert not item.mounted

(arena,) = map.arenas
assert [str(gametype) for gametype in arena.gametypes] == [str(gametype) for gametype in map.gametypes]
assert arena.source.workshop_id == 42
assert repr(arena.source).startswith('MapSource(')
(source,) = map.sources
assert source.pk3_path == '42/map-x.pk3'
assert map.workshop_ids == [42]
assert [item.id for item in map.items] == [42]
assert not map.mounted
assert not map.mount()
assert (map.has_levelshot, map.has_preview, map.has_aas) == (False, False, False)
assert repr(arena).startswith('ArenaInfo(')
assert repr(map).startswith('MapInfo(')
",
                Some(&globals),
                None,
            )
            .expect("passes");
        });
    }
}

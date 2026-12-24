use crate::composition;
use crate::python::prelude::*;

/// Prints all items and entity numbers to the server console.
#[pyfunction]
#[pyo3(name = "dev_print_items")]
pub(crate) fn pyshinqlx_dev_print_items(py: Python<'_>) -> PyResult<()> {
    py.detach(|| {
        let entities = composition::entities();
        let formatted_items: Vec<String> = (0..entities.limit())
            .filter_map(|i| entities.entity(i as i32))
            .filter(|entity| entity.in_use && entity.is_item())
            .map(|entity| format!("{} {}", entity.id, entity.classname))
            .collect();
        let mut str_length = 0;
        let printed_items = formatted_items
            .iter()
            .take_while(|&item| {
                str_length += item.len();
                str_length < 1024
            })
            .map(String::as_str)
            .collect::<Vec<_>>();

        let console = composition::console();
        if printed_items.is_empty() {
            console.broadcast("print \"No items found in the map\n\"")?;
            return Ok(());
        }
        console.broadcast(&format!("print \"{}\n\"", printed_items.join("\n")))?;

        if formatted_items.len() > printed_items.len() {
            console.broadcast("print \"Check server console for other items\n\"\n")?;
            for item in formatted_items.iter().skip(printed_items.len()) {
                console.print(item)?;
            }
        }

        Ok(())
    })
}

#[cfg(test)]
mod dev_print_items_tests {
    use pretty_assertions::assert_eq;
    use pyo3::exceptions::PyEnvironmentError;
    use rstest::rstest;

    use crate::domain::entities::ENTITY_TYPE_ITEM;
    use crate::python::embed::pyshinqlx_dev_print_items;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dev_print_items_with_no_main_engine(_pyshinqlx_setup: ()) {
        let _entities = replace_entities(MemoryEntities::default().with_entity(
            2,
            "item_armor_body",
            ENTITY_TYPE_ITEM,
            [0.0; 3],
            true,
        ));

        Python::attach(|py| {
            let result = pyshinqlx_dev_print_items(py);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[case(ENTITY_TYPE_ITEM, false)]
    #[case(0, true)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dev_print_items_ignores_unused_entities_and_non_items(
        _pyshinqlx_setup: (),
        #[case] entity_type: i32,
        #[case] in_use: bool,
    ) {
        let _entities = replace_entities(MemoryEntities::default().with_entity(
            2,
            "item_armor_body",
            entity_type,
            [0.0; 3],
            in_use,
        ));
        let console = MemoryConsole::default();
        let _console = replace_console(console.clone());

        let result = Python::attach(pyshinqlx_dev_print_items);

        assert!(result.is_ok());
        assert_eq!(
            console.broadcasts(),
            ["print \"No items found in the map\n\""]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dev_print_items_prints_single_item(_pyshinqlx_setup: ()) {
        let _entities = replace_entities(MemoryEntities::default().with_entity(
            2,
            "super important entity",
            ENTITY_TYPE_ITEM,
            [0.0; 3],
            true,
        ));
        let console = MemoryConsole::default();
        let _console = replace_console(console.clone());

        let result = Python::attach(pyshinqlx_dev_print_items);

        assert!(result.is_ok());
        assert_eq!(
            console.broadcasts(),
            ["print \"2 super important entity\n\""]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn dev_print_items_with_too_many_items_notifies_players_and_prints_remaining_items(
        _pyshinqlx_setup: (),
    ) {
        let entities = (0..200).fold(MemoryEntities::default(), |entities, id| {
            entities.with_entity(
                id,
                format!("super important entity {id}"),
                ENTITY_TYPE_ITEM,
                [0.0; 3],
                true,
            )
        });
        let _entities = replace_entities(entities);
        let console = MemoryConsole::default();
        let _console = replace_console(console.clone());

        let result = Python::attach(pyshinqlx_dev_print_items);

        assert!(result.is_ok());
        let broadcasts = console.broadcasts();
        assert_eq!(broadcasts.len(), 2);
        assert!(
            broadcasts[0]
                .starts_with("print \"0 super important entity 0\n1 super important entity 1\n")
        );
        assert_eq!(
            broadcasts[1],
            "print \"Check server console for other items\n\"\n"
        );
        assert!(!console.printed().is_empty());
    }
}

//! The maps of the server as the plugins see them.

const FIELD: char = '\t';
const ITEM: char = '\u{1f}';

/// A map that the server can vote for: an installed map, or one of a workshop item that is not
/// mounted yet.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct MapEntry {
    /// The name of the map as the archive spells it.
    pub name: String,
    /// The long name of the map; the short name if the map has no other.
    pub long_name: String,
    /// The long names of the arenas of the map, which can differ from the one of the map.
    pub arena_names: Vec<String>,
}

impl MapEntry {
    /// The map with a name and a long name.
    #[must_use]
    pub fn new(name: impl Into<String>, long_name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            long_name: long_name.into(),
            arena_names: Vec::new(),
        }
    }

    /// The map with the long name of one more of its arenas.
    #[must_use]
    pub fn with_arena_name(mut self, long_name: impl Into<String>) -> Self {
        self.arena_names.push(long_name.into());
        self
    }

    /// All long names of the map: its own, then those of the arenas.
    pub fn long_names(&self) -> impl Iterator<Item = &str> {
        core::iter::once(self.long_name.as_str()).chain(self.arena_names.iter().map(String::as_str))
    }
}

fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

pub(crate) fn encode_maps(maps: &[MapEntry]) -> String {
    maps.iter()
        .map(|map| {
            let arenas = map
                .arena_names
                .iter()
                .map(|name| clean(name))
                .collect::<Vec<_>>()
                .join(&ITEM.to_string());
            format!(
                "{}{FIELD}{}{FIELD}{arenas}",
                clean(&map.name),
                clean(&map.long_name)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn decode_maps(text: &str) -> Vec<MapEntry> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, FIELD);
            let name = fields.next()?;
            let long_name = fields.next()?;
            let arena_names = fields
                .next()?
                .split(ITEM)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect();
            Some(MapEntry {
                name: name.to_owned(),
                long_name: long_name.to_owned(),
                arena_names,
            })
        })
        .collect()
}

pub(crate) fn encode_names(names: &[String]) -> String {
    names
        .iter()
        .map(|name| clean(name))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn decode_names(text: &str) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

#[cfg(test)]
mod maps_tests {
    use pretty_assertions::assert_eq;

    use super::{MapEntry, decode_maps, decode_names, encode_maps, encode_names};

    #[test]
    fn maps_survive_the_text_with_their_arena_names() {
        let maps = vec![
            MapEntry::new("ra3map1", "Rocket Arena: Map 1"),
            MapEntry::new("duel", "Duel")
                .with_arena_name("Duel North")
                .with_arena_name("Duel South"),
        ];

        assert_eq!(decode_maps(&encode_maps(&maps)), maps);
    }

    #[test]
    fn control_characters_in_a_name_become_blanks() {
        let maps = vec![MapEntry::new("odd", "Two\tparts\nof it").with_arena_name("A\u{1f}B")];

        assert_eq!(
            decode_maps(&encode_maps(&maps)),
            [MapEntry::new("odd", "Two parts of it").with_arena_name("A B")]
        );
    }

    #[test]
    fn a_line_without_all_fields_is_skipped() {
        assert_eq!(
            decode_maps("only a name\nok\tOk\t"),
            [MapEntry::new("ok", "Ok")]
        );
        assert_eq!(decode_maps(""), Vec::new());
    }

    #[test]
    fn the_long_names_start_with_the_own_one() {
        let map = MapEntry::new("a", "A").with_arena_name("B");

        assert_eq!(map.long_names().collect::<Vec<_>>(), ["A", "B"]);
    }

    #[test]
    fn names_survive_the_text() {
        let names = vec!["ca".to_owned(), "duel".to_owned()];

        assert_eq!(decode_names(&encode_names(&names)), names);
        assert_eq!(decode_names(""), Vec::<String>::new());
    }
}

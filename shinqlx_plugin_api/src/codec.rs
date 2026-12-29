//! The text that lists and records cross the ABI as: a line for each record, the fields of a record
//! separated by tabs and the items of a field by unit separators.

pub(crate) const FIELD: char = '\t';
pub(crate) const ITEM: char = '\u{1f}';

/// The text with every control character turned into a blank, so that it cannot break the lines and
/// fields around it.
pub(crate) fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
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
mod codec_tests {
    use pretty_assertions::assert_eq;

    use super::{clean, decode_names, encode_names};

    #[test]
    fn control_characters_become_blanks() {
        assert_eq!(clean("a\tb\nc\u{1f}d"), "a b c d");
        assert_eq!(clean("plain ^1text"), "plain ^1text");
    }

    #[test]
    fn names_survive_the_text() {
        let names = vec!["essentials".to_owned(), "ban".to_owned()];

        assert_eq!(decode_names(&encode_names(&names)), names);
        assert_eq!(decode_names(""), Vec::<String>::new());
    }

    #[test]
    fn a_line_break_in_a_name_does_not_split_it() {
        let names = vec!["two\nlines".to_owned(), "next".to_owned()];

        assert_eq!(decode_names(&encode_names(&names)), ["two lines", "next"]);
    }
}

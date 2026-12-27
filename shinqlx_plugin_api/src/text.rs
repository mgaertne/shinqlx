//! Helpers for the texts of Quake Live: names and tags with color codes.

/// Removes the color tags: a caret and a digit from 0 to 7.
#[must_use]
pub fn clean_text(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(caret) = rest.find('^') {
        let (before, tagged) = rest.split_at(caret);
        clean.push_str(before);
        if tagged
            .as_bytes()
            .get(1)
            .is_some_and(|digit| (b'0'..=b'7').contains(digit))
        {
            rest = &tagged[2..];
        } else {
            clean.push('^');
            rest = &tagged[1..];
        }
    }
    clean.push_str(rest);
    clean
}

/// Keeps only the last color code of a run of color codes: `^1^2ab` becomes `^2ab`.
///
/// A color code is a caret and any character but a line break.
#[must_use]
pub fn without_excessive_colors(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        if character != '^' || chars.peek().is_none_or(|next| *next == '\n') {
            result.push(character);
            continue;
        }

        let mut last = ('^', chars.next().unwrap_or_default());
        loop {
            let mut lookahead = chars.clone();
            match (lookahead.next(), lookahead.next()) {
                (Some('^'), Some(code)) if code != '\n' => {
                    last = ('^', code);
                    chars = lookahead;
                }
                _ => break,
            }
        }
        result.push(last.0);
        result.push(last.1);
    }
    result
}

#[cfg(test)]
mod text_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{clean_text, without_excessive_colors};

    #[rstest]
    #[case("", "")]
    #[case("plain", "plain")]
    #[case("^1Anna^7", "Anna")]
    #[case("^8Anna^", "^8Anna^")]
    #[case("a^^1b", "a^b")]
    fn the_color_tags_are_removed(#[case] text: &str, #[case] expected: &str) {
        assert_eq!(clean_text(text), expected);
    }

    #[rstest]
    #[case("", "")]
    #[case("plain", "plain")]
    #[case("^1ab", "^1ab")]
    #[case("^1^2ab", "^2ab")]
    #[case("^1A^2^3da", "^1A^3da")]
    #[case("^1^2^3", "^3")]
    #[case("^1^2^3ab^4^5cd", "^3ab^5cd")]
    #[case("ab^", "ab^")]
    #[case("^1^", "^1^")]
    #[case("^1^\nab", "^1^\nab")]
    #[case("^^1a", "^^1a")]
    fn only_the_last_color_of_a_run_stays(#[case] text: &str, #[case] expected: &str) {
        assert_eq!(without_excessive_colors(text), expected);
    }
}

//! The rows of `status`, whose names the server fills up to their column without regard to color codes.

use crate::quake_colors::split_ql_colors;

const NAME_COLUMN: usize = 16;
/// The server puts this behind every name.
const AFTER_NAME: &str = "^7";

fn is_number(field: &str) -> bool {
    field.parse::<i32>().is_ok()
}

fn is_ping(field: &str) -> bool {
    is_number(field) || field == "CNCT" || field == "ZMBI"
}

/// Where the name begins, behind the number of the client, its score and its ping.
fn name_start(line: &str) -> Option<usize> {
    let behind = [is_number, is_number, is_ping]
        .into_iter()
        .try_fold(line, |rest, expected| {
            let (field, behind) = rest.trim_start_matches(' ').split_once(' ')?;
            expected(field).then_some(behind)
        })?;
    Some(line.len() - behind.len())
}

fn filling(width: usize) -> String {
    " ".repeat(NAME_COLUMN.saturating_sub(width).max(1))
}

fn realigned(line: &str) -> Option<String> {
    let (before, behind) = line.split_at(name_start(line)?);
    let (name, columns) = behind.rsplit_once(AFTER_NAME)?;
    let columns = columns.strip_prefix(&filling(name.len()))?;
    let visible = split_ql_colors(name)
        .iter()
        .map(|(_, text)| text.chars().count())
        .sum();
    let filled = filling(visible);
    Some(format!("{before}{name}{AFTER_NAME}{filled}{columns}"))
}

/// The line with the columns behind a colored name where they are without colors; other lines as they are.
pub(crate) fn aligned(line: String) -> String {
    realigned(&line).unwrap_or(line)
}

#[cfg(test)]
mod status_tests {
    use super::aligned;

    /// A row as the server writes it.
    fn row(fields: &str, name: &str, filled: usize) -> String {
        format!(
            "{fields}{name}^7{}     25 bot                       0 16384",
            " ".repeat(filled)
        )
    }

    #[test]
    fn the_columns_behind_a_name_ignore_its_colors() {
        for (fields, name, sent, shown) in [
            ("  0     1    0 ", "Ranger", 10, 10),
            ("  0     1    0 ", "^1Ran^2ger", 6, 10),
            ("  1    -2  999 ", "^1D^2a^3e^4m^5i^6a", 1, 10),
            ("  2     0 CNCT ", "^4Blue", 10, 12),
            ("  3     0   20 ", "^2A B", 11, 13),
            (" 10     0   20 ", "^1An Extremely Long Name", 1, 1),
        ] {
            let line = aligned(row(fields, name, sent));

            assert_eq!(line, row(fields, name, shown));
        }
    }

    #[test]
    fn other_lines_stay_as_they_are() {
        for line in [
            "num score ping name            lastmsg address",
            "1 2 3 ^1go^7 now",
            "\"g_gravity\" is:\"800^7\" default:\"800^7\"",
            "  0     1    0 ^1Ran",
        ] {
            assert_eq!(aligned(line.to_string()), line);
        }
    }
}

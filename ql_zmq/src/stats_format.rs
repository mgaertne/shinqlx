//! Turns the stats messages of the server into the lines `ql_stats` prints.
use clap::ValueEnum;
use serde_json::Value;

use crate::quake_colors::{ql_rgb, split_ql_colors};

/// How a stats message is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    /// One line of compact json.
    Json,
    /// Indented json.
    Pretty,
    /// One readable line for the common event types, compact json for the others.
    Summary,
}

/// Whether the rendered lines carry ANSI escape sequences.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coloring {
    /// With ANSI escape sequences.
    Colored,
    /// Plain text.
    Plain,
}

#[derive(Debug, Clone, Copy)]
struct Palette {
    enabled: bool,
}

const KEY: &str = "36";
const TEXT: &str = "32";
const NUMBER: &str = "33";
const LITERAL: &str = "35";

impl Palette {
    fn paint(self, code: &str, text: &str) -> String {
        if self.enabled {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }
}

/// Filters the messages by their type and renders the remaining ones.
#[derive(Debug, Clone)]
pub struct Renderer {
    format: OutputFormat,
    include: Vec<String>,
    exclude: Vec<String>,
    palette: Palette,
}

impl Renderer {
    /// Shows the messages of the types of `include`, all of them if it is empty, without those of `exclude`.
    /// `coloring` says whether the lines carry ANSI escape sequences.
    #[must_use]
    pub fn new(
        format: OutputFormat,
        include: &[String],
        exclude: &[String],
        coloring: Coloring,
    ) -> Self {
        Self {
            format,
            include: upper_case(include),
            exclude: upper_case(exclude),
            palette: Palette {
                enabled: coloring == Coloring::Colored,
            },
        }
    }

    /// The line for a message, or `None` when the type filter drops it. Text that is no json passes through.
    pub fn render(&self, msg: &str) -> Option<String> {
        let Ok(parsed) = serde_json::from_str::<Value>(msg) else {
            return Some(msg.to_string());
        };
        let kind = parsed.get("TYPE").and_then(Value::as_str);
        if kind.is_some_and(|kind| !self.shows(kind)) {
            return None;
        }

        let summary = match (self.format, kind) {
            (OutputFormat::Summary, Some(kind)) => parsed
                .get("DATA")
                .and_then(|data| self.summarize(kind, data)),
            _ => None,
        };
        Some(summary.unwrap_or_else(|| {
            let mut line = String::new();
            write_value(
                &mut line,
                &parsed,
                Layout::from(self.format == OutputFormat::Pretty),
                0,
                self.palette,
            );
            line
        }))
    }

    fn shows(&self, kind: &str) -> bool {
        let kind = kind.to_uppercase();
        (self.include.is_empty() || self.include.contains(&kind)) && !self.exclude.contains(&kind)
    }

    fn summarize(&self, kind: &str, data: &Value) -> Option<String> {
        let body = match kind {
            "PLAYER_DEATH" | "PLAYER_KILL" => death_text(data, self.palette)?,
            "PLAYER_MEDAL" => format!(
                "{} got {}",
                name(data, "/NAME", self.palette)?,
                text(data, "/MEDAL")?
            ),
            "PLAYER_SWITCHTEAM" => format!(
                "{}: {} -> {}",
                name(data, "/KILLER/NAME", self.palette)?,
                text(data, "/KILLER/OLD_TEAM")?,
                text(data, "/KILLER/TEAM")?
            ),
            "PLAYER_CONNECT" => format!("{} connected", name(data, "/NAME", self.palette)?),
            "PLAYER_DISCONNECT" => format!("{} disconnected", name(data, "/NAME", self.palette)?),
            "PLAYER_STATS" => format!(
                "{} kills {} deaths {} score {}",
                name(data, "/NAME", self.palette)?,
                number(data, "/KILLS")?,
                number(data, "/DEATHS")?,
                number(data, "/SCORE")?
            ),
            "ROUND_OVER" => format!(
                "round {}, {} won",
                number(data, "/ROUND")?,
                text(data, "/TEAM_WON")?
            ),
            "FLAG_STATUS" => flag_text(data, self.palette)?,
            "MATCH_STARTED" => format!(
                "{} on {}",
                text(data, "/FACTORY_TITLE")?,
                text(data, "/MAP")?
            ),
            "MATCH_REPORT" => format!(
                "{} on {}: {}, score {}:{}, {} s",
                text(data, "/FACTORY")?,
                text(data, "/MAP")?,
                text(data, "/EXIT_MSG")?,
                number(data, "/TSCORE0")?,
                number(data, "/TSCORE1")?,
                number(data, "/GAME_LENGTH")?
            ),
            _ => return None,
        };
        let warmup = if data.get("WARMUP").and_then(Value::as_bool) == Some(true) {
            " [warmup]"
        } else {
            ""
        };
        let label = self.palette.paint(kind_color(kind), &format!("{kind:<17}"));
        Some(format!("{label}  {body}{warmup}"))
    }
}

fn upper_case(types: &[String]) -> Vec<String> {
    types.iter().map(|kind| kind.to_uppercase()).collect()
}

fn kind_color(kind: &str) -> &'static str {
    match kind {
        "PLAYER_DEATH" | "PLAYER_KILL" => "31",
        "ROUND_OVER" | "MATCH_STARTED" | "MATCH_REPORT" => "33",
        "PLAYER_MEDAL" => "32",
        _ => "34",
    }
}

fn text<'a>(data: &'a Value, path: &str) -> Option<&'a str> {
    data.pointer(path).and_then(Value::as_str)
}

fn number(data: &Value, path: &str) -> Option<String> {
    data.pointer(path)
        .and_then(Value::as_number)
        .map(ToString::to_string)
}

/// A player name; in the colors of the game when the output is colored, otherwise without the color codes.
fn name(data: &Value, path: &str, palette: Palette) -> Option<String> {
    let colored = split_ql_colors(text(data, path)?)
        .into_iter()
        .map(|(code, part)| match ql_rgb(code) {
            _ if !palette.enabled || code == "reset" => part.to_string(),
            Some((red, green, blue)) => palette.paint(&format!("38;2;{red};{green};{blue}"), part),
            None => palette.paint("30", part),
        })
        .collect();
    Some(colored)
}

fn death_text(data: &Value, palette: Palette) -> Option<String> {
    let victim = name(data, "/VICTIM/NAME", palette)?;
    let cause = text(data, "/MOD")?;
    let killer = || match data.get("KILLER") {
        None | Some(Value::Null) => Some("world".to_string()),
        Some(_) => name(data, "/KILLER/NAME", palette),
    };
    if data.get("SUICIDE").and_then(Value::as_bool) == Some(true) {
        return Some(format!("{victim} suicide ({cause})"));
    }
    let teamkill = if data.get("TEAMKILL").and_then(Value::as_bool) == Some(true) {
        ", teamkill"
    } else {
        ""
    };
    Some(format!("{victim} <- {} ({cause}{teamkill})", killer()?))
}

/// `red flag taken by Alice`; the name is only there while a player carries or just took the flag.
fn flag_text(data: &Value, palette: Palette) -> Option<String> {
    let team = text(data, "/FLAG_TEAM")?.to_lowercase();
    let status = text(data, "/STATUS")?;
    let status = status
        .strip_prefix("FLAG_")
        .unwrap_or(status)
        .to_lowercase()
        .replace("atbase", "at base")
        .replace('_', " ");
    let by =
        name(data, "/NAME", palette).map_or_else(String::new, |player| format!(" by {player}"));
    Some(format!("{team} flag {status}{by}"))
}

fn quote(text: &str) -> String {
    Value::String(text.to_string()).to_string()
}

/// Whether the parts of a JSON value stay in one line or are indented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layout {
    Compact,
    Pretty,
}

impl From<bool> for Layout {
    fn from(pretty: bool) -> Self {
        if pretty { Self::Pretty } else { Self::Compact }
    }
}

fn write_value(out: &mut String, value: &Value, layout: Layout, level: usize, palette: Palette) {
    match value {
        Value::Null => out.push_str(&palette.paint(LITERAL, "null")),
        Value::Bool(flag) => out.push_str(&palette.paint(LITERAL, &flag.to_string())),
        Value::Number(number) => out.push_str(&palette.paint(NUMBER, &number.to_string())),
        Value::String(string) => out.push_str(&palette.paint(TEXT, &quote(string))),
        Value::Array(items) => write_container(
            out,
            ('[', ']'),
            items.iter().map(|item| (None, item)).collect(),
            (layout, level),
            palette,
        ),
        Value::Object(map) => write_container(
            out,
            ('{', '}'),
            map.iter()
                .map(|(key, item)| (Some(key.as_str()), item))
                .collect(),
            (layout, level),
            palette,
        ),
    }
}

fn write_container(
    out: &mut String,
    (open, close): (char, char),
    entries: Vec<(Option<&str>, &Value)>,
    (layout, level): (Layout, usize),
    palette: Palette,
) {
    let pretty = layout == Layout::Pretty;
    out.push(open);
    if entries.is_empty() {
        out.push(close);
        return;
    }
    for (index, (key, value)) in entries.into_iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        if pretty {
            out.push('\n');
            out.push_str(&"  ".repeat(level + 1));
        }
        if let Some(key) = key {
            out.push_str(&palette.paint(KEY, &quote(key)));
            out.push(':');
            if pretty {
                out.push(' ');
            }
        }
        write_value(out, value, layout, level + 1, palette);
    }
    if pretty {
        out.push('\n');
        out.push_str(&"  ".repeat(level));
    }
    out.push(close);
}

#[cfg(test)]
mod format_tests {
    use clap::ValueEnum;

    use super::{Coloring, OutputFormat, Renderer};

    /// A renderer for the options as `ql_stats` takes them.
    fn renderer(options: &[&str], coloring: Coloring) -> Renderer {
        let mut format = OutputFormat::Json;
        let (mut include, mut exclude) = (Vec::new(), Vec::new());
        for option in options.as_chunks::<2>().0 {
            let types = || option[1].split(',').map(str::to_string);
            match option[0] {
                "--format" => format = OutputFormat::from_str(option[1], true).expect("a format"),
                "--type" => include.extend(types()),
                "--exclude" => exclude.extend(types()),
                other => panic!("unknown option {other}"),
            }
        }
        Renderer::new(format, &include, &exclude, coloring)
    }

    const DEATH: &str = r#"{"DATA":{"KILLER":{"NAME":"^1Alice^7"},"MOD":"ROCKET","SUICIDE":false,"TEAMKILL":false,"VICTIM":{"NAME":"Bob"},"WARMUP":true},"TYPE":"PLAYER_DEATH"}"#;

    #[test]
    fn json_keeps_the_order_of_the_server() {
        let line = renderer(&[], Coloring::Plain)
            .render(r#"{ "TYPE": "A", "DATA": { "x": [1, 2.5, null] } }"#);

        assert_eq!(
            line.as_deref(),
            Some(r#"{"TYPE":"A","DATA":{"x":[1,2.5,null]}}"#)
        );
    }

    #[test]
    fn pretty_indents_like_serde() {
        let line = renderer(&["--format", "pretty"], Coloring::Plain)
            .render(r#"{"a":1,"b":[],"c":{"d":true}}"#);

        assert_eq!(
            line.as_deref(),
            Some("{\n  \"a\": 1,\n  \"b\": [],\n  \"c\": {\n    \"d\": true\n  }\n}")
        );
    }

    #[test]
    fn other_text_passes_through() {
        let line = renderer(&["--type", "ROUND_OVER"], Coloring::Plain).render("no json");

        assert_eq!(line.as_deref(), Some("no json"));
    }

    #[test]
    fn the_type_filter_keeps_and_drops_messages() {
        let only_deaths = renderer(&["--type", "player_death,player_kill"], Coloring::Plain);
        let no_deaths = renderer(&["--exclude", "PLAYER_DEATH"], Coloring::Plain);

        assert!(only_deaths.render(DEATH).is_some());
        assert!(
            only_deaths
                .render(r#"{"TYPE":"ROUND_OVER","DATA":{}}"#)
                .is_none()
        );
        assert!(no_deaths.render(DEATH).is_none());
        assert!(
            no_deaths
                .render(r#"{"TYPE":"ROUND_OVER","DATA":{}}"#)
                .is_some()
        );
    }

    #[test]
    fn colored_summaries_show_the_names_in_the_colors_of_the_game() {
        let line = renderer(&["--format", "summary"], Coloring::Colored).render(
            r#"{"TYPE":"PLAYER_MEDAL","DATA":{"NAME":"^1Al^4ice^7","MEDAL":"IMPRESSIVE"}}"#,
        );

        assert_eq!(
            line.as_deref(),
            Some(
                "\x1b[32mPLAYER_MEDAL     \x1b[0m  \
                \x1b[38;2;255;0;0mAl\x1b[0m\x1b[38;2;0;0;255mice\x1b[0m \
                got IMPRESSIVE"
            )
        );
    }

    #[test]
    fn the_summary_names_killer_and_victim_without_color_codes() {
        let line = renderer(&["--format", "summary"], Coloring::Plain).render(DEATH);

        assert_eq!(
            line.as_deref(),
            Some("PLAYER_DEATH       Bob <- Alice (ROCKET) [warmup]")
        );
    }

    #[test]
    fn the_summary_of_a_round_and_a_suicide() {
        let summary = renderer(&["--format", "summary"], Coloring::Plain);

        assert_eq!(
            summary
                .render(
                    r#"{"TYPE":"ROUND_OVER","DATA":{"ROUND":2,"TEAM_WON":"RED","WARMUP":false}}"#
                )
                .as_deref(),
            Some("ROUND_OVER         round 2, RED won")
        );
        assert_eq!(
            summary
                .render(r#"{"TYPE":"PLAYER_DEATH","DATA":{"VICTIM":{"NAME":"Bob"},"MOD":"LAVA","SUICIDE":true}}"#)
                .as_deref(),
            Some("PLAYER_DEATH       Bob suicide (LAVA)")
        );
    }

    #[test]
    fn the_summary_of_players_that_connect_and_disconnect() {
        let summary = renderer(&["--format", "summary"], Coloring::Plain);

        assert_eq!(
            summary
                .render(
                    r#"{"DATA":{"MATCH_GUID":"b85b","NAME":"λ Prod1gy λ","STEAM_ID":"76561199159014708","TIME":701,"WARMUP":false},"TYPE":"PLAYER_CONNECT"}"#
                )
                .as_deref(),
            Some("PLAYER_CONNECT     λ Prod1gy λ connected")
        );
        assert_eq!(
            summary
                .render(
                    r#"{"DATA":{"MATCH_GUID":"b85b","NAME":"^7^7Gelenk^2b^3u^2s^7fahrer","STEAM_ID":"76561198255512950","TIME":788,"WARMUP":true},"TYPE":"PLAYER_DISCONNECT"}"#
                )
                .as_deref(),
            Some("PLAYER_DISCONNECT  Gelenkbusfahrer disconnected [warmup]")
        );
    }

    #[test]
    fn the_summary_of_team_switches_and_player_stats() {
        let summary = renderer(&["--format", "summary"], Coloring::Plain);

        assert_eq!(
            summary
                .render(
                    r#"{"TYPE":"PLAYER_SWITCHTEAM","DATA":{"KILLER":{"NAME":"Alice","OLD_TEAM":"SPECTATOR","TEAM":"RED"}}}"#
                )
                .as_deref(),
            Some("PLAYER_SWITCHTEAM  Alice: SPECTATOR -> RED")
        );
        assert_eq!(
            summary
                .render(
                    r#"{"TYPE":"PLAYER_STATS","DATA":{"NAME":"Bob","KILLS":12,"DEATHS":7,"SCORE":-3}}"#
                )
                .as_deref(),
            Some("PLAYER_STATS       Bob kills 12 deaths 7 score -3")
        );
    }

    #[test]
    fn the_summary_of_a_match_start_and_report() {
        let summary = renderer(&["--format", "summary"], Coloring::Plain);

        assert_eq!(
            summary
                .render(
                    r#"{"TYPE":"MATCH_STARTED","DATA":{"FACTORY_TITLE":"Clan Arena","MAP":"crimson"}}"#
                )
                .as_deref(),
            Some("MATCH_STARTED      Clan Arena on crimson")
        );
        assert_eq!(
            summary
                .render(
                    r#"{"TYPE":"MATCH_REPORT","DATA":{"FACTORY":"ca","MAP":"crimson","EXIT_MSG":"Roundlimit hit.","TSCORE0":8,"TSCORE1":5,"GAME_LENGTH":900}}"#
                )
                .as_deref(),
            Some("MATCH_REPORT       ca on crimson: Roundlimit hit., score 8:5, 900 s")
        );
    }

    #[test]
    fn a_team_kill_is_marked_in_the_summary() {
        let line = renderer(&["--format", "summary"], Coloring::Plain).render(
            r#"{"TYPE":"PLAYER_KILL","DATA":{"KILLER":{"NAME":"Alice"},"MOD":"ROCKET","SUICIDE":false,"TEAMKILL":true,"VICTIM":{"NAME":"Bob"}}}"#,
        );

        assert_eq!(
            line.as_deref(),
            Some("PLAYER_KILL        Bob <- Alice (ROCKET, teamkill)")
        );
    }

    #[test]
    fn a_death_without_a_killer_names_the_world() {
        let line = renderer(&["--format", "summary"], Coloring::Plain).render(
            r#"{"TYPE":"PLAYER_DEATH","DATA":{"KILLER":null,"MOD":"HURT","SUICIDE":false,"TEAMKILL":false,"VICTIM":{"NAME":"Bob"}}}"#,
        );

        assert_eq!(
            line.as_deref(),
            Some("PLAYER_DEATH       Bob <- world (HURT)")
        );
    }

    #[test]
    fn the_summary_of_a_flag_status() {
        let summary = renderer(&["--format", "summary"], Coloring::Plain);

        assert_eq!(
            summary
                .render(r#"{"TYPE":"FLAG_STATUS","DATA":{"FLAG_TEAM":"RED","NAME":"Alice","STATUS":"FLAG_TAKEN","STEAM_ID":"0","TIME":28,"WARMUP":false}}"#)
                .as_deref(),
            Some("FLAG_STATUS        red flag taken by Alice")
        );
        assert_eq!(
            summary
                .render(r#"{"TYPE":"FLAG_STATUS","DATA":{"FLAG_TEAM":"BLUE","STATUS":"FLAG_ATBASE","TIME":0,"WARMUP":true}}"#)
                .as_deref(),
            Some("FLAG_STATUS        blue flag at base [warmup]")
        );
        assert_eq!(
            summary
                .render(r#"{"TYPE":"FLAG_STATUS","DATA":{"FLAG_TEAM":"RED","STATUS":"FLAG_DROPPED","TIME":64,"WARMUP":false}}"#)
                .as_deref(),
            Some("FLAG_STATUS        red flag dropped")
        );
    }

    #[test]
    fn a_color_code_without_a_game_color_is_painted_black() {
        let line = renderer(&["--format", "summary"], Coloring::Colored)
            .render(r#"{"TYPE":"PLAYER_CONNECT","DATA":{"NAME":"^0Bob"}}"#);

        assert!(
            line.as_deref()
                .is_some_and(|line| line.contains("\x1b[30mBob")),
            "{line:?}"
        );
    }

    #[test]
    fn a_connect_without_a_name_falls_back_to_json() {
        let line = renderer(&["--format", "summary"], Coloring::Plain)
            .render(r#"{"TYPE":"PLAYER_CONNECT","DATA":{"TIME":701}}"#);

        assert_eq!(
            line.as_deref(),
            Some(r#"{"TYPE":"PLAYER_CONNECT","DATA":{"TIME":701}}"#)
        );
    }

    #[test]
    fn unknown_types_and_missing_fields_fall_back_to_json() {
        let summary = renderer(&["--format", "summary"], Coloring::Plain);

        assert_eq!(
            summary
                .render(r#"{"TYPE":"NEW_TYPE","DATA":{"a":1}}"#)
                .as_deref(),
            Some(r#"{"TYPE":"NEW_TYPE","DATA":{"a":1}}"#)
        );
        assert_eq!(
            summary
                .render(r#"{"TYPE":"ROUND_OVER","DATA":{}}"#)
                .as_deref(),
            Some(r#"{"TYPE":"ROUND_OVER","DATA":{}}"#)
        );
    }

    #[test]
    fn color_wraps_keys_and_values() {
        let line = renderer(&[], Coloring::Colored).render(r#"{"a":"x","b":1,"c":null}"#);

        assert_eq!(
            line.as_deref(),
            Some(
                "{\x1b[36m\"a\"\x1b[0m:\x1b[32m\"x\"\x1b[0m,\x1b[36m\"b\"\x1b[0m:\x1b[33m1\x1b[0m,\
                \x1b[36m\"c\"\x1b[0m:\x1b[35mnull\x1b[0m}"
            )
        );
    }
}

//! Finds players by the names that the database knows them by, on a thread of its own.

use core::sync::atomic::{AtomicBool, Ordering};

use parking_lot::Mutex;
use pyo3::intern;
use pyo3::types::{PyCFunction, PyTuple};

use super::target::{Candidate, INVALID_CLIENT_ID, Resolution, Target};
use super::{target, tell, without_trailing_color_reset};
use crate::python;
use crate::python::prelude::*;
use crate::python::{AbstractChannel, Player};

const PLAYERS_PER_REQUEST: usize = 500;
const SEARCH_RUNNING: &str = "Another search for a name is still running, please try again.";
const SEARCH_FAILED: &str = "The search for the name failed, see the log of the server.";

static SEARCHING: AtomicBool = AtomicBool::new(false);

struct Searching;

impl Searching {
    fn claim() -> Option<Self> {
        (!SEARCHING.swap(true, Ordering::AcqRel)).then_some(Self)
    }
}

impl Drop for Searching {
    fn drop(&mut self) {
        SEARCHING.store(false, Ordering::Release);
    }
}

/// Runs the action on the player the text stands for: a number or a connected player at once,
/// otherwise whoever the database knows by that name, in a later frame.
pub(super) fn with_known_player<F>(
    caller: &Bound<'_, Player>,
    channel: &Bound<'_, AbstractChannel>,
    database: Bound<'_, PyAny>,
    text: &str,
    action: F,
) -> PyResult<Option<i32>>
where
    F: FnOnce(&Bound<'_, PyAny>, &Bound<'_, AbstractChannel>, &Target<'_>) -> PyResult<Option<i32>>
        + Send
        + 'static,
{
    let py = caller.py();
    let text = text.trim();
    if !target::matches_no_connected_player(py, text)? {
        return match target::resolve_text(py, caller, text)? {
            Resolution::Target(target) => action(&database, channel, &target),
            Resolution::UnknownClientId => target::reply(channel, INVALID_CLIENT_ID),
            Resolution::Reported => target::stop_all(),
        };
    }

    let Some(searching) = Searching::claim() else {
        tell(caller, SEARCH_RUNNING)?;
        return target::stop_all();
    };
    let database = database.unbind();
    let channel = channel.clone().unbind();
    let caller = caller.clone().unbind();
    let text = text.to_owned();
    in_background(move || {
        Python::attach(|py| {
            let found = search_known_players(database.bind(py), &text);
            drop(searching);
            let delivered = in_next_frame(py, move |py| {
                let caller = caller.bind(py);
                let mut candidates = match found {
                    Ok(candidates) => candidates,
                    Err(err) => {
                        tell(caller, SEARCH_FAILED)?;
                        return Err(err);
                    }
                };
                if candidates.len() > 1 {
                    return target::tell_candidates(caller, &text, &candidates);
                }
                let Some(candidate) = candidates.pop() else {
                    return tell(
                        caller,
                        &format!("Sorry, but no players matched your tokens: {text}."),
                    );
                };
                let target = target::absent_target(py, candidate)?;
                action(database.bind(py), channel.bind(py), &target).map(|_| ())
            });
            if let Err(err) = delivered {
                err.print(py);
            }
        });
    })
    .map(|()| None)
}

#[cfg(not(test))]
fn in_background(task: impl FnOnce() + Send + 'static) -> PyResult<()> {
    std::thread::Builder::new()
        .name("shinqlx-names".into())
        .spawn(task)
        .map(|_| ())
        .map_err(PyErr::from)
}

#[cfg(test)]
fn in_background(task: impl FnOnce() + Send + 'static) -> PyResult<()> {
    task();
    Ok(())
}

fn in_next_frame(
    py: Python<'_>,
    task: impl FnOnce(Python<'_>) -> PyResult<()> + Send + 'static,
) -> PyResult<()> {
    let task = Mutex::new(Some(task));
    let function = PyCFunction::new_closure(py, None, None, move |args, _| -> PyResult<()> {
        let task = task.lock().take();
        task.map_or(Ok(()), |task| task(args.py()))
    })?;
    python::defer_next_frame(function.as_any(), PyTuple::empty(py))
}

/// Everyone who has had a name containing the text, ignoring case and colors. Those with exactly
/// that name come first.
fn search_known_players(database: &Bound<'_, PyAny>, text: &str) -> PyResult<Vec<Candidate>> {
    let py = database.py();
    let wanted = python::clean_text(&text).to_lowercase();
    if wanted.is_empty() {
        return Ok(vec![]);
    }

    let mut steam_ids = database
        .call_method1(intern!(py, "smembers"), ("minqlx:players",))?
        .try_iter()?
        .map(|member| Ok(member?.extract::<String>()?.parse::<i64>().ok()))
        .filter_map(PyResult::transpose)
        .collect::<PyResult<Vec<_>>>()?;
    steam_ids.sort_unstable();

    let mut found = vec![];
    for batch in steam_ids.chunks(PLAYERS_PER_REQUEST) {
        let pipeline = database.call_method0(intern!(py, "pipeline"))?;
        for &steam_id in batch {
            pipeline.call_method1(intern!(py, "lrange"), (python::player_key(steam_id), 0, -1))?;
        }
        let names = pipeline
            .call_method0(intern!(py, "execute"))?
            .extract::<Vec<Vec<String>>>()?;
        // Matching needs no Python, so the game thread may have the interpreter meanwhile.
        py.detach(|| {
            found.extend(batch.iter().zip(&names).filter_map(|(&steam_id, names)| {
                best_match(names, &wanted).map(|matched| matched.candidate(steam_id, names))
            }));
        });
    }
    found.sort_by_key(|(exact, candidate)| (!exact, candidate.steam_id));
    Ok(found.into_iter().map(|(_, candidate)| candidate).collect())
}

struct Match<'a> {
    name: &'a str,
    exact: bool,
}

impl Match<'_> {
    fn candidate(&self, steam_id: i64, names: &[String]) -> (bool, Candidate) {
        let matched = without_trailing_color_reset(self.name);
        let latest = names
            .first()
            .map(|latest| without_trailing_color_reset(latest))
            .filter(|&latest| latest != matched);
        let name = latest.map_or_else(
            || matched.to_owned(),
            |latest| format!("{matched}^7, last known as {latest}"),
        );
        (self.exact, Candidate { steam_id, name })
    }
}

fn best_match<'a>(names: &'a [String], wanted: &str) -> Option<Match<'a>> {
    let cleaned = |name: &String| python::clean_text(name).to_lowercase();
    names
        .iter()
        .find(|name| cleaned(name) == wanted)
        .map(|name| Match { name, exact: true })
        .or_else(|| {
            names
                .iter()
                .find(|name| cleaned(name).contains(wanted))
                .map(|name| Match { name, exact: false })
        })
}

#[cfg(test)]
mod name_search_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{SEARCH_FAILED, SEARCH_RUNNING, Searching, with_known_player};
    use crate::python::native_plugins::test_support;
    use crate::python::native_plugins::test_support::ServerCommands;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
    use crate::python::{PythonReturnCodes, pyshinqlx_test_support};
    use crate::test_prelude::*;

    fn search(database_is_broken: bool) -> (Option<Option<i32>>, Vec<String>) {
        let mut outcome = None;
        pyshinqlx_test_support::with_connected_players(
            MemoryCvars::default(),
            &[(1, "Caller^7")],
            || {
                let commands = ServerCommands::capture();
                Python::attach(|py| {
                    let module = if database_is_broken {
                        test_support::fixture_module(py, c"del Database.smembers")
                    } else {
                        test_support::database_module(py)
                    };
                    let database = module
                        .getattr("Database")
                        .and_then(|class| class.call1((py.None(),)))
                        .expect("could not create the database");
                    let result = with_known_player(
                        &test_support::real_player_with_id(py, 1, 1001, "Caller^7", ""),
                        &pyshinqlx_test_support::recording_channel(py),
                        database,
                        "somebody",
                        |_, _, _| Ok(None),
                    );
                    // A failed search raises after queuing its message, which stops the first run of the tasks.
                    commands.printed(py);
                    outcome = Some((result.ok(), commands.printed(py)));
                });
            },
        );
        outcome.expect("the search did not run")
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn only_one_search_runs_at_a_time(_pyshinqlx_setup: ()) {
        let running = Searching::claim();
        assert!(running.is_some());

        let refused = search(false);
        drop(running);
        let allowed = search(false);

        let stop_all = PythonReturnCodes::RET_STOP_ALL as i32;
        assert_eq!(
            refused,
            (Some(Some(stop_all)), vec![SEARCH_RUNNING.to_owned()])
        );
        assert_eq!(allowed.0, Some(None));
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_failed_search_tells_the_caller_and_makes_room_for_the_next(_pyshinqlx_setup: ()) {
        let (result, printed) = search(true);

        assert_eq!(result, Some(None));
        assert_eq!(printed, [SEARCH_FAILED]);
        assert!(Searching::claim().is_some());
    }
}

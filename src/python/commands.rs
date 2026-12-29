use alloc::sync::Arc;
use core::cell::RefCell;
use core::hint::cold_path;

use log::{Level, debug, log_enabled, warn};
use pyo3::exceptions::{PyEnvironmentError, PyKeyError, PyValueError};
use pyo3::types::{PyList, PyTuple};
use pyo3::{PyTraverseError, PyVisit, intern};

use super::{COMMANDS, EVENT_DISPATCHERS, PythonReturnCodes, is_false, log_exception, owner};
use crate::domain::commands::{Caller, ChannelKind, CommandCall, CommandEntry, CommandEnvironment};
use crate::domain::kept_replies::LaterReply;
use crate::domain::priority::Priority;
use crate::python::Plugin;
use crate::python::events::CommandDispatcherMethods;
use crate::python::plugin::PluginMethods;
use crate::python::prelude::*;
use crate::{composition, python};

/// The names of a command as the plugin API takes them: a text, or a list or tuple of texts, in
/// lower case. Other objects name nothing, as in minqlx.
pub(crate) struct CommandNames(Vec<String>);

impl<'a, 'py> FromPyObject<'a, 'py> for CommandNames {
    type Error = PyErr;

    fn extract(obj: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(name) = obj.extract::<String>() {
            return Ok(Self(vec![name.to_lowercase()]));
        }
        let items = if let Ok(list) = obj.cast::<PyList>() {
            list.iter().collect()
        } else if let Ok(tuple) = obj.cast::<PyTuple>() {
            tuple.iter().collect()
        } else {
            vec![]
        };
        items
            .iter()
            .map(|item| {
                item.extract::<String>()
                    .map(|name| name.to_lowercase())
                    .map_err(|_| {
                        cold_path();
                        PyValueError::new_err(
                            "The names of a command in a list or tuple must be strings.",
                        )
                    })
            })
            .collect::<PyResult<_>>()
            .map(Self)
    }
}

impl From<&[&str]> for CommandNames {
    fn from(names: &[&str]) -> Self {
        Self(names.iter().map(|name| name.to_lowercase()).collect())
    }
}

impl CommandNames {
    /// Whether `names` are the same names, in any order.
    pub(crate) fn are(&self, names: &[String]) -> bool {
        same_names(&self.0, names)
    }
}

/// Whether both hold the same names as often, in any order.
fn same_names(left: &[String], right: &[String]) -> bool {
    use itertools::Itertools;

    left.len() == right.len() && left.iter().sorted().eq(right.iter().sorted())
}

/// A class representing an input-triggered command.
#[pyclass(module = "_commands", name = "Command", frozen)]
#[derive(Debug)]
pub(crate) struct Command {
    #[pyo3(get)]
    pub(crate) plugin: Py<PyAny>,
    #[pyo3(get)]
    pub(crate) name: Vec<String>,
    #[pyo3(get)]
    pub(crate) handler: Py<PyAny>,
    #[pyo3(get)]
    pub(crate) permission: i32,
    pub(crate) channels: parking_lot::RwLock<Vec<Py<PyAny>>>,
    pub(crate) exclude_channels: parking_lot::RwLock<Vec<Py<PyAny>>>,
    #[pyo3(get)]
    pub(crate) client_cmd_pass: bool,
    #[pyo3(get)]
    pub(crate) client_cmd_perm: i32,
    #[pyo3(get)]
    pub(crate) prefix: bool,
    #[pyo3(get)]
    pub(crate) usage: String,
}

impl Command {
    /// A copy that refers to the same plugin, handler and channels.
    pub(crate) fn clone_ref(&self, py: Python<'_>) -> Self {
        Self {
            plugin: self.plugin.clone_ref(py),
            name: self.name.clone(),
            handler: self.handler.clone_ref(py),
            permission: self.permission,
            channels: self.get_channels(py).into(),
            exclude_channels: self.get_exclude_channels(py).into(),
            client_cmd_pass: self.client_cmd_pass,
            client_cmd_perm: self.client_cmd_perm,
            prefix: self.prefix,
            usage: self.usage.clone(),
        }
    }
}

#[pymethods]
impl Command {
    #[new]
    #[allow(
        clippy::too_many_arguments,
        reason = "mirrors the constructor of minqlx.Command"
    )]
    pub(crate) fn py_new(
        plugin: &Bound<'_, PyAny>,
        name: CommandNames,
        handler: &Bound<'_, PyAny>,
        permission: i32,
        channels: &Bound<'_, PyAny>,
        exclude_channels: &Bound<'_, PyAny>,
        client_cmd_pass: bool,
        client_cmd_perm: i32,
        prefix: bool,
        usage: &str,
    ) -> PyResult<Self> {
        if !handler.is_callable() {
            cold_path();
            return Err(PyValueError::new_err(
                "'handler' must be a callable function.",
            ));
        }
        if !channels.is_none()
            && channels
                .getattr(intern!(channels.py(), "__iter__"))
                .is_err()
        {
            cold_path();
            return Err(PyValueError::new_err(
                "'channels' must be a finite iterable or None.",
            ));
        }
        if !exclude_channels.is_none()
            && exclude_channels
                .getattr(intern!(exclude_channels.py(), "__iter__"))
                .is_err()
        {
            cold_path();
            return Err(PyValueError::new_err(
                "'exclude_channels' must be a finite iterable or None.",
            ));
        }
        if name.0.is_empty() {
            warn!(
                target: "shinqlx",
                func = "Command";
                "A command of {} with the handler {} has no name and can never be called.",
                plugin.get_type().name()?,
                handler.repr()?
            );
        }

        let channels_vec = if channels.is_none() {
            vec![]
        } else {
            channels
                .try_iter()?
                .try_iter()?
                .filter_map(|iter_value| iter_value.ok().map(|value| value.unbind()))
                .collect::<Vec<_>>()
        };
        let exclude_channels_vec = if exclude_channels.is_none() {
            vec![]
        } else {
            exclude_channels
                .try_iter()?
                .try_iter()?
                .filter_map(|iter_value| iter_value.ok().map(|value| value.unbind()))
                .collect::<Vec<_>>()
        };

        Ok(Self {
            plugin: plugin.to_owned().unbind(),
            name: name.0,
            handler: handler.to_owned().unbind(),
            permission,
            channels: channels_vec.into(),
            exclude_channels: exclude_channels_vec.into(),
            client_cmd_pass,
            client_cmd_perm,
            prefix,
            usage: usage.into(),
        })
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.plugin)?;
        visit.call(&self.handler)?;

        // The collector runs inside allocations, also while these locks are held, so it must not wait for them.
        if let Some(channels) = self.channels.try_read() {
            channels
                .iter()
                .try_for_each(|channel| visit.call(channel))?;
        }

        if let Some(exclude_channels) = self.exclude_channels.try_read() {
            exclude_channels
                .iter()
                .try_for_each(|channel| visit.call(channel))?;
        }

        Ok(())
    }

    fn __clear__(&self) {
        self.channels.write().clear();
        self.exclude_channels.write().clear();
    }

    #[getter(channels)]
    fn get_channels(&self, py: Python<'_>) -> Vec<Py<PyAny>> {
        self.channels
            .read()
            .iter()
            .map(|channel| channel.clone_ref(py))
            .collect()
    }

    #[getter(exclude_channels)]
    fn get_exclude_channels(&self, py: Python<'_>) -> Vec<Py<PyAny>> {
        self.exclude_channels
            .read()
            .iter()
            .map(|channel| channel.clone_ref(py))
            .collect()
    }

    /// Execute this command.
    fn execute<'py>(
        slf: &Bound<'py, Self>,
        player: &Bound<'py, Player>,
        msg: &str,
        channel: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        slf.execute(player, msg, channel)
    }

    /// Checks whether the given `name` is eligible for this command to trigger.
    fn is_eligible_name(slf: &Bound<'_, Self>, name: &str) -> bool {
        slf.is_eligible_name(name)
    }

    /// Check if a chat channel is one this command should execute in.
    fn is_eligible_channel(slf: &Bound<'_, Self>, channel: &Bound<'_, PyAny>) -> bool {
        slf.is_eligible_channel(channel)
    }

    /// Check if a player has the rights to execute the command.
    fn is_eligible_player(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, PyAny>,
        is_client_cmd: bool,
    ) -> bool {
        slf.is_eligible_player(player, is_client_cmd)
    }
}

pub(crate) trait CommandMethods<'py> {
    fn execute(
        &self,
        player: &Bound<'py, Player>,
        msg: &str,
        channel: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>>;
    fn is_eligible_name(&self, name: &str) -> bool;
    fn is_eligible_channel(&self, channel: &Bound<'py, PyAny>) -> bool;
    fn is_eligible_player(&self, player: &Bound<'py, PyAny>, is_client_cmd: bool) -> bool;
}

impl<'py> CommandMethods<'py> for Bound<'py, Command> {
    fn execute(
        &self,
        player: &Bound<'py, Player>,
        msg: &str,
        channel: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let Some(command_name) = self.get().name.first() else {
            cold_path();
            return Err(PyKeyError::new_err("command has no 'name'"));
        };

        let plugin_name = self
            .get()
            .plugin
            .cast_bound::<Plugin>(self.py())?
            .get_name()?;
        if log_enabled!(target: "shinqlx", Level::Debug) {
            debug!(
                target: "shinqlx",
                func = "execute";
                "{} executed: {command_name} @ {plugin_name} -> {channel}",
                player.get().steam_id
            );
        }

        let msg_vec = msg.split_whitespace().collect::<Vec<_>>();
        self.get()
            .handler
            .bind(self.py())
            .call1((player, msg_vec, channel))
    }

    fn is_eligible_name(&self, name: &str) -> bool {
        let compared_name = if !self.get().prefix {
            Some(name)
        } else {
            composition::cvars()
                .get("qlx_commandPrefix")
                .ok()
                .flatten()
                .and_then(|prefix| name.strip_prefix(prefix.as_str()))
        };

        compared_name.is_some_and(|name| self.get().name.contains(&name.to_lowercase()))
    }

    fn is_eligible_channel(&self, channel: &Bound<'py, PyAny>) -> bool {
        if self
            .get()
            .exclude_channels
            .read()
            .iter()
            .any(|exclude_channel| {
                exclude_channel
                    .bind(self.py())
                    .eq(channel.to_owned())
                    .unwrap_or(false)
            })
        {
            return false;
        }

        self.get().channels.read().is_empty()
            || self.get().channels.read().iter().any(|allowed_channel| {
                allowed_channel
                    .bind(self.py())
                    .eq(channel.to_owned())
                    .unwrap_or(false)
            })
    }

    fn is_eligible_player(&self, player: &Bound<'py, PyAny>, is_client_cmd: bool) -> bool {
        if owner().unwrap_or_default().is_some_and(|owner_steam_id| {
            player
                .getattr(intern!(self.py(), "steam_id"))
                .is_ok_and(|py_steam_id| {
                    py_steam_id
                        .extract::<i64>()
                        .is_ok_and(|steam_id| steam_id == owner_steam_id)
                })
        }) {
            return true;
        }

        let perm = if is_client_cmd {
            let client_cmd_permission_cvar = format!(
                "qlx_ccmd_perm_{}",
                self.get().name.first().unwrap_or(&"invalid".to_string())
            );
            python::get_cvar(&client_cmd_permission_cvar)
                .unwrap_or_default()
                .and_then(|value| value.parse::<i32>().ok())
                .unwrap_or(self.get().client_cmd_perm)
        } else {
            let cmd_permission_cvar = format!(
                "qlx_perm_{}",
                self.get().name.first().unwrap_or(&"invalid".to_string())
            );
            let configured_cmd_permission = python::get_cvar(&cmd_permission_cvar);
            configured_cmd_permission
                .unwrap_or_default()
                .and_then(|value| value.parse::<i32>().ok())
                .unwrap_or(self.get().permission)
        };

        if perm == 0 {
            return true;
        }

        self.get()
            .plugin
            .bind(self.py())
            .getattr(intern!(self.py(), "db"))
            .ok()
            .filter(|value| !value.is_none())
            .and_then(|plugin_db| {
                plugin_db
                    .call_method1(intern!(self.py(), "get_permission"), (&player,))
                    .ok()
            })
            .and_then(|player_perm_result| player_perm_result.extract::<i32>().ok())
            .is_some_and(|player_perm| player_perm >= perm)
    }
}

/// A command of a loaded plugin as the console command `plugincmds` lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PluginCommandEntry {
    pub(crate) name: String,
    pub(crate) plugin: String,
    pub(crate) permission: i32,
    pub(crate) usage: String,
    pub(crate) prefix: bool,
}

/// The commands of all loaded plugins, one entry per name and alias: the commands of the Python
/// plugins in the order they are tried, then the commands that are registered without Python.
pub(crate) fn plugin_command_entries() -> Vec<PluginCommandEntry> {
    let python_entries = COMMANDS.load_full().map_or_else(Vec::new, |invoker| {
        Python::attach(|py| {
            invoker
                .bind(py)
                .get_commands()
                .into_iter()
                .flat_map(|command| {
                    let plugin = command
                        .plugin
                        .bind(py)
                        .get_type()
                        .name()
                        .map(|name| name.to_string())
                        .unwrap_or_default();
                    command
                        .name
                        .into_iter()
                        .map(move |name| PluginCommandEntry {
                            name,
                            plugin: plugin.clone(),
                            permission: command.permission,
                            usage: command.usage.clone(),
                            prefix: command.prefix,
                        })
                })
                .collect::<Vec<_>>()
        })
    });

    let native_entries = composition::commands().all().into_iter().flat_map(|entry| {
        let spec = entry.spec;
        spec.names.into_iter().map(move |name| PluginCommandEntry {
            name,
            plugin: "native".to_owned(),
            permission: spec.permission,
            usage: spec.usage.clone(),
            prefix: spec.prefix,
        })
    });

    python_entries.into_iter().chain(native_entries).collect()
}

#[cfg(test)]
mod command_tests {

    use pyo3::exceptions::{PyKeyError, PyValueError};
    use pyo3::intern;
    use pyo3::types::{PyBool, PyList, PyString, PyTuple};
    use rstest::rstest;

    use crate::python::prelude::*;
    use crate::python::pyshinqlx_test_support::{capturing_hook, test_plugin};
    use crate::python::{
        ChatChannel, Command, CommandMethods, ConsoleChannel, TeamChatChannel,
        pyshinqlx_test_support,
    };
    use crate::test_prelude::*;

    fn test_plugin_with_permission_db(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
        let test_plugin = test_plugin(py);
        PyModule::from_code(
            py,
            cr#"
class mocked_db:
    def get_permission(*args):
        return 2
            "#,
            c"",
            c"",
        )
        .and_then(|db_stub| db_stub.getattr(intern!(py, "mocked_db")))
        .and_then(|db_class| db_class.call0())
        .and_then(|db_instance| test_plugin.setattr(intern!(py, "db"), db_instance))?;
        Ok(test_plugin)
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn constructor_with_uncallable_handler(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let command = Command::py_new(
                &test_plugin(py).call0().expect("this should not happen"),
                pyshinqlx_test_support::command_names(py.None().bind(py)),
                PyBool::new(py, true).as_any(),
                0,
                py.None().bind(py),
                py.None().bind(py),
                true,
                0,
                true,
                "",
            );
            assert!(command.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn constructor_with_wrong_channel_type(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);

            let chat_channel = Bound::new(
                py,
                ChatChannel::py_new(py, "chat", "print \"{}\n\"\n", py.None().bind(py), None),
            )
            .expect("this should not happen");

            let command = Command::py_new(
                &test_plugin(py).call0().expect("this should not happen"),
                pyshinqlx_test_support::command_names(py.None().bind(py)),
                &capturing_hook
                    .getattr(intern!(py, "hook"))
                    .expect("could not get capturing hook"),
                0,
                chat_channel.as_any(),
                py.None().bind(py),
                true,
                0,
                true,
                "",
            );
            assert!(command.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn constructor_with_wrong_exclude_channel_type(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);

            let chat_channel = Bound::new(
                py,
                ChatChannel::py_new(py, "chat", "print \"{}\n\"\n", py.None().bind(py), None),
            )
            .expect("this should not happen");

            let command = Command::py_new(
                &test_plugin(py).call0().expect("this should not happen"),
                pyshinqlx_test_support::command_names(py.None().bind(py)),
                &capturing_hook
                    .getattr(intern!(py, "hook"))
                    .expect("could not get capturing hook"),
                0,
                py.None().bind(py),
                chat_channel.as_any(),
                true,
                0,
                true,
                "",
            );
            assert!(command.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn constructor_with_names_in_pylist(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);

            let names_vec = vec![
                "name1".to_string(),
                "name2".to_string(),
                "name3".to_string(),
            ];
            let names_pylist = PyList::new(py, &names_vec).expect("this should not happen");

            let command = Command::py_new(
                &test_plugin(py).call0().expect("this should not happen"),
                pyshinqlx_test_support::command_names(names_pylist.as_any()),
                &capturing_hook
                    .getattr(intern!(py, "hook"))
                    .expect("could not get capturing hook"),
                0,
                py.None().bind(py),
                py.None().bind(py),
                true,
                0,
                true,
                "",
            );
            assert!(command.is_ok_and(|cmd| cmd.name == names_vec));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn constructor_with_names_in_pytuple(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);

            let names_vec = vec![
                "name1".to_string(),
                "name2".to_string(),
                "name3".to_string(),
            ];
            let names_pytuple = PyTuple::new(py, &names_vec).expect("this should not happen");

            let command = Command::py_new(
                &test_plugin(py).call0().expect("this should not happen"),
                pyshinqlx_test_support::command_names(names_pytuple.as_any()),
                &capturing_hook
                    .getattr(intern!(py, "hook"))
                    .expect("could not get capturing hook"),
                0,
                py.None().bind(py),
                py.None().bind(py),
                true,
                0,
                true,
                "",
            );
            assert!(command.is_ok_and(|cmd| cmd.name == names_vec));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn constructor_with_single_name_as_string(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);

            let command = Command::py_new(
                &test_plugin(py).call0().expect("this should not happen"),
                pyshinqlx_test_support::command_names(PyString::intern(py, "cmd_name").as_any()),
                &capturing_hook
                    .getattr(intern!(py, "hook"))
                    .expect("could not get capturing hook"),
                0,
                py.None().bind(py),
                py.None().bind(py),
                true,
                0,
                true,
                "",
            );
            assert!(command.is_ok_and(|cmd| cmd.name == vec!["cmd_name".to_string()]));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn constructor_with_multiple_whitelist_channels(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);

            let chat_channel = Bound::new(
                py,
                ChatChannel::py_new(py, "chat", "print \"{}\n\"\n", py.None().bind(py), None),
            )
            .expect("this should not happen");
            let console_channel =
                Bound::new(py, ConsoleChannel::py_new(py, py.None().bind(py), None))
                    .expect("this should not happen");

            let command = Command::py_new(
                &test_plugin(py).call0().expect("this should not happen"),
                pyshinqlx_test_support::command_names(PyString::intern(py, "cmd_name").as_any()),
                &capturing_hook
                    .getattr(intern!(py, "hook"))
                    .expect("could not get capturing hook"),
                0,
                PyList::new(
                    py,
                    [
                        chat_channel.to_owned().as_any(),
                        console_channel.to_owned().as_any(),
                    ],
                )
                .expect("this should not happen")
                .as_any(),
                py.None().bind(py),
                true,
                0,
                true,
                "",
            );
            assert!(command.is_ok_and(|cmd| {
                PyList::new(py, cmd.get_channels(py))
                    .expect("this should not happen")
                    .eq(PyList::new(
                        py,
                        [
                            chat_channel.to_owned().as_any(),
                            console_channel.to_owned().as_any(),
                        ],
                    )
                    .expect("this should not happen"))
                    .expect("this should not happen")
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn constructor_with_multiple_exclude_channels(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);

            let chat_channel = Bound::new(
                py,
                ChatChannel::py_new(py, "chat", "print \"{}\n\"\n", py.None().bind(py), None),
            )
            .expect("this should not happen");
            let console_channel =
                Bound::new(py, ConsoleChannel::py_new(py, py.None().bind(py), None))
                    .expect("this should not happen");

            let command = Command::py_new(
                &test_plugin(py).call0().expect("this should not happen"),
                pyshinqlx_test_support::command_names(PyString::intern(py, "cmd_name").as_any()),
                &capturing_hook
                    .getattr(intern!(py, "hook"))
                    .expect("could not get capturing hook"),
                0,
                py.None().bind(py),
                PyList::new(
                    py,
                    [
                        chat_channel.to_owned().as_any(),
                        console_channel.to_owned().as_any(),
                    ],
                )
                .expect("This should not happen")
                .as_any(),
                true,
                0,
                true,
                "",
            );
            assert!(command.is_ok_and(|cmd| {
                PyList::new(py, cmd.get_exclude_channels(py))
                    .expect("this should not happen")
                    .eq(PyList::new(
                        py,
                        [
                            chat_channel.to_owned().as_any(),
                            console_channel.to_owned().as_any(),
                        ],
                    )
                    .expect("this should not happen"))
                    .expect("this should not happen")
            }));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn command_can_be_traversed_for_garbage_collector(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);

            let chat_channel = Bound::new(
                py,
                ChatChannel::py_new(py, "chat", "print \"{}\n\"\n", py.None().bind(py), None),
            )
            .expect("this should not happen");
            let console_channel =
                Bound::new(py, ConsoleChannel::py_new(py, py.None().bind(py), None))
                    .expect("this should not happen");

            let command = Command::py_new(
                &test_plugin(py).call0().expect("this should not happen"),
                pyshinqlx_test_support::command_names(PyString::intern(py, "cmd_name").as_any()),
                &capturing_hook
                    .getattr(intern!(py, "hook"))
                    .expect("could not get capturing hook"),
                0,
                PyList::new(py, [chat_channel.into_any()])
                    .expect("this shold not happen")
                    .as_any(),
                PyList::new(py, [console_channel.into_any()])
                    .expect("this should not happen")
                    .as_any(),
                true,
                0,
                true,
                "",
            )
            .expect("this should not happen");
            let _py_command = Bound::new(py, command).expect("this should not happen");

            let result = py
                .import(intern!(py, "gc"))
                .and_then(|gc| gc.call_method0(intern!(py, "collect")));
            assert!(result.is_ok());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn execute_calls_handler(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let command = Command {
                plugin: test_plugin(py)
                    .call0()
                    .expect("this should not happen")
                    .unbind(),
                name: vec!["cmd".to_string()],
                handler: capturing_hook
                    .getattr(intern!(py, "hook"))
                    .expect("could not get capturing hook")
                    .unbind(),
                permission: 0,
                channels: vec![].into(),
                exclude_channels: vec![].into(),
                client_cmd_pass: false,
                client_cmd_perm: 0,
                prefix: false,
                usage: "".to_string(),
            };

            let result = Bound::new(py, command)
                .expect("this should not happen")
                .execute(
                    &Bound::new(py, pyshinqlx_test_support::default_test_player())
                        .expect("this should not happen"),
                    "cmd",
                    py.None().bind(py),
                );
            assert!(result.is_ok());
            let called = capturing_hook.call_method1(
                intern!(py, "assert_called_with"),
                (
                    pyshinqlx_test_support::default_test_player(),
                    ["cmd"],
                    py.None(),
                ),
            );
            assert!(called.is_ok(), "{called:?}");
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn execute_splits_the_message_at_any_whitespace(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let command = Command {
                plugin: test_plugin(py)
                    .call0()
                    .expect("this should not happen")
                    .unbind(),
                name: vec!["cmd".to_string()],
                handler: capturing_hook
                    .getattr(intern!(py, "hook"))
                    .expect("could not get capturing hook")
                    .unbind(),
                permission: 0,
                channels: vec![].into(),
                exclude_channels: vec![].into(),
                client_cmd_pass: false,
                client_cmd_perm: 0,
                prefix: false,
                usage: "".to_string(),
            };

            let result = Bound::new(py, command)
                .expect("this should not happen")
                .execute(
                    &Bound::new(py, pyshinqlx_test_support::default_test_player())
                        .expect("this should not happen"),
                    "cmd  first\tsecond \n third ",
                    py.None().bind(py),
                );
            assert!(result.is_ok());
            assert!(
                capturing_hook
                    .call_method1(
                        intern!(py, "assert_called_with"),
                        (
                            pyshinqlx_test_support::default_test_player(),
                            ["cmd", "first", "second", "third"],
                            py.None(),
                        )
                    )
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn execute_when_name_is_empty(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let command = Command {
                plugin: test_plugin(py)
                    .call0()
                    .expect("this should not happen")
                    .unbind(),
                name: vec![],
                handler: capturing_hook
                    .getattr(intern!(py, "hook"))
                    .expect("could not get capturing hook")
                    .unbind(),
                permission: 0,
                channels: vec![].into(),
                exclude_channels: vec![].into(),
                client_cmd_pass: false,
                client_cmd_perm: 0,
                prefix: false,
                usage: "".to_string(),
            };

            let result = Bound::new(py, command)
                .expect("this should not happen")
                .execute(
                    &Bound::new(py, pyshinqlx_test_support::default_test_player())
                        .expect("this should not happen"),
                    "cmd",
                    py.None().bind(py),
                );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyKeyError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligible_name_with_no_prefix(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin(py)
                        .call0()
                        .expect("this should not happen")
                        .unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 0,
                    channels: vec![].into(),
                    exclude_channels: vec![].into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 0,
                    prefix: false,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            assert!(command.is_eligible_name("cmd_name"));
            assert!(!command.is_eligible_name("unmatched_cmd_name"));
            assert!(!command.is_eligible_name("!cmd_name"));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligible_name_with_prefix(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_commandPrefix", "!"));
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin(py)
                        .call0()
                        .expect("this should not happen")
                        .unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 0,
                    channels: vec![].into(),
                    exclude_channels: vec![].into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 0,
                    prefix: true,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            assert!(!command.is_eligible_name("cmd_name"));
            assert!(!command.is_eligible_name("!unmatched_cmd_name"));
            assert!(command.is_eligible_name("!cmd_name"));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligilble_channel_when_none_are_configured(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin(py)
                        .call0()
                        .expect("this should not happen")
                        .unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 0,
                    channels: vec![].into(),
                    exclude_channels: vec![].into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 0,
                    prefix: true,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            let chat_channel = Bound::new(
                py,
                ChatChannel::py_new(py, "chat", "print \"{}\n\"\n", py.None().bind(py), None),
            )
            .expect("this should not happen");
            assert!(command.is_eligible_channel(chat_channel.as_any()));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligilble_channel_with_configured_allowed_channels(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let console_channel =
                Bound::new(py, ConsoleChannel::py_new(py, py.None().bind(py), None))
                    .expect("this should not happen");
            let chat_channel = Bound::new(
                py,
                ChatChannel::py_new(py, "chat", "print \"{}\n\"\n", py.None().bind(py), None),
            )
            .expect("this should not happen");
            let red_team_chat_channel = Bound::new(
                py,
                TeamChatChannel::py_new(
                    py,
                    "red",
                    "red_team",
                    "print \"{}\n\"\n",
                    py.None().bind(py),
                    None,
                ),
            )
            .expect("this should not happen");

            let capturing_hook = capturing_hook(py);
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin(py)
                        .call0()
                        .expect("this should not happen")
                        .unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 0,
                    channels: vec![
                        console_channel.to_owned().into_any().unbind(),
                        chat_channel.to_owned().into_any().unbind(),
                    ]
                    .into(),
                    exclude_channels: vec![].into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 0,
                    prefix: true,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            assert!(command.is_eligible_channel(chat_channel.as_any()));
            assert!(command.is_eligible_channel(console_channel.as_any()));
            assert!(!command.is_eligible_channel(red_team_chat_channel.as_any()));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligilble_channel_with_configured_allowed_and_exclude_channels(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let console_channel =
                Bound::new(py, ConsoleChannel::py_new(py, py.None().bind(py), None))
                    .expect("this should not happen");
            let chat_channel = Bound::new(
                py,
                TeamChatChannel::py_new(
                    py,
                    "all",
                    "chat",
                    "print \"{}\n\"\n",
                    py.None().bind(py),
                    None,
                ),
            )
            .expect("this should not happen");
            let red_team_chat_channel = Bound::new(
                py,
                TeamChatChannel::py_new(
                    py,
                    "red",
                    "red_team",
                    "print \"{}\n\"\n",
                    py.None().bind(py),
                    None,
                ),
            )
            .expect("this should not happen");
            let blue_team_chat_channel = Bound::new(
                py,
                TeamChatChannel::py_new(
                    py,
                    "blue",
                    "blue_team",
                    "print \"{}\n\"\n",
                    py.None().bind(py),
                    None,
                ),
            )
            .expect("this should not happen");

            let capturing_hook = capturing_hook(py);
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin(py)
                        .call0()
                        .expect("this should not happen")
                        .unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 0,
                    channels: vec![
                        console_channel.to_owned().into_any().unbind(),
                        chat_channel.to_owned().into_any().unbind(),
                    ]
                    .into(),
                    exclude_channels: vec![
                        red_team_chat_channel.to_owned().into_any().unbind(),
                        blue_team_chat_channel.to_owned().into_any().unbind(),
                    ]
                    .into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 0,
                    prefix: true,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            assert!(command.is_eligible_channel(chat_channel.as_any()));
            assert!(command.is_eligible_channel(console_channel.as_any()));
            assert!(!command.is_eligible_channel(red_team_chat_channel.as_any()));
            assert!(!command.is_eligible_channel(blue_team_chat_channel.as_any()));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligilble_player_for_regular_cmd_and_owner(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "1234567890"));
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin(py)
                        .call0()
                        .expect("this should not happen")
                        .unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 5,
                    channels: vec![].into(),
                    exclude_channels: vec![].into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 5,
                    prefix: true,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");

            assert!(command.is_eligible_player(&player, false));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligilble_player_for_client_cmd_and_owner(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "1234567890"));
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin(py).unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 5,
                    channels: vec![].into(),
                    exclude_channels: vec![].into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 5,
                    prefix: true,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");

            assert!(command.is_eligible_player(&player, true));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligilble_player_for_regular_cmd_with_configured_cvar(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(
            MemoryCvars::default()
                .with("qlx_perm_cmd_name", "0")
                .with("qlx_owner", "9876543210"),
        );
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin(py)
                        .call0()
                        .expect("this should not happen")
                        .unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 5,
                    channels: vec![].into(),
                    exclude_channels: vec![].into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 5,
                    prefix: true,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");

            assert!(command.is_eligible_player(&player, false));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligilble_player_for_regular_cmd_with_no_configured_cvar(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin(py)
                        .call0()
                        .expect("this should not happen")
                        .unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 0,
                    channels: vec![].into(),
                    exclude_channels: vec![].into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 0,
                    prefix: true,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");

            assert!(command.is_eligible_player(&player, false));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligilble_player_for_client_cmd_with_configured_cvar(_pyshinqlx_setup: ()) {
        let cmd_perm = c"0";
        let owner = c"9876543210";
        let raw_permission_cvar = cmd_perm.to_str().expect("test values are UTF-8");
        let raw_owner_cvar = owner.to_str().expect("test values are UTF-8");

        let _cvars = replace_cvars(
            MemoryCvars::default()
                .with("qlx_ccmd_perm_cmd_name", raw_permission_cvar)
                .with("qlx_owner", raw_owner_cvar),
        );
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin(py)
                        .call0()
                        .expect("this should not happen")
                        .unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 5,
                    channels: vec![].into(),
                    exclude_channels: vec![].into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 5,
                    prefix: true,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");

            assert!(command.is_eligible_player(&player, true));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligilble_player_for_client_cmd_with_no_configured_cvar(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin(py)
                        .call0()
                        .expect("this should not happen")
                        .unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 0,
                    channels: vec![].into(),
                    exclude_channels: vec![].into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 0,
                    prefix: true,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");

            assert!(command.is_eligible_player(&player, true));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligilble_player_for_regular_cmd_when_plugin_has_no_db(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let test_plugin = test_plugin(py);
            test_plugin
                .setattr("db", py.None())
                .expect("this should not happen");
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin
                        .call0()
                        .expect("this should not happen")
                        .unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 5,
                    channels: vec![].into(),
                    exclude_channels: vec![].into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 5,
                    prefix: true,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");

            assert!(!command.is_eligible_player(&player, false));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligilble_player_for_client_cmd_when_plugin_has_no_db(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let test_plugin = test_plugin(py);
            test_plugin
                .setattr("db", py.None())
                .expect("this should not happen");
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin
                        .call0()
                        .expect("this should not happen")
                        .unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 5,
                    channels: vec![].into(),
                    exclude_channels: vec![].into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 5,
                    prefix: true,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");

            assert!(!command.is_eligible_player(&player, true));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligilble_player_for_regular_cmd_when_plugin_db_returns_higher_permission(
        _pyshinqlx_setup: (),
    ) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let test_plugin = test_plugin_with_permission_db(py).expect("this should not happend");
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin
                        .call0()
                        .expect("this should not happen")
                        .unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 1,
                    channels: vec![].into(),
                    exclude_channels: vec![].into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 1,
                    prefix: true,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");

            assert!(command.is_eligible_player(&player, false));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligilble_player_for_regular_cmd_when_plugin_db_returns_lower_permission(
        _pyshinqlx_setup: (),
    ) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let test_plugin = test_plugin_with_permission_db(py).expect("this should not happend");
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin
                        .call0()
                        .expect("this should not happen")
                        .unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 3,
                    channels: vec![].into(),
                    exclude_channels: vec![].into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 3,
                    prefix: true,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");

            assert!(!command.is_eligible_player(&player, false));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligilble_player_for_client_cmd_when_plugin_db_returns_higher_permission(
        _pyshinqlx_setup: (),
    ) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let test_plugin = test_plugin_with_permission_db(py).expect("this should not happend");
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin
                        .call0()
                        .expect("this should not happen")
                        .unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 1,
                    channels: vec![].into(),
                    exclude_channels: vec![].into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 1,
                    prefix: true,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");

            assert!(command.is_eligible_player(&player, true));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_eligilble_player_for_client_cmd_when_plugin_db_returns_lower_permission(
        _pyshinqlx_setup: (),
    ) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        Python::attach(|py| {
            let capturing_hook = capturing_hook(py);
            let test_plugin = test_plugin_with_permission_db(py).expect("this should not happen");
            let command = Bound::new(
                py,
                Command {
                    plugin: test_plugin.unbind(),
                    name: vec!["cmd_name".into()],
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    permission: 3,
                    channels: vec![].into(),
                    exclude_channels: vec![].into(),
                    client_cmd_pass: false,
                    client_cmd_perm: 3,
                    prefix: true,
                    usage: "".to_string(),
                },
            )
            .expect("this should not happen");

            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");

            assert!(!command.is_eligible_player(&player, true));
        });
    }
}

#[allow(
    non_camel_case_types,
    reason = "the variants keep the PRI_* names of minqlx"
)]
pub(crate) enum CommandPriorities {
    PRI_HIGHEST,
    PRI_HIGH,
    PRI_NORMAL,
    PRI_LOW,
    PRI_LOWEST,
}

/// Holds all commands and executes them whenever we get input and should execute.
#[pyclass(module = "_commands", name = "CommandInvoker", frozen)]
pub(crate) struct CommandInvoker {
    commands: parking_lot::RwLock<[Vec<Py<Command>>; 5]>,
}

#[pymethods]
impl CommandInvoker {
    #[new]
    pub(crate) fn py_new() -> Self {
        Self {
            commands: parking_lot::RwLock::new([vec![], vec![], vec![], vec![], vec![]]),
        }
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        let Some(commands) = self.commands.try_read() else {
            return Ok(());
        };
        commands
            .iter()
            .flatten()
            .try_for_each(|cmd| visit.call(cmd))
    }

    fn __clear__(&self) {
        for prio_cmds in self.commands.write().iter_mut() {
            prio_cmds.clear();
        }
    }

    /// The commands configured in this CommandInvoker.
    #[getter(commands)]
    fn get_commands(slf: &Bound<'_, Self>) -> Vec<Command> {
        slf.get_commands()
    }

    /// Check if a command is already registered.
    fn is_registered(slf: &Bound<'_, Self>, command: &Bound<'_, Command>) -> bool {
        slf.is_registered(command)
    }

    /// Adds a command with the given priority.
    pub(crate) fn add_command(
        slf: &Bound<'_, Self>,
        command: &Bound<'_, Command>,
        priority: usize,
    ) -> PyResult<()> {
        slf.add_command(command, priority)
    }

    /// Removes a command that was added with `add_command`.
    pub(crate) fn remove_command(
        slf: &Bound<'_, Self>,
        command: &Bound<'_, Command>,
    ) -> PyResult<()> {
        slf.remove_command(command)
    }

    /// Checks all registered commands, and calls their `execute` function if they are eligible.
    pub(crate) fn handle_input(
        slf: &Bound<'_, Self>,
        player: &Bound<'_, Player>,
        msg: &str,
        channel: &Bound<'_, PyAny>,
    ) -> PyResult<bool> {
        slf.handle_input(player, msg, channel)
    }
}

pub(crate) trait CommandInvokerMethods {
    fn get_commands(&self) -> Vec<Command>;

    fn is_registered(&self, command: &Bound<'_, Command>) -> bool;

    fn add_command(&self, command: &Bound<'_, Command>, priority: usize) -> PyResult<()>;

    fn remove_command(&self, command: &Bound<'_, Command>) -> PyResult<()>;

    fn handle_input(
        &self,
        player: &Bound<'_, Player>,
        msg: &str,
        channel: &Bound<'_, PyAny>,
    ) -> PyResult<bool>;
}

impl CommandInvokerMethods for Bound<'_, CommandInvoker> {
    fn get_commands(&self) -> Vec<Command> {
        self.get()
            .commands
            .read()
            .iter()
            .flat_map(|cmds| {
                cmds.iter()
                    .map(|command| command.bind(self.py()).get().clone_ref(self.py()))
            })
            .collect()
    }

    fn is_registered(&self, command: &Bound<'_, Command>) -> bool {
        let borrowed_command = command.get();
        self.get().commands.read().iter().any(|prio_cmds| {
            prio_cmds.iter().any(|cmd| {
                let bound_cmd = cmd.bind(self.py()).get();
                same_names(&bound_cmd.name, &borrowed_command.name)
                    && bound_cmd
                        .handler
                        .bind(self.py())
                        .eq(borrowed_command.handler.bind(self.py()))
                        .unwrap_or(false)
            })
        })
    }

    fn add_command(&self, command: &Bound<'_, Command>, priority: usize) -> PyResult<()> {
        if self.is_registered(command) {
            cold_path();
            return Err(PyValueError::new_err(
                "Attempted to add an already registered command.",
            ));
        }
        let Some(mut commands) = self.get().commands.try_write() else {
            cold_path();
            return PyModule::from_code(
                self.py(),
                cr#"
import shinqlx


@shinqlx.next_frame
def add_command(cmd, priority):
    shinqlx.COMMANDS.add_command(cmd, priority)
        "#,
                c"",
                c"",
            )
            .and_then(|module| {
                module.call_method1(intern!(self.py(), "add_command"), (&command, priority))
            })
            .map(|_| ());
        };

        commands[priority].push(command.to_owned().unbind());
        Ok(())
    }

    fn remove_command(&self, command: &Bound<'_, Command>) -> PyResult<()> {
        if !self.is_registered(command) {
            cold_path();
            return Err(PyValueError::new_err(
                "Attempted to remove a command that was never added.",
            ));
        }

        let Some(mut commands) = self.get().commands.try_write() else {
            cold_path();
            return PyModule::from_code(
                self.py(),
                cr#"
import shinqlx


@shinqlx.next_frame
def remove_command(cmd):
    shinqlx.COMMANDS.remove_command(cmd)
        "#,
                c"",
                c"",
            )
            .and_then(|module| {
                module.call_method1(intern!(self.py(), "remove_command"), (command,))
            })
            .map(|_| ());
        };
        let borrowed_command = command.get();
        for prio_commands in commands.iter_mut() {
            prio_commands.retain(|cmd| {
                let bound_cmd = cmd.bind(self.py()).get();
                !same_names(&bound_cmd.name, &borrowed_command.name)
                    || bound_cmd
                        .handler
                        .bind(self.py())
                        .ne(borrowed_command.handler.bind(self.py()))
                        .unwrap_or(true)
            });
        }

        Ok(())
    }

    fn handle_input(
        &self,
        player: &Bound<'_, Player>,
        msg: &str,
        channel: &Bound<'_, PyAny>,
    ) -> PyResult<bool> {
        let Some(name) = msg
            .split_whitespace()
            .next()
            .map(|value| value.to_lowercase())
        else {
            cold_path();
            return Ok(false);
        };
        let Ok(channel_name) = channel
            .str()
            .map(|channel_name_str| channel_name_str.to_string())
        else {
            cold_path();
            return Ok(false);
        };
        let is_client_cmd = channel_name == "client_command";
        let mut pass_through = true;

        let Some(command_dispatcher) =
            EVENT_DISPATCHERS
                .load()
                .as_ref()
                .and_then(|event_dispatchers| {
                    event_dispatchers
                        .bind(self.py())
                        .get_item(intern!(self.py(), "command"))
                        .ok()
                })
        else {
            cold_path();
            return Err(PyEnvironmentError::new_err(
                "could not get access to command dispatcher",
            ));
        };

        let commands = self.get().commands.read();
        for priority_level in 0..commands.len() {
            for cmd in commands[priority_level].iter() {
                let bound_cmd = cmd.bind(self.py());
                if !bound_cmd.is_eligible_name(&name) {
                    continue;
                }
                if !bound_cmd.is_eligible_channel(channel) {
                    continue;
                }
                if !bound_cmd.is_eligible_player(player, is_client_cmd) {
                    continue;
                }

                if is_client_cmd {
                    pass_through = bound_cmd.get().client_cmd_pass;
                }

                let cmd_copy = bound_cmd.get().clone_ref(self.py());

                let dispatcher_result = CommandDispatcherMethods::dispatch(
                    command_dispatcher.cast()?,
                    &player.clone(),
                    &Bound::new(self.py(), cmd_copy)?,
                    msg,
                )?;
                if is_false(&dispatcher_result) {
                    return Ok(true);
                }
                tell_about_command(player.get().id, &bound_cmd.get().name, msg);

                let cmd_result = bound_cmd.execute(player, msg, channel)?;
                match cmd_result.extract::<PythonReturnCodes>() {
                    Ok(PythonReturnCodes::RET_NONE) => (),
                    Ok(PythonReturnCodes::RET_STOP) | Ok(PythonReturnCodes::RET_STOP_ALL) => {
                        return Ok(false);
                    }
                    Ok(PythonReturnCodes::RET_STOP_EVENT) => pass_through = false,
                    Ok(PythonReturnCodes::RET_USAGE) if !bound_cmd.get().usage.is_empty() => {
                        let usage_msg = format!("^7Usage: ^6{} {}", name, bound_cmd.get().usage);
                        channel.call_method1(intern!(self.py(), "reply"), (&usage_msg,))?;
                    }
                    _ => {
                        let cmd_handler_name = bound_cmd
                            .get()
                            .handler
                            .getattr(self.py(), intern!(self.py(), "__name__"))?;
                        warn!(
                            target: "shinqlx",
                            func = "handle_input";
                            "Command '{:?}' with handler '{}' returned an \
                            unknown return value: {cmd_result}",
                            bound_cmd.get().name,
                            cmd_handler_name.bind(self.py())
                        );
                    }
                }
            }

            if let Some(answer) = run_native_commands(
                self.py(),
                &NativeCall {
                    priority_level,
                    player,
                    msg,
                    channel,
                    channel_name: &channel_name,
                    command_dispatcher: &command_dispatcher,
                },
                &mut pass_through,
            )? {
                return Ok(answer);
            }
        }

        Ok(pass_through)
    }
}

/// What the commands without Python need to know about the call of the invoker.
struct NativeCall<'a, 'py> {
    priority_level: usize,
    player: &'a Bound<'py, Player>,
    msg: &'a str,
    channel: &'a Bound<'py, PyAny>,
    channel_name: &'a str,
    command_dispatcher: &'a Bound<'py, PyAny>,
}

/// Runs the commands that are registered without Python at one priority. The rules are those of the
/// domain; this only turns the Python objects of the call into the types of the domain.
fn run_native_commands(
    py: Python<'_>,
    call: &NativeCall<'_, '_>,
    pass_through: &mut bool,
) -> PyResult<Option<bool>> {
    let (Some(priority), Some(channel_kind)) = (
        Priority::from_index(call.priority_level),
        ChannelKind::from_name(call.channel_name),
    ) else {
        return Ok(None);
    };

    let failure = RefCell::new(None);
    let announce = |entry: &CommandEntry| match announce_command(py, call, entry) {
        Ok(allowed) => allowed,
        Err(err) => {
            *failure.borrow_mut() = Some(err);
            false
        }
    };
    let reply = |message: &str| {
        if let Err(err) = call.channel.call_method1(intern!(py, "reply"), (message,)) {
            log_exception(py, &err);
        }
    };

    let keep = || -> LaterReply {
        let channel = call.channel.clone().unbind();
        Arc::new(move |message: &str| {
            Python::attach(|py| {
                if let Err(err) = channel
                    .bind(py)
                    .call_method1(intern!(py, "reply"), (message,))
                {
                    log_exception(py, &err);
                }
            });
        })
    };

    let commands = composition::commands();
    let cvars = composition::cvars();
    let levels = composition::permission_levels();
    let result = CommandEnvironment {
        commands: commands.as_ref(),
        cvars: cvars.as_ref(),
        levels: levels.as_ref(),
    }
    .run_priority(
        priority,
        &CommandCall {
            caller: Caller {
                client_id: call.player.get().id,
                steam_id: call.player.get().steam_id,
            },
            channel: channel_kind,
            message: call.msg,
            reply: &reply,
            keep: Some(&keep),
        },
        pass_through,
        &announce,
    );

    failure.into_inner().map_or(Ok(result), Err)
}

/// Tells the plugins that the command is about to run, `false` if one of them stopped it. They get
/// a `Command` without plugin and handler, because there is no Python code behind it.
fn announce_command(
    py: Python<'_>,
    call: &NativeCall<'_, '_>,
    entry: &CommandEntry,
) -> PyResult<bool> {
    let spec = &entry.spec;
    let command = Command {
        plugin: py.None(),
        name: spec.names.clone(),
        handler: py.None(),
        permission: spec.permission,
        channels: parking_lot::RwLock::new(vec![]),
        exclude_channels: parking_lot::RwLock::new(vec![]),
        client_cmd_pass: spec.client_cmd_pass,
        client_cmd_perm: spec.client_cmd_perm,
        prefix: spec.prefix,
        usage: spec.usage.clone(),
    };

    let dispatcher_result = CommandDispatcherMethods::dispatch(
        call.command_dispatcher.cast()?,
        &call.player.clone(),
        &Bound::new(py, command)?,
        call.msg,
    )?;
    let allowed = !is_false(&dispatcher_result);
    if allowed {
        tell_about_command(call.player.get().id, &spec.names, call.msg);
    }
    Ok(allowed)
}

/// Lets the subscribers that are not Python watch a command that is about to run.
fn tell_about_command(caller_id: i32, names: &[String], message: &str) {
    let name = names.first().map_or("", String::as_str);
    composition::game_events().command(caller_id, name, message);
}

#[cfg(test)]
mod command_invoker_tests {

    use pretty_assertions::assert_eq;
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use pyo3::intern;
    use pyo3::types::PyDict;
    use rstest::rstest;

    use super::CommandPriorities;
    use crate::domain::client_commands::ClientCall;
    use crate::python::events::{
        CommandDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_test_support::capturing_hook;
    use crate::python::{
        ChatChannel, ClientCommandChannel, Command, CommandInvoker, CommandInvokerMethods,
        EVENT_DISPATCHERS, PythonReturnCodes, TeamChatChannel, pyshinqlx_test_support,
    };
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn emoty_command_invoker_has_empty_commands(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            assert!(command_invoker.get_commands().is_empty());
        })
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_registered_for_unregistered_command(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");

            let py_command = Bound::new(py, pyshinqlx_test_support::default_command(py))
                .expect("this should not happen");
            assert!(!command_invoker.is_registered(&py_command));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_registered_with_variations_of_registered_command(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            let py_command = Bound::new(py, pyshinqlx_test_support::default_command(py))
                .expect("this should not happen");
            command_invoker
                .add_command(&py_command, CommandPriorities::PRI_NORMAL as usize)
                .expect("this should not happen");

            let unregistered_command1 = Command {
                handler: py.None(),
                ..pyshinqlx_test_support::default_command(py)
            };
            let py_unregistered_command1 =
                Bound::new(py, unregistered_command1).expect("this should not happen");
            assert!(!command_invoker.is_registered(&py_unregistered_command1));

            let unregistered_command2 = Command {
                name: vec!["cmd_name".into(), "cmd_alias1".into(), "cmd_alias2".into()],
                ..pyshinqlx_test_support::default_command(py)
            };
            let py_unregistered_command2 =
                Bound::new(py, unregistered_command2).expect("this should not happen");
            assert!(!command_invoker.is_registered(&py_unregistered_command2));

            let unregistered_command3 = Command {
                name: vec!["mismatched_cmd_name".into()],
                ..pyshinqlx_test_support::default_command(py)
            };
            let py_unregistered_command3 =
                Bound::new(py, unregistered_command3).expect("this should not happen");
            assert!(!command_invoker.is_registered(&py_unregistered_command3));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn is_registered_for_registered_command(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            let py_command = Bound::new(py, pyshinqlx_test_support::default_command(py))
                .expect("this should not happen");
            command_invoker
                .add_command(&py_command, CommandPriorities::PRI_NORMAL as usize)
                .expect("this should not happen");

            assert!(command_invoker.is_registered(&py_command));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn add_command_adds_command(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            let py_command = Bound::new(py, pyshinqlx_test_support::default_command(py))
                .expect("this should not happen");

            let result =
                command_invoker.add_command(&py_command, CommandPriorities::PRI_NORMAL as usize);
            assert!(result.is_ok());
            assert!(
                command_invoker
                    .get_commands()
                    .first()
                    .is_some_and(|cmd| cmd.name[0] == "cmd_name")
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn add_command_for_already_added_command(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            let py_command = Bound::new(py, pyshinqlx_test_support::default_command(py))
                .expect("this should not happen");

            command_invoker
                .add_command(&py_command, CommandPriorities::PRI_NORMAL as usize)
                .expect("this should not happen");

            let result =
                command_invoker.add_command(&py_command, CommandPriorities::PRI_NORMAL as usize);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn remove_command_for_command_not_added(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            let py_command = Bound::new(py, pyshinqlx_test_support::default_command(py))
                .expect("this should not happen");

            let result = command_invoker.remove_command(&py_command);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn remove_command_removes_command(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            let py_command = Bound::new(py, pyshinqlx_test_support::default_command(py))
                .expect("this should not happen");

            command_invoker
                .add_command(&py_command, CommandPriorities::PRI_NORMAL as usize)
                .expect("this should not happen");

            let result = command_invoker.remove_command(&py_command);
            assert!(result.is_ok());
            assert!(command_invoker.get_commands().is_empty());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_input_for_empty_input(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");
            let chat_channel = Bound::new(
                py,
                ChatChannel::py_new(py, "chat", "print \"{}\n\"\n", py.None().bind(py), None),
            )
            .expect("this should not happen");

            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");

            let result = command_invoker.handle_input(&player, " ", chat_channel.as_any());
            assert!(result.is_ok_and(|value| !value));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_input_with_no_event_dispatcher(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");
            let chat_channel = Bound::new(
                py,
                ChatChannel::py_new(py, "chat", "print \"{}\n\"\n", py.None().bind(py), None),
            )
            .expect("this should not happen");

            EVENT_DISPATCHERS.store(None);

            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");

            let result = command_invoker.handle_input(&player, "cmd_name", chat_channel.as_any());
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_input_with_non_eligible_cmd_name(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");
            let chat_channel = Bound::new(
                py,
                ChatChannel::py_new(py, "chat", "print \"{}\n\"\n", py.None().bind(py), None),
            )
            .expect("this should not happen");

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<CommandDispatcher>())
                .expect("could not add command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let py_command = Bound::new(py, pyshinqlx_test_support::default_command(py))
                .expect("this should not happen");

            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            command_invoker
                .add_command(&py_command, CommandPriorities::PRI_NORMAL as usize)
                .expect("this should not happen");

            let result = command_invoker.handle_input(&player, "other_name", chat_channel.as_any());
            assert!(result.is_ok_and(|pass_through| pass_through));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_input_with_non_eligible_channel(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");
            let chat_channel = Bound::new(
                py,
                ChatChannel::py_new(py, "chat", "print \"{}\n\"\n", py.None().bind(py), None),
            )
            .expect("this should not happen");

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<CommandDispatcher>())
                .expect("could not add command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let py_command = Bound::new(py, pyshinqlx_test_support::default_command(py))
                .expect("this should not happen");

            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            command_invoker
                .add_command(&py_command, CommandPriorities::PRI_NORMAL as usize)
                .expect("this should not happen");

            let result = command_invoker.handle_input(&player, "cmd_name", chat_channel.as_any());
            assert!(result.is_ok_and(|pass_through| pass_through));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_input_with_non_eligible_player(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_commandPrefix", "!"));
        Python::attach(|py| {
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");
            let chat_channel = Bound::new(
                py,
                ChatChannel::py_new(py, "chat", "print \"{}\n\"\n", py.None().bind(py), None),
            )
            .expect("this should not happen");

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<CommandDispatcher>())
                .expect("could not add command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let py_command = Bound::new(py, pyshinqlx_test_support::default_command(py))
                .expect("this should not happen");

            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            command_invoker
                .add_command(&py_command, CommandPriorities::PRI_NORMAL as usize)
                .expect("this should not happen");

            let result = command_invoker.handle_input(&player, "cmd_name", chat_channel.as_any());
            assert!(result.is_ok_and(|pass_through| pass_through));
        });
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_input_for_client_cmd_with_pass_through(
        #[case] pass_through: bool,
        _pyshinqlx_setup: (),
    ) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        Python::attach(|py| {
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");
            let client_command_channel = Bound::new(
                py,
                ClientCommandChannel::py_new(py, player.get(), py.None().bind(py), None),
            )
            .expect("this should not happen");

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<CommandDispatcher>())
                .expect("could not add command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let capturing_hook = capturing_hook(py);
            let py_command = Bound::new(
                py,
                Command {
                    handler: capturing_hook
                        .getattr(intern!(py, "hook"))
                        .expect("could not get capturing hook")
                        .unbind(),
                    client_cmd_pass: pass_through,
                    prefix: false,
                    ..pyshinqlx_test_support::default_command(py)
                },
            )
            .expect("this should not happen");

            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            command_invoker
                .add_command(&py_command, CommandPriorities::PRI_NORMAL as usize)
                .expect("this should not happen");

            let result =
                command_invoker.handle_input(&player, "cmd_name", client_command_channel.as_any());
            assert!(result.is_ok_and(|actual_pass_through| actual_pass_through == pass_through));
            assert!(
                capturing_hook
                    .call_method1(intern!(py, "assert_called_with"), ("_", ["cmd_name"], "_"))
                    .is_ok()
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_input_when_event_dispatcher_returns_false(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default());
        Python::attach(|py| {
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");
            let client_command_channel = Bound::new(
                py,
                ClientCommandChannel::py_new(py, player.get(), py.None().bind(py), None),
            )
            .expect("this should not happen");

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<CommandDispatcher>())
                .expect("could not add command dispatcher");
            event_dispatcher
                .get_item(intern!(py, "command"))
                .and_then(|command_dispatcher| {
                    command_dispatcher.call_method1(
                        intern!(py, "add_hook"),
                        (
                            "asdf",
                            pyshinqlx_test_support::python_function_returning(
                                py,
                                &(PythonReturnCodes::RET_STOP_EVENT as i32),
                            ),
                            CommandPriorities::PRI_NORMAL as i32,
                        ),
                    )
                })
                .expect("could not add hook to vote dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let py_command = Bound::new(py, pyshinqlx_test_support::default_command(py))
                .expect("this should not happen");

            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            command_invoker
                .add_command(&py_command, CommandPriorities::PRI_NORMAL as usize)
                .expect("this should not happen");

            let result =
                command_invoker.handle_input(&player, "cmd_name", client_command_channel.as_any());
            assert!(result.is_ok_and(|pass_through| pass_through));
        });
    }

    #[rstest]
    #[case(PythonReturnCodes::RET_STOP, false)]
    #[case(PythonReturnCodes::RET_STOP_ALL, false)]
    #[case(PythonReturnCodes::RET_STOP_EVENT, false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_input_when_cmd_returns_various_values(
        #[case] return_code: PythonReturnCodes,
        #[case] expect_ok_value: bool,
        _pyshinqlx_setup: (),
    ) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        Python::attach(|py| {
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");
            let client_command_channel = Bound::new(
                py,
                ClientCommandChannel::py_new(py, player.get(), py.None().bind(py), None),
            )
            .expect("this should not happen");

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<CommandDispatcher>())
                .expect("could not add command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let handler =
                pyshinqlx_test_support::python_function_returning(py, &(return_code as i32));
            let command = Command {
                handler: handler.unbind(),
                prefix: false,
                ..pyshinqlx_test_support::default_command(py)
            };
            let py_command = Bound::new(py, command).expect("this should not happen");

            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            command_invoker
                .add_command(&py_command, CommandPriorities::PRI_NORMAL as usize)
                .expect("this should not happen");

            let result =
                command_invoker.handle_input(&player, "cmd_name", client_command_channel.as_any());
            assert!(result.is_ok_and(|pass_through| pass_through == expect_ok_value));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_input_for_non_usage_cmd_when_cmd_returns_usage_return(_pyshinqlx_setup: ()) {
        let clients = MemoryClientCommands::default().with_client(2);
        let _clients = replace_client_commands(clients.clone());
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        Python::attach(|py| {
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");
            let chat_channel = Bound::new(
                py,
                TeamChatChannel::py_new(
                    py,
                    "all",
                    "chat",
                    "print \"{}\n\"\n",
                    py.None().bind(py),
                    None,
                ),
            )
            .expect("this should not happen");

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<CommandDispatcher>())
                .expect("could not add command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let handler = pyshinqlx_test_support::python_function_returning(
                py,
                &(PythonReturnCodes::RET_USAGE as i32),
            );
            let command = Command {
                handler: handler.unbind(),
                prefix: false,
                ..pyshinqlx_test_support::default_command(py)
            };
            let py_command = Bound::new(py, command).expect("this should not happen");

            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            command_invoker
                .add_command(&py_command, CommandPriorities::PRI_NORMAL as usize)
                .expect("this should not happen");

            let result = command_invoker.handle_input(&player, "cmd_name", chat_channel.as_any());
            assert!(result.is_ok_and(|pass_through| pass_through));

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");
        });
        assert_eq!(clients.calls(), []);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_input_for_cmd_with_usage_when_cmd_returns_usage_return(_pyshinqlx_setup: ()) {
        let clients = MemoryClientCommands::default().with_client(2);
        let _clients = replace_client_commands(clients.clone());
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        Python::attach(|py| {
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");
            let chat_channel = Bound::new(
                py,
                TeamChatChannel::py_new(
                    py,
                    "all",
                    "chat",
                    "print \"{}\n\"\n",
                    py.None().bind(py),
                    None,
                ),
            )
            .expect("this should not happen");

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<CommandDispatcher>())
                .expect("could not add command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let handler = pyshinqlx_test_support::python_function_returning(
                py,
                &(PythonReturnCodes::RET_USAGE as i32),
            );
            let command = Command {
                handler: handler.unbind(),
                prefix: false,
                usage: "how to use me".to_string(),
                ..pyshinqlx_test_support::default_command(py)
            };
            let py_command = Bound::new(py, command).expect("this should not happen");

            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            command_invoker
                .add_command(&py_command, CommandPriorities::PRI_NORMAL as usize)
                .expect("this should not happen");

            let result = command_invoker.handle_input(&player, "cmd_name", chat_channel.as_any());
            assert!(result.is_ok_and(|pass_through| pass_through));

            pyshinqlx_test_support::run_all_frame_tasks(py).expect("this should not happen");
        });
        assert_eq!(
            clients.calls(),
            [ClientCall::ServerCommand {
                client_id: None,
                command: "print \"^7Usage: ^6cmd_name how to use me\n\"\n".to_owned()
            }]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn handle_input_when_handler_returns_unrecognize_return_code(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        Python::attach(|py| {
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");
            let chat_channel = Bound::new(
                py,
                TeamChatChannel::py_new(
                    py,
                    "all",
                    "chat",
                    "print \"{}\n\"\n",
                    py.None().bind(py),
                    None,
                ),
            )
            .expect("this should not happen");

            let event_dispatcher =
                Bound::new(py, EventDispatcherManager::default()).expect("this should not happen");
            event_dispatcher
                .add_dispatcher(&py.get_type::<CommandDispatcher>())
                .expect("could not add command dispatcher");
            EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

            let handler = pyshinqlx_test_support::python_function_returning(py, &PyDict::new(py));
            let command = Command {
                handler: handler.unbind(),
                prefix: false,
                ..pyshinqlx_test_support::default_command(py)
            };
            let py_command = Bound::new(py, command).expect("this should not happen");

            let command_invoker =
                Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            command_invoker
                .add_command(&py_command, CommandPriorities::PRI_NORMAL as usize)
                .expect("this should not happen");

            let result = command_invoker.handle_input(&player, "cmd_name", chat_channel.as_any());
            assert!(result.is_ok_and(|pass_through| pass_through));
        });
    }
}

#[cfg(test)]
mod command_python_interface_tests {
    use pyo3::intern;
    use pyo3::types::PyString;
    use rstest::rstest;

    use super::{Command, CommandInvoker, CommandPriorities};
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_test_support::RestoredAttribute;
    use crate::python::{CommandInvokerMethods, pyshinqlx_test_support};
    use crate::test_prelude::*;

    fn silent_command(py: Python<'_>) -> Bound<'_, Command> {
        Bound::new(
            py,
            Command {
                prefix: false,
                ..pyshinqlx_test_support::default_command(py)
            },
        )
        .expect("this should not happen")
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn command_exposes_its_channels(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let command = Bound::new(
                py,
                Command {
                    channels: vec![PyString::new(py, "chat").into_any().unbind()].into(),
                    exclude_channels: vec![
                        PyString::new(py, "red_team_chat").into_any().unbind(),
                        PyString::new(py, "blue_team_chat").into_any().unbind(),
                    ]
                    .into(),
                    ..pyshinqlx_test_support::default_command(py)
                },
            )
            .expect("this should not happen");

            assert!(
                command
                    .getattr("channels")
                    .and_then(|channels| channels.len())
                    .is_ok_and(|count| count == 1)
            );
            assert!(
                command
                    .getattr("exclude_channels")
                    .and_then(|channels| channels.len())
                    .is_ok_and(|count| count == 2)
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn command_clear_drops_its_channels(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let command = Bound::new(
                py,
                Command {
                    channels: vec![PyString::new(py, "chat").into_any().unbind()].into(),
                    exclude_channels: vec![PyString::new(py, "console").into_any().unbind()].into(),
                    ..pyshinqlx_test_support::default_command(py)
                },
            )
            .expect("this should not happen");

            command.get().__clear__();

            assert!(
                command
                    .getattr("channels")
                    .and_then(|channels| channels.len())
                    .is_ok_and(|count| count == 0)
            );
            assert!(
                command
                    .getattr("exclude_channels")
                    .and_then(|channels| channels.len())
                    .is_ok_and(|count| count == 0)
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn command_checks_eligibility_through_python(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let command = silent_command(py);

            assert!(
                command
                    .call_method1("is_eligible_name", ("cmd_name",))
                    .is_ok_and(|eligible| eligible.is_truthy().unwrap_or(false))
            );
            assert!(
                command
                    .call_method1("is_eligible_name", ("other",))
                    .is_ok_and(|eligible| !eligible.is_truthy().unwrap_or(true))
            );
            assert!(
                command
                    .call_method1("is_eligible_channel", (py.None(),))
                    .is_ok_and(|eligible| eligible.is_truthy().unwrap_or(false))
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn command_executes_through_python(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let command = silent_command(py);
            let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
                .expect("this should not happen");

            let result = command.call_method1("execute", (player, "cmd_name", py.None()));

            assert!(result.is_ok());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn command_invoker_is_managed_through_python(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let invoker = Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            let command = Bound::new(py, pyshinqlx_test_support::default_command(py))
                .expect("this should not happen");

            assert!(
                invoker
                    .getattr("commands")
                    .and_then(|commands| commands.len())
                    .is_ok_and(|count| count == 0)
            );
            assert!(
                invoker
                    .call_method1("is_registered", (&command,))
                    .is_ok_and(|registered| !registered.is_truthy().unwrap_or(true))
            );

            invoker
                .call_method1(
                    "add_command",
                    (&command, CommandPriorities::PRI_NORMAL as usize),
                )
                .expect("could not add command");
            assert!(
                invoker
                    .call_method1("is_registered", (&command,))
                    .is_ok_and(|registered| registered.is_truthy().unwrap_or(false))
            );
            assert!(
                invoker
                    .getattr("commands")
                    .and_then(|commands| commands.len())
                    .is_ok_and(|count| count == 1)
            );

            invoker
                .call_method1("remove_command", (&command,))
                .expect("could not remove command");
            assert!(
                invoker
                    .call_method1("is_registered", (&command,))
                    .is_ok_and(|registered| !registered.is_truthy().unwrap_or(true))
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn command_invoker_clear_drops_all_commands(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let invoker = Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            let command = Bound::new(py, pyshinqlx_test_support::default_command(py))
                .expect("this should not happen");
            invoker
                .call_method1(
                    "add_command",
                    (&command, CommandPriorities::PRI_NORMAL as usize),
                )
                .expect("could not add command");

            invoker.get().__clear__();

            assert!(
                invoker
                    .getattr("commands")
                    .and_then(|commands| commands.len())
                    .is_ok_and(|count| count == 0)
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn adding_a_command_while_the_list_is_in_use_defers_it_to_the_next_frame(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let shinqlx = py
                .import(intern!(py, "shinqlx"))
                .expect("no shinqlx module");
            let _restore_commands = RestoredAttribute::capture(shinqlx.as_any(), "COMMANDS");
            let invoker = Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            shinqlx
                .setattr(intern!(py, "COMMANDS"), &invoker)
                .expect("could not set COMMANDS");
            let command = Bound::new(py, pyshinqlx_test_support::default_command(py))
                .expect("this should not happen");

            let in_use = invoker.get().commands.read();
            let result = invoker.add_command(&command, CommandPriorities::PRI_NORMAL as usize);
            drop(in_use);

            assert!(result.is_ok());
            assert!(!invoker.is_registered(&command));
            pyshinqlx_test_support::run_all_frame_tasks(py).expect("could not run the frame tasks");
            assert!(invoker.is_registered(&command));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn removing_a_command_while_the_list_is_in_use_defers_it_to_the_next_frame(
        _pyshinqlx_setup: (),
    ) {
        Python::attach(|py| {
            let shinqlx = py
                .import(intern!(py, "shinqlx"))
                .expect("no shinqlx module");
            let _restore_commands = RestoredAttribute::capture(shinqlx.as_any(), "COMMANDS");
            let invoker = Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            shinqlx
                .setattr(intern!(py, "COMMANDS"), &invoker)
                .expect("could not set COMMANDS");
            let command = Bound::new(py, pyshinqlx_test_support::default_command(py))
                .expect("this should not happen");
            invoker
                .add_command(&command, CommandPriorities::PRI_NORMAL as usize)
                .expect("could not add command");

            let in_use = invoker.get().commands.read();
            let result = invoker.remove_command(&command);
            drop(in_use);

            assert!(result.is_ok());
            assert!(invoker.is_registered(&command));
            pyshinqlx_test_support::run_all_frame_tasks(py).expect("could not run the frame tasks");
            assert!(!invoker.is_registered(&command));
        });
    }
}

#[cfg(test)]
mod native_command_tests {
    use alloc::sync::Arc;

    use parking_lot::Mutex;
    use pretty_assertions::assert_eq;
    use pyo3::intern;
    use rstest::rstest;

    use super::CommandPriorities;
    use crate::composition;
    use crate::domain::commands::{CommandContext, CommandOutcome, CommandRegistry, CommandSpec};
    use crate::domain::permission_levels::memory::MemoryPermissionLevels;
    use crate::domain::priority::Priority;
    use crate::python::events::{
        CommandDispatcher, EventDispatcherManager, EventDispatcherManagerMethods,
    };
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_test_support::ReplacedGlobal;
    use crate::python::{
        COMMANDS, Command, CommandInvoker, CommandInvokerMethods, EVENT_DISPATCHERS,
        PythonReturnCodes, TeamChatChannel, pyshinqlx_test_support,
    };
    use crate::test_prelude::*;

    const PLAYER_STEAM_ID: i64 = 1_234_567_890;

    fn register(
        change: impl FnOnce(&mut CommandSpec),
        outcome: CommandOutcome,
    ) -> Arc<Mutex<usize>> {
        let ran = Arc::new(Mutex::new(0_usize));
        let counted = Arc::clone(&ran);
        let mut spec = CommandSpec::new(["cmd_name"]);
        spec.prefix = false;
        change(&mut spec);
        composition::commands()
            .register(
                spec,
                Arc::new(move |_: &CommandContext<'_>| {
                    *counted.lock() += 1;
                    outcome
                }),
            )
            .expect("this should not happen");
        ran
    }

    fn invoke(
        py: Python<'_>,
        python_command: Option<PythonReturnCodes>,
        event_hook: Option<PythonReturnCodes>,
    ) -> PyResult<bool> {
        let chat_channel = Bound::new(
            py,
            TeamChatChannel::py_new(
                py,
                "all",
                "chat",
                "print \"{}\n\"\n",
                py.None().bind(py),
                None,
            ),
        )?;
        invoke_in(py, python_command, event_hook, chat_channel.as_any())
    }

    fn invoke_in(
        py: Python<'_>,
        python_command: Option<PythonReturnCodes>,
        event_hook: Option<PythonReturnCodes>,
        channel: &Bound<'_, PyAny>,
    ) -> PyResult<bool> {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())?;

        let event_dispatcher = Bound::new(py, EventDispatcherManager::default())?;
        event_dispatcher.add_dispatcher(&py.get_type::<CommandDispatcher>())?;
        if let Some(code) = event_hook {
            event_dispatcher
                .get_item(intern!(py, "command"))?
                .call_method1(
                    intern!(py, "add_hook"),
                    (
                        "asdf",
                        pyshinqlx_test_support::python_function_returning(py, &(code as i32)),
                        CommandPriorities::PRI_NORMAL as i32,
                    ),
                )?;
        }
        EVENT_DISPATCHERS.store(Some(event_dispatcher.unbind().into()));

        let command_invoker = Bound::new(py, CommandInvoker::py_new())?;
        if let Some(code) = python_command {
            let command = Command {
                handler: pyshinqlx_test_support::python_function_returning(py, &(code as i32))
                    .unbind(),
                prefix: false,
                ..pyshinqlx_test_support::default_command(py)
            };
            command_invoker.add_command(
                &Bound::new(py, command)?,
                CommandPriorities::PRI_NORMAL as usize,
            )?;
        }

        command_invoker.handle_input(&player, "cmd_name", channel)
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_native_command_runs_when_it_is_called(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        let _commands = composition::replace_commands(CommandRegistry::default());
        let _levels = composition::replace_permission_levels(MemoryPermissionLevels::default());
        let ran = register(|_| (), CommandOutcome::Done);

        Python::attach(|py| {
            assert!(invoke(py, None, None).is_ok_and(|pass_through| pass_through));
        });

        assert_eq!(*ran.lock(), 1);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_native_command_can_answer_in_its_channel_after_it_is_done(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        let _commands = composition::replace_commands(CommandRegistry::default());
        let _levels = composition::replace_permission_levels(MemoryPermissionLevels::default());
        let kept = Arc::new(Mutex::new(None));
        let keeping = Arc::clone(&kept);
        let mut spec = CommandSpec::new(["cmd_name"]);
        spec.prefix = false;
        composition::commands()
            .register(
                spec,
                Arc::new(move |context: &CommandContext<'_>| {
                    *keeping.lock() = context.keep_reply();
                    CommandOutcome::Done
                }),
            )
            .expect("this should not happen");

        Python::attach(|py| {
            let channel = pyshinqlx_test_support::recording_channel_named(py, "chat");

            assert!(invoke_in(py, None, None, channel.as_any()).is_ok());
            assert_eq!(
                pyshinqlx_test_support::recorded_replies(&channel),
                Vec::<String>::new()
            );

            let later = kept
                .lock()
                .take()
                .expect("the command should have kept the channel");
            later("one minute later");
            assert_eq!(
                pyshinqlx_test_support::recorded_replies(&channel),
                ["one minute later"]
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn the_subscribers_see_a_native_command_that_is_about_to_run(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        let _commands = composition::replace_commands(CommandRegistry::default());
        let _levels = composition::replace_permission_levels(MemoryPermissionLevels::default());
        let events = MemoryGameEvents::default();
        let _events = composition::replace_game_events(events.clone());
        let _ran = register(|_| (), CommandOutcome::Done);

        Python::attach(|py| {
            assert!(invoke(py, None, None).is_ok_and(|pass_through| pass_through));
        });

        assert_eq!(
            events.events(),
            [GameEvent::Command {
                caller_id: 2,
                name: "cmd_name".to_owned(),
                message: "cmd_name".to_owned()
            }]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn the_subscribers_see_a_python_command_that_is_about_to_run(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        let _commands = composition::replace_commands(CommandRegistry::default());
        let _levels = composition::replace_permission_levels(MemoryPermissionLevels::default());
        let events = MemoryGameEvents::default();
        let _events = composition::replace_game_events(events.clone());

        Python::attach(|py| {
            assert!(
                invoke(py, Some(PythonReturnCodes::RET_NONE), None)
                    .is_ok_and(|pass_through| pass_through)
            );
        });

        assert_eq!(
            events.events(),
            [GameEvent::Command {
                caller_id: 2,
                name: "cmd_name".to_owned(),
                message: "cmd_name".to_owned()
            }]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn the_subscribers_do_not_see_a_command_that_a_plugin_stopped(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        let _commands = composition::replace_commands(CommandRegistry::default());
        let _levels = composition::replace_permission_levels(MemoryPermissionLevels::default());
        let events = MemoryGameEvents::default();
        let _events = composition::replace_game_events(events.clone());
        let _ran = register(|_| (), CommandOutcome::Done);

        Python::attach(|py| {
            assert!(
                invoke(py, None, Some(PythonReturnCodes::RET_STOP_EVENT))
                    .is_ok_and(|pass_through| pass_through)
            );
        });

        assert_eq!(events.events(), []);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_native_command_runs_after_the_python_commands_of_its_priority(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        let _commands = composition::replace_commands(CommandRegistry::default());
        let _levels = composition::replace_permission_levels(MemoryPermissionLevels::default());
        let ran = register(|_| (), CommandOutcome::Done);

        Python::attach(|py| {
            assert!(
                invoke(py, Some(PythonReturnCodes::RET_NONE), None)
                    .is_ok_and(|pass_through| pass_through)
            );
        });

        assert_eq!(*ran.lock(), 1);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_python_command_can_stop_the_native_commands_of_a_lower_priority(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        let _commands = composition::replace_commands(CommandRegistry::default());
        let _levels = composition::replace_permission_levels(MemoryPermissionLevels::default());
        let ran = register(|spec| spec.priority = Priority::Low, CommandOutcome::Done);

        Python::attach(|py| {
            assert!(
                invoke(py, Some(PythonReturnCodes::RET_STOP), None)
                    .is_ok_and(|pass_through| !pass_through)
            );
        });

        assert_eq!(*ran.lock(), 0);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_native_command_can_keep_the_event_from_the_game(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        let _commands = composition::replace_commands(CommandRegistry::default());
        let _levels = composition::replace_permission_levels(MemoryPermissionLevels::default());
        let ran = register(
            |spec| spec.priority = Priority::Highest,
            CommandOutcome::StopEvent,
        );

        Python::attach(|py| {
            assert!(
                invoke(py, Some(PythonReturnCodes::RET_NONE), None)
                    .is_ok_and(|pass_through| !pass_through)
            );
        });

        assert_eq!(*ran.lock(), 1);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_native_command_can_stop_the_others_and_the_event(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        let _commands = composition::replace_commands(CommandRegistry::default());
        let _levels = composition::replace_permission_levels(MemoryPermissionLevels::default());
        let ran = register(|_| (), CommandOutcome::StopAll);
        let lower = register(|spec| spec.priority = Priority::Low, CommandOutcome::Done);

        Python::attach(|py| {
            assert!(invoke(py, None, None).is_ok_and(|pass_through| !pass_through));
        });

        assert_eq!(*ran.lock(), 1);
        assert_eq!(*lower.lock(), 0);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_native_command_can_stop_the_others_and_let_the_event_go_on(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        let _commands = composition::replace_commands(CommandRegistry::default());
        let _levels = composition::replace_permission_levels(MemoryPermissionLevels::default());
        let ran = register(|_| (), CommandOutcome::Stop);
        let lower = register(|spec| spec.priority = Priority::Low, CommandOutcome::Done);

        Python::attach(|py| {
            assert!(invoke(py, None, None).is_ok_and(|pass_through| pass_through));
        });

        assert_eq!(*ran.lock(), 1);
        assert_eq!(*lower.lock(), 0);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn the_plugins_can_stop_a_native_command_with_the_command_event(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        let _commands = composition::replace_commands(CommandRegistry::default());
        let _levels = composition::replace_permission_levels(MemoryPermissionLevels::default());
        let ran = register(|_| (), CommandOutcome::Done);

        Python::attach(|py| {
            assert!(
                invoke(py, None, Some(PythonReturnCodes::RET_STOP_EVENT))
                    .is_ok_and(|pass_through| pass_through)
            );
        });

        assert_eq!(*ran.lock(), 0);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_player_without_the_permission_does_not_run_a_native_command(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        let _commands = composition::replace_commands(CommandRegistry::default());
        let _levels = composition::replace_permission_levels(MemoryPermissionLevels::default());
        let ran = register(|spec| spec.permission = 3, CommandOutcome::Done);

        Python::attach(|py| {
            assert!(invoke(py, None, None).is_ok_and(|pass_through| pass_through));
        });

        assert_eq!(*ran.lock(), 0);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn the_listing_of_the_plugin_commands_names_the_native_commands(_pyshinqlx_setup: ()) {
        let _commands = composition::replace_commands(CommandRegistry::default());
        let _ran = register(
            |spec| {
                spec.names.push("alias".to_owned());
                spec.permission = 2;
                spec.usage = "<player>".to_owned();
            },
            CommandOutcome::Done,
        );

        let entries = super::plugin_command_entries();

        let native = entries
            .iter()
            .filter(|entry| entry.plugin == "native")
            .map(|entry| (entry.name.as_str(), entry.permission, entry.usage.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(
            native,
            [("cmd_name", 2, "<player>"), ("alias", 2, "<player>")]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn the_listing_has_the_python_commands_before_the_native_ones(_pyshinqlx_setup: ()) {
        let _commands = composition::replace_commands(CommandRegistry::default());
        let _ran = register(|_| (), CommandOutcome::Done);

        let entries = Python::attach(|py| {
            let invoker = Bound::new(py, CommandInvoker::py_new()).expect("this should not happen");
            invoker
                .add_command(
                    &Bound::new(py, pyshinqlx_test_support::default_command(py))
                        .expect("this should not happen"),
                    CommandPriorities::PRI_NORMAL as usize,
                )
                .expect("this should not happen");
            let _invoker = ReplacedGlobal::new(&COMMANDS, Some(invoker.unbind()));

            super::plugin_command_entries()
        });

        let plugins = entries
            .iter()
            .map(|entry| entry.plugin.as_str())
            .collect::<Vec<_>>();
        assert_eq!(plugins.len(), 2);
        assert_ne!(plugins[0], "native");
        assert_eq!(plugins[1], "native");
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn a_player_with_the_permission_runs_a_native_command(_pyshinqlx_setup: ()) {
        let _cvars = replace_cvars(MemoryCvars::default().with("qlx_owner", "9876543210"));
        let _commands = composition::replace_commands(CommandRegistry::default());
        let _levels = composition::replace_permission_levels(
            MemoryPermissionLevels::default().with_level(PLAYER_STEAM_ID, 3),
        );
        let ran = register(|spec| spec.permission = 3, CommandOutcome::Done);

        Python::attach(|py| {
            assert!(invoke(py, None, None).is_ok_and(|pass_through| pass_through));
        });

        assert_eq!(*ran.lock(), 1);
    }
}

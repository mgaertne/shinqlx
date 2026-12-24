use super::super::target::{Resolution, Target};
use super::super::{target, tell};
use crate::python::prelude::*;
use crate::python::{AbstractChannel, Player};

pub(super) enum Lookup<'py> {
    Found(Bound<'py, Player>),
    Finished(Option<i32>),
}

/// Where an invalid ID is reported.
#[derive(Clone, Copy)]
pub(super) enum ReportTo {
    /// In a private message to the caller.
    Caller,
    /// In the channel the command came from.
    Channel,
}

pub(super) fn lookup_player<'py>(
    caller: &Bound<'py, Player>,
    channel: &Bound<'py, AbstractChannel>,
    text: &str,
    invalid: &str,
    report_to: ReportTo,
) -> PyResult<Lookup<'py>> {
    match target::resolve_text(caller.py(), caller, text)? {
        Resolution::Target(Target::Player(_, player)) => Ok(Lookup::Found(player)),
        Resolution::Reported => target::stop_all().map(Lookup::Finished),
        Resolution::Target(_) | Resolution::UnknownClientId => match report_to {
            ReportTo::Caller => {
                tell(caller, invalid)?;
                target::stop_all().map(Lookup::Finished)
            }
            ReportTo::Channel => target::reply(channel, invalid).map(Lookup::Finished),
        },
    }
}

pub(super) fn act_on_player<'py>(
    caller: &Bound<'py, Player>,
    msg: &[String],
    channel: &Bound<'py, AbstractChannel>,
    action: impl FnOnce(&Bound<'py, Player>) -> PyResult<()>,
) -> PyResult<Option<i32>> {
    let Some(ident) = msg.get(1) else {
        return target::usage();
    };
    match lookup_player(caller, channel, ident, "Invalid ID.", ReportTo::Channel)? {
        Lookup::Found(player) => action(&player).map(|()| None),
        Lookup::Finished(code) => Ok(code),
    }
}

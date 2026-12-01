//! Work beside the user interface.

use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

use eframe::egui;

/// Work on a thread of its own whose result is asked for in every frame.
pub(crate) struct Task<T>(Receiver<T>);

/// How far a task is.
pub(crate) enum Progress<T> {
    Running,
    Done(T),
    /// The thread ended without a result.
    Failed,
}

impl<T: Send + 'static> Task<T> {
    /// Starts the work and repaints the window when it is done.
    pub(crate) fn spawn(
        context: &egui::Context,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Self {
        let (sender, receiver) = mpsc::channel();
        let context = context.clone();
        thread::spawn(move || {
            // Nobody waits any more if another task took the place of this one.
            drop(sender.send(work()));
            context.request_repaint();
        });
        Self(receiver)
    }

    pub(crate) fn progress(&self) -> Progress<T> {
        match self.0.try_recv() {
            Ok(result) => Progress::Done(result),
            Err(TryRecvError::Empty) => Progress::Running,
            Err(TryRecvError::Disconnected) => Progress::Failed,
        }
    }
}

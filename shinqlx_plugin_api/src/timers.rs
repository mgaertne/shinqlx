//! Timers for a plugin, run by the frame of the game.
//!
//! A plugin owns a [`Timers`], schedules tasks with [`after`](Timers::after) and
//! [`every`](Timers::every), and runs the ones that are due from its
//! [`frame`](crate::Plugin::frame):
//!
//! ```
//! use core::time::Duration;
//! use shinqlx_plugin_api::{Host, Plugin, Timers};
//!
//! #[derive(Default)]
//! struct Announcer {
//!     timers: Timers,
//! }
//!
//! impl Plugin for Announcer {
//!     fn name(&self) -> &str {
//!         "announcer"
//!     }
//!
//!     fn init(&self, _host: &dyn Host) {
//!         self.timers.every(Duration::from_secs(300), |host| {
//!             let _ = host.broadcast("print \"Have fun!\n\"");
//!         });
//!     }
//!
//!     fn frame(&self, host: &dyn Host) {
//!         self.timers.run(host);
//!     }
//! }
//! ```

use alloc::sync::Arc;
use core::time::Duration;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;
use std::{io, thread};

use crate::host::Host;

type Once = Box<dyn FnOnce(&dyn Host) + Send>;
type Repeated = Box<dyn FnMut(&dyn Host) + Send>;

enum Task {
    Once(Once),
    Every { interval: Duration, run: Repeated },
}

struct Scheduled {
    due: Instant,
    task: Task,
}

/// The tasks of a plugin that wait for their time.
#[derive(Default)]
pub struct Timers {
    scheduled: Mutex<Vec<Scheduled>>,
}

impl core::fmt::Debug for Timers {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Timers")
            .field("waiting", &self.len())
            .finish()
    }
}

impl Timers {
    fn scheduled(&self) -> MutexGuard<'_, Vec<Scheduled>> {
        self.scheduled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs the task once, after the delay.
    pub fn after(&self, delay: Duration, task: impl FnOnce(&dyn Host) + Send + 'static) {
        self.push(Instant::now() + delay, Task::Once(Box::new(task)));
    }

    /// Runs the task again and again, with the interval between two runs, the first one after the
    /// interval.
    pub fn every(&self, interval: Duration, task: impl FnMut(&dyn Host) + Send + 'static) {
        self.push(
            Instant::now() + interval,
            Task::Every {
                interval,
                run: Box::new(task),
            },
        );
    }

    /// Does the work on a thread of its own and runs `done` with its result in the first frame
    /// after the work is finished, on the thread of the game.
    ///
    /// The work must not touch the host: the engine is not made for more than one thread. A thread
    /// whose work panics never calls `done`.
    ///
    /// ```
    /// use std::sync::Arc;
    /// use std::thread;
    /// use std::time::Duration;
    ///
    /// use shinqlx_plugin_api::testing::MemoryHost;
    /// use shinqlx_plugin_api::{Host, Timers};
    ///
    /// let timers = Arc::new(Timers::default());
    /// let host = MemoryHost::default();
    ///
    /// timers
    ///     .background(
    ///         || (1..=100).sum::<u32>(),
    ///         |host, sum| {
    ///             let _ = host.print(&format!("the sum is {sum}"));
    ///         },
    ///     )
    ///     .expect("the system starts the thread");
    ///
    /// // The frame of the game, which a plugin does not run itself, hands the result on.
    /// for _ in 0..1000 {
    ///     timers.run(&host);
    ///     if !host.printed().is_empty() {
    ///         break;
    ///     }
    ///     thread::sleep(Duration::from_millis(1));
    /// }
    /// assert_eq!(host.printed(), ["the sum is 5050"]);
    /// ```
    ///
    /// # Errors
    ///
    /// Answers the error of the system if it cannot start the thread.
    pub fn background<R: Send + 'static>(
        self: &Arc<Self>,
        work: impl FnOnce() -> R + Send + 'static,
        done: impl FnOnce(&dyn Host, R) + Send + 'static,
    ) -> io::Result<()> {
        let timers = Arc::clone(self);
        thread::Builder::new()
            .name("plugin-background".to_owned())
            .spawn(move || {
                let result = work();
                timers.after(Duration::ZERO, move |host| done(host, result));
            })
            .map(drop)
    }

    fn push(&self, due: Instant, task: Task) {
        self.scheduled().push(Scheduled { due, task });
    }

    /// Runs the tasks that are due now, the oldest first.
    pub fn run(&self, host: &dyn Host) {
        self.run_at(host, Instant::now());
    }

    fn run_at(&self, host: &dyn Host, now: Instant) {
        let mut due = {
            let mut scheduled = self.scheduled();
            let (due, waiting) = core::mem::take(&mut *scheduled)
                .into_iter()
                .partition::<Vec<_>, _>(|entry| entry.due <= now);
            *scheduled = waiting;
            due
        };
        due.sort_by_key(|entry| entry.due);

        for entry in due {
            match entry.task {
                Task::Once(task) => task(host),
                Task::Every { interval, mut run } => {
                    run(host);
                    self.push(now + interval, Task::Every { interval, run });
                }
            }
        }
    }

    /// Drops all the tasks that wait.
    pub fn clear(&self) {
        self.scheduled().clear();
    }

    /// How many tasks wait.
    #[must_use]
    pub fn len(&self) -> usize {
        self.scheduled().len()
    }

    /// Whether no task waits.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.scheduled().is_empty()
    }
}

#[cfg(test)]
mod timers_tests {
    use alloc::sync::Arc;
    use core::time::Duration;
    use std::sync::{Mutex, mpsc};
    use std::thread;
    use std::time::Instant;

    use pretty_assertions::assert_eq;

    use super::Timers;
    use crate::testing::MemoryHost;

    fn recording() -> (Arc<Mutex<Vec<&'static str>>>, impl Fn(&'static str) + Clone) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&log);
        (log, move |name| sink.lock().expect("lock").push(name))
    }

    #[test]
    fn a_task_runs_once_after_its_delay() {
        let host = MemoryHost::default();
        let timers = Timers::default();
        let (log, note) = recording();
        timers.after(Duration::from_secs(5), move |_| note("late"));
        let start = Instant::now();

        timers.run_at(&host, start + Duration::from_secs(1));
        assert_eq!(*log.lock().expect("lock"), Vec::<&str>::new());
        timers.run_at(&host, start + Duration::from_secs(6));
        timers.run_at(&host, start + Duration::from_secs(60));

        assert_eq!(*log.lock().expect("lock"), ["late"]);
        assert!(timers.is_empty());
    }

    #[test]
    fn the_result_of_a_thread_arrives_in_a_frame_on_the_calling_thread() {
        let host = MemoryHost::default();
        let timers = Arc::new(Timers::default());
        let game = thread::current().id();
        let (sender, receiver) = mpsc::channel();
        let (work_sender, work_receiver) = mpsc::channel();

        timers
            .background(
                move || {
                    work_sender.send(thread::current().id()).expect("send");
                    6 * 7
                },
                move |_, answer| {
                    sender.send((answer, thread::current().id())).expect("send");
                },
            )
            .expect("the thread should start");
        let worker = work_receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("the work should run");
        while timers.is_empty() {
            thread::yield_now();
        }

        assert_eq!(receiver.try_recv().ok(), None);
        timers.run(&host);
        assert_eq!(receiver.try_recv().ok(), Some((42, game)));
        assert!(worker != game);
    }

    #[test]
    fn a_repeating_task_runs_again_after_its_interval() {
        let host = MemoryHost::default();
        let timers = Timers::default();
        let (log, note) = recording();
        timers.every(Duration::from_secs(10), move |_| note("tick"));
        let start = Instant::now();

        timers.run_at(&host, start + Duration::from_secs(11));
        timers.run_at(&host, start + Duration::from_secs(15));
        timers.run_at(&host, start + Duration::from_secs(22));

        assert_eq!(*log.lock().expect("lock"), ["tick", "tick"]);
        assert_eq!(timers.len(), 1);
    }

    #[test]
    fn the_tasks_that_are_due_run_in_the_order_of_their_time() {
        let host = MemoryHost::default();
        let timers = Timers::default();
        let (log, note) = recording();
        let (first, second) = (note.clone(), note);
        timers.after(Duration::from_secs(2), move |_| second("second"));
        timers.after(Duration::from_secs(1), move |_| first("first"));

        timers.run_at(&host, Instant::now() + Duration::from_secs(5));

        assert_eq!(*log.lock().expect("lock"), ["first", "second"]);
    }

    #[test]
    fn a_task_gets_the_host_and_may_schedule_another() {
        let host = MemoryHost::default();
        let timers = Arc::new(Timers::default());
        let again = Arc::clone(&timers);
        timers.after(Duration::ZERO, move |host| {
            let _ = host.print("one");
            again.after(Duration::ZERO, |host| {
                let _ = host.print("two");
            });
        });
        let later = Instant::now() + Duration::from_secs(1);

        timers.run_at(&host, later);
        assert_eq!(host.printed(), ["one"]);
        timers.run_at(&host, later + Duration::from_secs(1));

        assert_eq!(host.printed(), ["one", "two"]);
    }

    #[test]
    fn cleared_timers_do_not_run() {
        let host = MemoryHost::default();
        let timers = Timers::default();
        let (log, note) = recording();
        timers.after(Duration::ZERO, move |_| note("never"));

        timers.clear();
        timers.run_at(&host, Instant::now() + Duration::from_secs(1));

        assert_eq!(*log.lock().expect("lock"), Vec::<&str>::new());
        assert_eq!(format!("{timers:?}"), "Timers { waiting: 0 }");
    }

    #[test]
    fn run_uses_the_clock() {
        let host = MemoryHost::default();
        let timers = Timers::default();
        timers.after(Duration::ZERO, |host| {
            let _ = host.print("now");
        });

        timers.run(&host);

        assert_eq!(host.printed(), ["now"]);
    }
}

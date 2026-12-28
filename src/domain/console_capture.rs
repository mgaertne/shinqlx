//! Catches what the server prints on its console while a command runs, so that a plugin can read
//! the answer of the command.

use core::mem;

use parking_lot::Mutex;

/// The text that the console printed while a command ran.
///
/// The hub records every line that was printed and not vetoed by a subscriber, as the redirection
/// of the Python plugins does. Only one command is caught at a time: a command that runs inside
/// another one and is caught itself keeps its output away from the outer one.
#[derive(Debug, Default)]
pub(crate) struct ConsoleCapture {
    buffer: Mutex<Option<String>>,
}

impl ConsoleCapture {
    /// Adds the text to what is caught, if a command is being caught.
    pub(crate) fn record(&self, text: &str) {
        if let Some(buffer) = self.buffer.lock().as_mut() {
            buffer.push_str(text);
        }
    }

    /// Runs the closure and gives its result together with what the console printed meanwhile.
    pub(crate) fn capture<R>(&self, run: impl FnOnce() -> R) -> (R, String) {
        let outer = self.buffer.lock().replace(String::new());
        let result = run();
        let caught = mem::replace(&mut *self.buffer.lock(), outer);
        (result, caught.unwrap_or_default())
    }
}

#[cfg(test)]
mod console_capture_tests {
    use pretty_assertions::assert_eq;

    use super::ConsoleCapture;

    #[test]
    fn what_is_printed_while_the_command_runs_is_caught() {
        let capture = ConsoleCapture::default();

        let (result, caught) = capture.capture(|| {
            capture.record("first\n");
            capture.record("second\n");
            42
        });

        assert_eq!(result, 42);
        assert_eq!(caught, "first\nsecond\n");
    }

    #[test]
    fn what_is_printed_outside_of_a_command_is_not_kept() {
        let capture = ConsoleCapture::default();

        capture.record("before\n");
        let (_, caught) = capture.capture(|| capture.record("during\n"));
        capture.record("after\n");

        assert_eq!(caught, "during\n");
        let (_, next) = capture.capture(|| ());
        assert_eq!(next, "");
    }

    #[test]
    fn a_command_inside_another_one_keeps_the_outer_output_apart() {
        let capture = ConsoleCapture::default();

        let (inner, outer) = capture.capture(|| {
            capture.record("outer 1\n");
            let (_, inner) = capture.capture(|| capture.record("inner\n"));
            capture.record("outer 2\n");
            inner
        });

        assert_eq!(inner, "inner\n");
        assert_eq!(outer, "outer 1\nouter 2\n");
    }
}

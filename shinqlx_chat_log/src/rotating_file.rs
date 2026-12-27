//! A text file that is rotated by its size, with the names of the rotated files that the server
//! uses for its own logs: `chat.log.1` is the newest, `chat.log.<count>` the oldest.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The file that is written to, and what it takes to rotate it.
#[derive(Debug)]
pub struct RotatingFile {
    path: PathBuf,
    max_size: u64,
    count: u32,
    file: File,
    size: u64,
}

fn numbered(path: &Path, number: u32) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{number}"));
    PathBuf::from(name)
}

fn open_for_appending(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

impl RotatingFile {
    /// Opens the file for appending and creates its directory. It is rotated before a line that
    /// would grow it beyond `max_size` bytes (`0` for never); `count` rotated files are kept, none
    /// if it is `0`.
    ///
    /// # Errors
    ///
    /// The error of the file system if the directory or the file cannot be created.
    pub fn open(path: &Path, max_size: u64, count: u32) -> io::Result<Self> {
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory)?;
        }
        let file = open_for_appending(path)?;
        let size = file.metadata()?.len();
        Ok(Self {
            path: path.to_owned(),
            max_size,
            count,
            file,
            size,
        })
    }

    /// Appends the text, and rotates the file first if the text does not fit anymore.
    ///
    /// # Errors
    ///
    /// The error of the file system if the file cannot be rotated or written.
    pub fn append(&mut self, text: &str) -> io::Result<()> {
        let length = u64::try_from(text.len()).unwrap_or(u64::MAX);
        if self.max_size > 0 && self.size > 0 && self.size.saturating_add(length) > self.max_size {
            self.rotate()?;
        }
        self.file.write_all(text.as_bytes())?;
        self.size = self.size.saturating_add(length);
        Ok(())
    }

    fn rotate(&mut self) -> io::Result<()> {
        if self.count == 0 {
            self.file = File::create(&self.path)?;
        } else {
            let _ = fs::remove_file(numbered(&self.path, self.count));
            for number in (1..self.count).rev() {
                let from = numbered(&self.path, number);
                if from.exists() {
                    fs::rename(&from, numbered(&self.path, number + 1))?;
                }
            }
            fs::rename(&self.path, numbered(&self.path, 1))?;
            self.file = open_for_appending(&self.path)?;
        }
        self.size = 0;
        Ok(())
    }
}

#[cfg(test)]
mod rotating_file_tests {
    use std::fs;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{RotatingFile, numbered};

    #[test]
    #[cfg_attr(miri, ignore = "touches the file system")]
    fn a_new_file_is_created_with_its_directory_and_appended_to() {
        let root = tempfile::tempdir().expect("could not make a temporary directory");
        let path = root.path().join("chatlogs").join("chat.log");

        let mut file = RotatingFile::open(&path, 0, 3).expect("could not open the file");
        file.append("one\n").expect("could not write");
        file.append("two\n").expect("could not write");

        assert_eq!(
            fs::read_to_string(&path).expect("could not read"),
            "one\ntwo\n"
        );
    }

    #[test]
    #[cfg_attr(miri, ignore = "touches the file system")]
    fn an_existing_file_is_continued() {
        let root = tempfile::tempdir().expect("could not make a temporary directory");
        let path = root.path().join("chat.log");
        fs::write(&path, "old\n").expect("could not write");

        let mut file = RotatingFile::open(&path, 0, 3).expect("could not open the file");
        file.append("new\n").expect("could not write");

        assert_eq!(
            fs::read_to_string(&path).expect("could not read"),
            "old\nnew\n"
        );
    }

    #[test]
    #[cfg_attr(miri, ignore = "touches the file system")]
    fn the_file_is_rotated_before_a_line_that_does_not_fit() {
        let root = tempfile::tempdir().expect("could not make a temporary directory");
        let path = root.path().join("chat.log");

        let mut file = RotatingFile::open(&path, 10, 2).expect("could not open the file");
        for line in ["aaaa\n", "bbbb\n", "cccc\n", "dddd\n", "eeee\n"] {
            file.append(line).expect("could not write");
        }

        assert_eq!(fs::read_to_string(&path).expect("could not read"), "eeee\n");
        assert_eq!(
            fs::read_to_string(numbered(&path, 1)).expect("could not read"),
            "cccc\ndddd\n"
        );
        assert_eq!(
            fs::read_to_string(numbered(&path, 2)).expect("could not read"),
            "aaaa\nbbbb\n"
        );
        assert!(!numbered(&path, 3).exists());
    }

    #[test]
    #[cfg_attr(miri, ignore = "touches the file system")]
    fn without_rotated_files_the_file_starts_again() {
        let root = tempfile::tempdir().expect("could not make a temporary directory");
        let path = root.path().join("chat.log");

        let mut file = RotatingFile::open(&path, 6, 0).expect("could not open the file");
        file.append("aaaa\n").expect("could not write");
        file.append("bbbb\n").expect("could not write");

        assert_eq!(fs::read_to_string(&path).expect("could not read"), "bbbb\n");
        assert!(!numbered(&path, 1).exists());
    }

    #[rstest]
    #[case(0)]
    #[case(5)]
    #[cfg_attr(miri, ignore = "touches the file system")]
    fn a_limit_of_zero_never_rotates_and_a_line_alone_is_never_split(#[case] max_size: u64) {
        let root = tempfile::tempdir().expect("could not make a temporary directory");
        let path = root.path().join("chat.log");

        let mut file = RotatingFile::open(&path, max_size, 3).expect("could not open the file");
        file.append("a long line that is longer than the limit\n")
            .expect("could not write");

        assert_eq!(
            fs::read_to_string(&path).expect("could not read"),
            "a long line that is longer than the limit\n"
        );
        assert!(!numbered(&path, 1).exists());
    }

    #[test]
    #[cfg_attr(miri, ignore = "touches the file system")]
    fn a_file_that_cannot_be_created_is_an_error() {
        let root = tempfile::tempdir().expect("could not make a temporary directory");
        let blocker = root.path().join("blocker");
        fs::write(&blocker, "a file").expect("could not write");

        assert!(RotatingFile::open(&blocker.join("chat.log"), 0, 3).is_err());
    }
}

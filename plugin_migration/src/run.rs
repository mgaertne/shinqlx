use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use indicatif::{ParallelProgressIterator, ProgressBar, ProgressStyle};
use rayon::ThreadPoolBuilder;
use rayon::iter::{IntoParallelRefIterator, ParallelIterator};

use crate::migration::{self, Migration};
use crate::rules::{self, Rule, Warning};
use crate::walk;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Copied,
    Migrated { edits: usize },
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct FileReport {
    pub(crate) path: PathBuf,
    pub(crate) outcome: Outcome,
    pub(crate) warnings: Vec<Warning>,
}

/// Whether the migrated files are written or only reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Write,
    DryRun,
}

struct Job<'a> {
    input: &'a Path,
    output: &'a Path,
    mode: Mode,
    rules: &'a [Box<dyn Rule>],
}

fn is_python(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "py")
}

fn migrate_python(
    job: &Job<'_>,
    relative: &Path,
) -> anyhow::Result<Option<(Migration, Vec<Warning>)>> {
    let text = match fs::read_to_string(job.input.join(relative)) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::InvalidData => return Ok(None),
        Err(error) => {
            return Err(error).with_context(|| format!("could not read {}", relative.display()));
        }
    };
    let result = migration::migrate(&text, job.rules);
    Ok(Some((result.migration, result.warnings)))
}

fn process_file(job: &Job<'_>, relative: &Path) -> anyhow::Result<FileReport> {
    let python = if is_python(relative) {
        migrate_python(job, relative)?
    } else {
        None
    };
    let mut warnings = Vec::new();
    if is_python(relative) && python.is_none() {
        warnings.push(Warning::new(
            0,
            "the file is not valid UTF-8, it was copied unchanged",
        ));
    }

    let target = job.output.join(relative);
    let (outcome, rewritten) = match python {
        Some((Migration::Rewritten { text, edits }, found)) => {
            warnings.extend(found);
            (Outcome::Migrated { edits }, Some(text))
        }
        Some((Migration::Unchanged, found)) => {
            warnings.extend(found);
            (Outcome::Copied, None)
        }
        None => (Outcome::Copied, None),
    };

    if job.mode == Mode::Write {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("could not create {}", parent.display()))?;
        }
        match rewritten {
            Some(text) => fs::write(&target, text),
            None => fs::copy(job.input.join(relative), &target).map(|_| ()),
        }
        .with_context(|| format!("could not write {}", target.display()))?;
    }

    Ok(FileReport {
        path: relative.to_path_buf(),
        outcome,
        warnings,
    })
}

fn ensure_usable_output(input: &Path, output: &Path) -> anyhow::Result<()> {
    let absolute_output = std::path::absolute(output)
        .with_context(|| format!("could not resolve {}", output.display()))?;
    if absolute_output.starts_with(input) {
        bail!("the output folder must not be the input folder or inside of it");
    }
    let is_empty = match fs::read_dir(&absolute_output) {
        Ok(mut entries) => entries.next().is_none(),
        Err(error) if error.kind() == ErrorKind::NotFound => true,
        Err(error) => {
            return Err(error).with_context(|| format!("could not read {}", output.display()));
        }
    };
    if !is_empty {
        bail!("the output folder {} is not empty", output.display());
    }
    Ok(())
}

/// Migrates all files below `input` into `output` and returns one report per file, sorted by path.
pub(crate) fn run(
    input: &Path,
    output: &Path,
    mode: Mode,
    jobs: Option<usize>,
) -> anyhow::Result<Vec<FileReport>> {
    let input = input
        .canonicalize()
        .with_context(|| format!("could not open {}", input.display()))?;
    if !input.is_dir() {
        bail!("{} is not a folder", input.display());
    }
    ensure_usable_output(&input, output)?;

    let files = walk::list_files(&input)
        .with_context(|| format!("could not list the files of {}", input.display()))?;
    let rules = rules::default_rules();
    let job = Job {
        input: &input,
        output,
        mode,
        rules: &rules,
    };

    let progress = ProgressBar::new(files.len() as u64).with_style(
        ProgressStyle::with_template("{bar:40} {pos}/{len} {msg}")
            .context("invalid progress template")?,
    );
    let pool = ThreadPoolBuilder::new()
        .num_threads(jobs.unwrap_or(0))
        .build()
        .context("could not start the worker threads")?;
    let reports = pool.install(|| {
        files
            .par_iter()
            .progress_with(progress)
            .map(|relative| process_file(&job, relative))
            .collect::<anyhow::Result<Vec<_>>>()
    })?;
    Ok(reports)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use pretty_assertions::assert_eq;

    use super::{Mode, Outcome, run};

    fn write(dir: &std::path::Path, name: &str, content: &str) {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().expect("every test path has a parent"))
            .expect("could not create directory");
        fs::write(path, content).expect("could not write file");
    }

    #[test]
    fn migrates_changed_plugins_and_copies_the_rest() {
        let input = tempfile::tempdir().expect("could not create temporary directory");
        let output = tempfile::tempdir().expect("could not create temporary directory");
        write(input.path(), "changed.py", "import minqlx\n");
        write(input.path(), "same.py", "import os\n");
        write(input.path(), "data/words.txt", "minqlx\n");
        write(input.path(), "broken.py", "def broken(:\n");

        let reports = run(input.path(), output.path(), Mode::Write, Some(2)).expect("run failed");

        let outcomes = reports
            .iter()
            .map(|report| (report.path.to_string_lossy().into_owned(), &report.outcome))
            .collect::<Vec<_>>();
        assert_eq!(
            outcomes,
            vec![
                ("broken.py".to_string(), &Outcome::Copied),
                ("changed.py".to_string(), &Outcome::Migrated { edits: 1 }),
                ("data/words.txt".to_string(), &Outcome::Copied),
                ("same.py".to_string(), &Outcome::Copied),
            ]
        );
        let read =
            |name: &str| fs::read_to_string(output.path().join(name)).expect("missing output");
        assert_eq!(read("changed.py"), "import shinqlx\n");
        assert_eq!(read("same.py"), "import os\n");
        assert_eq!(read("data/words.txt"), "minqlx\n");
        assert_eq!(read("broken.py"), "def broken(:\n");
    }

    #[test]
    fn dry_run_writes_nothing() {
        let input = tempfile::tempdir().expect("could not create temporary directory");
        let output = tempfile::tempdir().expect("could not create temporary directory");
        write(input.path(), "changed.py", "import minqlx\n");

        let reports = run(input.path(), output.path(), Mode::DryRun, Some(1)).expect("run failed");

        assert_eq!(reports.len(), 1);
        assert!(!output.path().join("changed.py").exists());
    }

    #[test]
    fn refuses_a_non_empty_output_folder() {
        let input = tempfile::tempdir().expect("could not create temporary directory");
        let output = tempfile::tempdir().expect("could not create temporary directory");
        write(output.path(), "existing.py", "");

        assert!(run(input.path(), output.path(), Mode::Write, Some(1)).is_err());
    }

    #[test]
    fn copies_a_python_file_that_is_not_utf8_with_a_warning() {
        let input = tempfile::tempdir().expect("could not create temporary directory");
        let output = tempfile::tempdir().expect("could not create temporary directory");
        fs::write(input.path().join("latin.py"), b"# caf\xe9\n").expect("could not write file");

        let reports = run(input.path(), output.path(), Mode::Write, Some(1)).expect("run failed");

        assert_eq!(reports[0].outcome, Outcome::Copied);
        assert_eq!(reports[0].warnings.len(), 1);
        assert_eq!(
            fs::read(output.path().join("latin.py")).expect("missing output"),
            b"# caf\xe9\n"
        );
    }

    #[test]
    fn keeps_the_warnings_of_a_plugin_that_needs_no_change() {
        let input = tempfile::tempdir().expect("could not create temporary directory");
        let output = tempfile::tempdir().expect("could not create temporary directory");
        write(
            input.path(),
            "p.py",
            "import shinqlx\n\n\
            class p(shinqlx.Plugin):\n    def __init__(self):\n        \
            self.add_hook(shinqlx.Events.CHAT, \
            self.inherited)\n",
        );

        let reports = run(input.path(), output.path(), Mode::Write, Some(1)).expect("run failed");

        assert_eq!(reports[0].outcome, Outcome::Copied);
        assert_eq!(reports[0].warnings.len(), 1);
    }

    #[test]
    fn refuses_an_input_that_is_missing_or_not_a_folder() {
        let dir = tempfile::tempdir().expect("could not create temporary directory");
        let output = tempfile::tempdir().expect("could not create temporary directory");
        write(dir.path(), "file.py", "");

        assert!(
            run(
                &dir.path().join("missing"),
                output.path(),
                Mode::Write,
                Some(1)
            )
            .is_err()
        );
        assert!(
            run(
                &dir.path().join("file.py"),
                output.path(),
                Mode::Write,
                Some(1)
            )
            .is_err()
        );
    }

    #[test]
    fn refuses_an_output_below_a_file() {
        let input = tempfile::tempdir().expect("could not create temporary directory");
        let dir = tempfile::tempdir().expect("could not create temporary directory");
        write(dir.path(), "file", "");

        assert!(
            run(
                input.path(),
                &dir.path().join("file/out"),
                Mode::Write,
                Some(1)
            )
            .is_err()
        );
    }

    #[cfg(unix)]
    #[test]
    fn reports_an_output_folder_that_cannot_be_written() {
        use std::os::unix::fs::PermissionsExt;

        let input = tempfile::tempdir().expect("could not create temporary directory");
        let output = tempfile::tempdir().expect("could not create temporary directory");
        write(input.path(), "a/p.py", "import minqlx\n");
        fs::set_permissions(output.path(), fs::Permissions::from_mode(0o500))
            .expect("could not restrict the folder");

        let result = run(input.path(), output.path(), Mode::Write, Some(1));

        fs::set_permissions(output.path(), fs::Permissions::from_mode(0o700))
            .expect("could not restore the folder");
        assert!(result.is_err());
    }

    #[test]
    fn refuses_an_output_folder_inside_the_input_folder() {
        let input = tempfile::tempdir().expect("could not create temporary directory");

        assert!(
            run(
                input.path(),
                &input.path().join("out"),
                Mode::Write,
                Some(1)
            )
            .is_err()
        );
    }
}

use core::fmt::Write;

use crate::run::{FileReport, Mode, Outcome};

const INFALLIBLE: &str = "writing to a String cannot fail";

/// Lists the migrated files and all warnings, followed by a summary line.
pub(crate) fn render(reports: &[FileReport], mode: Mode) -> String {
    let (migrated_label, summary_label) = match mode {
        Mode::Write => ("migrated", "migrated"),
        Mode::DryRun => ("would migrate", "would be migrated"),
    };
    let mut text = String::new();
    let mut migrated = 0;
    let mut warnings = 0;

    for report in reports {
        let path = report.path.display();
        if let Outcome::Migrated { edits } = report.outcome {
            migrated += 1;
            writeln!(text, "{migrated_label}: {path} ({edits} edits)").expect(INFALLIBLE);
        }
        for warning in &report.warnings {
            warnings += 1;
            if warning.line == 0 {
                writeln!(text, "warning: {path}: {}", warning.message).expect(INFALLIBLE);
            } else {
                writeln!(
                    text,
                    "warning: {path}:{}: {}",
                    warning.line, warning.message
                )
                .expect(INFALLIBLE);
            }
        }
    }

    writeln!(
        text,
        "{} files: {migrated} {summary_label}, {} copied unchanged, {warnings} warnings",
        reports.len(),
        reports.len() - migrated,
    )
    .expect(INFALLIBLE);
    text
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use pretty_assertions::assert_eq;

    use super::render;
    use crate::{
        rules::Warning,
        run::{FileReport, Mode, Outcome},
    };

    fn reports() -> Vec<FileReport> {
        vec![
            FileReport {
                path: PathBuf::from("a.py"),
                outcome: Outcome::Migrated { edits: 2 },
                warnings: vec![Warning::new(7, "check this")],
            },
            FileReport {
                path: PathBuf::from("b.py"),
                outcome: Outcome::Copied,
                warnings: vec![],
            },
        ]
    }

    #[test]
    fn renders_migrated_files_warnings_and_summary() {
        assert_eq!(
            render(&reports(), Mode::Write),
            "migrated: a.py (2 edits)\nwarning: a.py:7: check this\n\
            2 files: 1 migrated, 1 copied unchanged, 1 warnings\n"
        );
    }

    #[test]
    fn dry_run_uses_the_conditional() {
        assert!(render(&reports(), Mode::DryRun).starts_with("would migrate: a.py (2 edits)"));
    }
}

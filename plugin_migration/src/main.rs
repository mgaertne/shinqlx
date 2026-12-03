//! Migrates a folder of minqlx plugins to shinqlx.

mod cli;
mod edit;
mod migration;
mod report;
mod rules;
mod run;
mod source;
mod stub;
mod tree;
mod walk;

use clap::Parser;
use cli::Args;

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let mode = if args.dry_run {
        run::Mode::DryRun
    } else {
        run::Mode::Write
    };
    let reports = run::run(&args.input, &args.output, mode, args.jobs)?;
    print!("{}", report::render(&reports, mode));
    Ok(())
}

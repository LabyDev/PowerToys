//! Converts PowerToys 3.x bookmark ids to the 4.0.0 id format.
//!
//! Run it with no arguments: it explains itself, scans, asks, then converts.
//! Flags for scripts: `--data-dir <path>`, `--yes` (no prompts), `--dry-run`
//! (report only), `--help`. Flow lives here, printing in `ui.rs`. See README.md.

mod convert;
mod files;
mod ids;
mod locate;
mod plan;
mod process;
mod report;
#[cfg(test)]
mod tests;
mod ui;

use std::path::PathBuf;
use std::process::ExitCode;

const HELP: &str = "Usage: migrate-bookmarks [options]

  --data-dir <path>  use this data folder instead of the default
  --dry-run          only report, change nothing
  --yes              do not ask anything (for scripts)
  --help             show this text";

/// Command line options.
#[derive(Default)]
struct Options {
    data_dir: Option<PathBuf>,
    dry_run: bool,
    yes: bool,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Parses arguments. `None` means help was printed.
fn parse_args() -> Result<Option<Options>, String> {
    let mut options = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--yes" => options.yes = true,
            "--dry-run" => options.dry_run = true,
            "--data-dir" => {
                options.data_dir = Some(args.next().ok_or("--data-dir needs a path")?.into());
            }
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(None);
            }
            other => return Err(format!("unknown argument: {other}\n\n{HELP}")),
        }
    }
    Ok(Some(options))
}

fn run() -> Result<(), String> {
    let Some(options) = parse_args()? else {
        return Ok(());
    };
    let interactive = !options.yes;
    let result = flow(&options);

    // Keep a double clicked window open so the output can be read.
    if interactive && !options.dry_run {
        println!();
        ui::wait_enter("Press Enter to close...");
    }
    result
}

fn flow(options: &Options) -> Result<(), String> {
    // ---- Header and data folder ----
    ui::header();
    let found = options.data_dir.clone().or_else(locate::find_data_dir);
    let Some(dir) = found.filter(|d| d.is_dir()) else {
        ui::data_folder_missing();
        return Ok(());
    };
    ui::data_folder(&dir);

    // ---- The app must be closed (not needed for a read only dry run) ----
    if !options.dry_run {
        while process::app_is_running() {
            ui::app_running();
            if options.yes {
                return Err("Laby's PowerToys is running".into());
            }
            ui::wait_enter("Close it, then press Enter to check again (Ctrl+C to exit): ");
        }
    }

    // ---- Scan ----
    let plans = plan::plan_data_dir(&dir)?;
    let totals = report::totals(&plans);
    ui::scan_report(&plans, &dir, &totals);
    if totals.convert == 0 {
        ui::nothing_to_do();
        return Ok(());
    }
    if options.dry_run {
        ui::dry_run_done(&totals);
        return Ok(());
    }
    if !options.yes && !ui::confirm_convert(&totals) {
        ui::cancelled();
        return Ok(());
    }

    // ---- Apply: back up every changed file first, then write ----
    let changed: Vec<_> = plans.iter().filter(|p| p.new_text.is_some()).collect();
    let stamp = files::unix_now();
    let mut backups = Vec::new();
    for plan in &changed {
        let backup = files::backup(&plan.path, stamp).map_err(|e| format!("backup failed: {e}"))?;
        backups.push(backup);
    }
    for (plan, backup) in changed.iter().zip(&backups) {
        let text = plan.new_text.as_deref().unwrap_or_default();
        files::write_atomic(&plan.path, text).map_err(|e| format!("write failed: {e}"))?;
        ui::file_done(&ui::short_name(&plan.path, &dir), backup);
    }
    ui::finished(&totals);
    Ok(())
}

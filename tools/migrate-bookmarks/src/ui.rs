//! Console output and prompts. No migration logic lives here.
//!
//! Plain text only, so it reads the same in cmd, PowerShell and Linux terminals.

use crate::plan::FilePlan;
use crate::report::Totals;
use std::io::{self, BufRead, Write};
use std::path::Path;

const RULE: &str = "------------------------------------------------------------";

/// Tool name and a short explanation.
pub fn header() {
    println!("{RULE}");
    println!("  Laby's PowerToys bookmark migration");
    println!("{RULE}");
    println!("Laby's PowerToys 4.0 changed how bookmarked files are identified.");
    println!("This updates bookmarks saved by 3.x so they keep working.");
    println!();
}

/// Says where we look and what we touch.
pub fn data_folder(dir: &Path) {
    println!("Data folder: {}", dir.display());
    println!("Only file sizes and dates in your preset folders are read.");
    println!("Files are only written inside the data folder.");
    println!();
}

/// Shown when no data folder exists.
pub fn data_folder_missing() {
    println!("Could not find the Laby's PowerToys data folder.");
    println!("Nothing to do. If it is somewhere else, run with --data-dir <path>.");
}

/// Shown while the app is running.
pub fn app_running() {
    println!("Laby's PowerToys is still running. Please close it first.");
    println!("Otherwise it can overwrite the changes made here.");
}

/// Prints `message` and waits for Enter.
pub fn wait_enter(message: &str) {
    print!("{message}");
    let _ = io::stdout().flush();
    let mut line = String::new();
    let _ = io::stdin().lock().read_line(&mut line);
}

/// Asks a yes/no question. Only "y" or "yes" counts as yes.
fn confirm(question: &str) -> bool {
    print!("{question}");
    let _ = io::stdout().flush();
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line).is_err() {
        return false;
    }
    matches!(line.trim().to_lowercase().as_str(), "y" | "yes")
}

/// File name relative to the data folder, for a compact table.
pub fn short_name(path: &Path, dir: &Path) -> String {
    path.strip_prefix(dir).unwrap_or(path).display().to_string()
}

/// The aligned per file table plus the totals line.
pub fn scan_report(plans: &[FilePlan], dir: &Path, totals: &Totals) {
    println!("Scan result:");
    if plans.is_empty() {
        println!("  No preset or settings files found.");
    } else {
        let names: Vec<String> = plans.iter().map(|p| short_name(&p.path, dir)).collect();
        let width = names.iter().map(String::len).max().unwrap_or(4).max(4);
        println!(
            "  {:<width$}  {:>9}  {:>12}  {:>18}  {:>14}",
            "File", "Bookmarks", "Will convert", "Already up to date", "File not found"
        );
        for (plan, name) in plans.iter().zip(&names) {
            let c = plan.counts;
            println!(
                "  {:<width$}  {:>9}  {:>12}  {:>18}  {:>14}",
                name,
                c.converted + c.already_new + c.not_found,
                c.converted,
                c.already_new,
                c.not_found
            );
        }
    }
    println!();
    println!(
        "Total: {} bookmarks, {} to convert, {} already up to date, {} file not found.",
        totals.bookmarks, totals.convert, totals.up_to_date, totals.not_found
    );
    if totals.not_found > 0 {
        println!("\"File not found\": the bookmarked file is missing or offline (for example a");
        println!("disconnected network drive). Reconnect it and run this tool again.");
    }
    println!();
}

/// Nothing to convert.
pub fn nothing_to_do() {
    println!("Nothing to convert right now.");
}

/// Dry run ending.
pub fn dry_run_done(totals: &Totals) {
    println!(
        "Dry run: {} bookmarks in {} files would be converted. Nothing was changed.",
        totals.convert, totals.files_changed
    );
}

/// The question before any file is changed.
pub fn confirm_convert(totals: &Totals) -> bool {
    confirm(&format!(
        "Convert {} bookmarks in {} files? A backup of each file is made first. [y/N]: ",
        totals.convert, totals.files_changed
    ))
}

/// User said no.
pub fn cancelled() {
    println!("Cancelled. Nothing was changed.");
}

/// One file finished.
pub fn file_done(name: &str, backup: &Path) {
    println!("  Done: {name}");
    println!("        backup: {}", backup.display());
}

/// Final summary and how to undo.
pub fn finished(totals: &Totals) {
    println!();
    println!(
        "Finished: converted {} bookmarks in {} files.",
        totals.convert, totals.files_changed
    );
    println!("To undo, close the app and rename a backup (name.json.bak-<number>) back to");
    println!("name.json, replacing the new file.");
}

# migrate-bookmarks

Converts bookmarks saved by Laby's PowerToys 3.x to the 4.0 format.

## For users

4.0 changed how a bookmarked file is identified (a different hash of its size and modified time), so 3.x bookmarks no longer match any file. This tool updates them.

1. Download `migrate-bookmarks_<version>_x64.exe` (Windows) or `migrate-bookmarks_<version>_linux_x64` (Linux) from the GitHub release.
2. Close Laby's PowerToys.
3. Windows: double-click the file. Linux: `chmod +x migrate-bookmarks_*_linux_x64` once, then run it in a terminal.

You will see:

- what the tool does and which data folder it found (it only reads file sizes and dates in your preset folders, and only writes in the data folder),
- a table per file with the bookmarks it will convert, those already up to date, and those whose file was not found (the file is missing or offline, for example a disconnected network drive; reconnect it and run the tool again),
- the question `Convert N bookmarks in M files? A backup of each file is made first. [y/N]:`. Only `y` or `yes` continues.

Nothing is written before you answer yes. Every changed file is copied to `<name>.bak-<number>` first, and the output lists where.

To undo: close the app, then rename a backup (for example `test.json.bak-1700000000`) back to its original name (`test.json`), replacing the new file.

Options for scripts: `--data-dir <path>`, `--dry-run` (report only), `--yes` (no prompts), `--help`.

## For developers

- Build the Windows exe: `bun run build:migrate` (output in `tools/migrate-bookmarks/dist/`). The release profile is size optimised and the C runtime is linked statically (`.cargo/config.toml`), so it runs on a clean PC.
- Build the Linux binary on Linux with `bash tools/migrate-bookmarks/build-linux.sh`, or from Windows with `wsl bash tools/migrate-bookmarks/build-linux.sh` (output `dist/migrate-bookmarks-linux`).
- `bun run release` builds both and copies them into `release/` with the version in the name. `dist/` is git ignored.
- Tests: `cargo test` in this folder (they use temp folders, never the real data folder). Also run `cargo fmt --check` and `cargo clippy --all-targets`.

Code layout: `main.rs` (arguments and flow), `ui.rs` (printing and prompts), `report.rs` (totals), `process.rs` (is the app running), `locate.rs`, `plan.rs`, `convert.rs`, `ids.rs`, `files.rs` (logic), `tests.rs`.

It touches `presets/*.json` (`bookmarks`) and `store.json` (`settings.fileRandomiser.globalBookmarks`). Ids that match no file are left as they are.

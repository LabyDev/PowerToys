# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Stack

Tauri v2 desktop app (Windows/Linux). Frontend: React 19 + TypeScript + Mantine v9 + React Router v8 + Vite 8. Backend: Rust. Package manager: Bun.

## Commands

```bash
# Dev (frontend + Tauri backend together)
bun run tauri dev

# Frontend only (no Tauri backend; Tauri APIs will fail)
bun run dev

# Build
bun run tauri build

# Lint + format (runs via lint-staged on commit)
bunx eslint .
bunx prettier --write .

# Rust backend only
cd src-tauri && cargo build
cargo clippy
cargo check
```

## Architecture

### Frontend → Backend communication

All Tauri commands are invoked via typed wrappers in `src/core/api/`:
- `fileRandomiserApi.ts` — file randomiser commands
- `fileSorterApi.ts` — file sorter commands
- `fileAuditorApi.ts` — file auditor commands
- `appSettingsApi.ts` — settings commands
- `presetsApi.ts` — preset CRUD

These call `invoke("command_name", { args })`. The Rust command handlers live in:
- `src-tauri/src/file_randomiser/commands.rs`
- `src-tauri/src/file_sorter/commands.rs`
- `src-tauri/src/setting_commands.rs` (also quick launch: `src-tauri/src/quick_launch/`)

All commands are registered in `src-tauri/src/lib.rs`.

### Frontend state

File Randomiser has a React Context (`FileRandomiserProvider` in `src/core/hooks/fileRandomiserStateProvider.tsx`) that wraps the whole app and holds all runtime state: loaded files, presets, current index, shuffle mode, tracking, crawl status, etc.

Settings are loaded via `useAppSettings` hook (`src/core/hooks/useAppSettings.tsx`), which reads from the Tauri store plugin.

### Shared types

`src/types/` mirrors the Rust model structs:
- `common.ts` — `FileEntryBase`, `Bookmark`
- `filerandomiser.ts` — `AppStateData`, `FileEntry`, `FilterRule`, `RandomiserPreset`, etc.
- `filesorter.ts` — sorter-specific types
- `settings.ts` — `AppSettings`

Rust models are in `src-tauri/src/models/` with the same split. Serde uses `rename_all = "camelCase"` throughout, so field names match between layers.

### Routing

Routes are defined in `src/core/app/App.tsx`:
- `/` — Main page (tool picker)
- `/FileRandomiser` — File Randomiser tool
- `/FileRandomiserSettings` — Randomiser-specific settings
- `/FileSorter` — File Sorter tool
- `/FileAuditor` — File Auditor tool
- `/Settings` — Global app settings

### Translations

i18next with locales in `src/core/translations/locales/` (en, nl, bs, de, pl). Language defaults from `sys_locale` on the Rust side and from `navigator.language` on the frontend. All UI strings should use `useTranslation()`.

### Windows-only features

Process tracking (auto-advance when a file closes) uses Windows APIs via the `windows` crate. Guarded at runtime by OS checks — do not add Windows-only Rust code outside of `#[cfg(windows)]` blocks or runtime OS detection.

### Settings persistence

Settings are stored via `tauri-plugin-store` (JSON file managed by Tauri). Presets are stored as individual JSON files in the app data directory. Access via `setting_commands.rs`.

## Code quality rules

The owner reads and learns from this code. Optimise for a reader who knows TypeScript and some Rust but not the Windows or Linux APIs used here.

### Structure
- One responsibility per file. Aim for under ~400 lines; past that, split into a folder module (Rust `foo/mod.rs` + parts) or separate components (React). Never keep adding to a large file.
- Tauri command handlers stay thin: parse args, call into logic modules, return. Algorithms, file I/O and OS calls live in their own files.
- Types go in `src/types/` (frontend) and `src-tauri/src/models/` (Rust), not inline in components or command files.
- React: one exported component per file. Subcomponents that grow past ~80 lines get their own file next to the parent, in a folder named after the feature (e.g. `src/core/settings/quickLaunch/`).
- Tests never live in logic files. Rust: a sibling `tests.rs` inside the module folder, declared with `#[cfg(test)] mod tests;`. Frontend: `*.test.ts` next to the file.

### Comments and docs
- Every file starts with a short summary comment: what it does, who calls it, and anything surprising.
- Every public or non-obvious function gets a doc comment (`///` in Rust, `/** */` in TS) that says *why*, not just what.
- OS-specific code (Win32, COM, registry, shell, D-Bus, desktop files) explains the OS concept in plain words where it is used: what the API does, why we need it, what goes wrong without it. Link the Microsoft/freedesktop doc page for the main API.
- `unsafe` blocks get a `// SAFETY:` comment explaining why the call is sound.
- Larger features get a short explainer in `docs/` (how it works end to end, with a diagram if it helps).

### Layout
- Space code out: blank lines between logical steps, between hooks/state/handlers/render in components, and between JSX sections.
- Split long functions and long JSX into named sections with a one-line comment header (`// ---- Folder filter ----` / `{/* Folder filter */}`).
- No dense one-liners chaining several operations when a few named variables read better.

### Lint and format (must pass before saying work is done)
- `bunx prettier --write src scripts` and `cargo fmt` (in `src-tauri` and `src-tauri/shellext`).
- `bunx eslint .` with **0 errors and 0 warnings**. Fix the cause of a warning (e.g. a real dependency array fix); do not add `eslint-disable` comments. If a disable is truly unavoidable, ask first and explain why in the comment.
- `cargo clippy` with 0 warnings in both crates; `bunx tsc --noEmit`; `bun run check:locales`.

### Data compatibility
- Changing a stored format is a breaking change, called out in the release notes. Do not add in-app migration code; if old data needs converting, write a separate tool under `tools/`.

## Tools

### File Randomiser
Multi-path file picker. Shuffle or sequential mode. Filter rules (contains / starts with / ends with / regex / bookmark). Bookmarks (Red, Green, Gold, Blue — global or preset-scoped). Path weights (0.1×–5×). Randomness slider (0–100). Process tracking on Windows (auto-advance when file closes). Presets store paths + rules + bookmarks. Open history with timestamps.

### File Sorter
Similarity-based file grouping. Select folder → preview plan → adjust threshold (10–100%) → execute → undo. Per-file controls: exclude, force target folder, reveal in explorer. Console log panel for feedback.

### File Auditor
Keyboard-driven file review. Select folder → navigate with <kbd>A</kbd>/<kbd>D</kbd>, delete to trash with <kbd>S</kbd>, bookmark with <kbd>1</kbd>–<kbd>5</kbd>/<kbd>0</kbd>, stop with <kbd>Esc</kbd>. Auto-advance after deletion. Session persistence via localStorage — resume dialog on reopen. Auto-open toggle (launch file in default app on navigate). Sidebar groups files by subfolder.

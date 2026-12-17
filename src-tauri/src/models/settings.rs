//! App wide settings stored by `setting_commands.rs`. Every struct uses
//! `#[serde(default)]` so older settings files keep loading when fields are
//! added. Mirrors `src/types/settings.ts`.

use crate::models::Bookmark;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ColorWeightEntry {
    pub local: f64,
    pub global: f64,
}

impl Default for ColorWeightEntry {
    fn default() -> Self {
        Self {
            local: 1.0,
            global: 1.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[derive(Default)]
pub struct BookmarkPreference {
    pub enabled: bool,
    /// Keys are lowercase hex strings e.g. "#ff6b6b"
    /// Empty by default — colours not in the table get weight 1.0
    pub colors: HashMap<String, ColorWeightEntry>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BookmarkColorOption {
    pub hex: String,
    pub label: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct FileRandomiserSettings {
    pub allow_process_tracking: bool,
    pub randomness_level: u8,
    pub global_bookmarks: Vec<Bookmark>,
    pub bookmark_preference: BookmarkPreference,
    pub path_weights: HashMap<String, f64>,
    pub path_weights_enabled: bool,
    /// History retention window in days. 0 = keep forever.
    pub history_retention_days: u32,
    pub persist_recency: bool,
    /// Windows only: after opening a file, move the app that opened it in front
    /// of PowerToys. On by default; off if it grabs focus at a bad moment.
    pub focus_opened_app: bool,
    pub hide_bookmarks_until_hover: bool,
    pub show_bookmark_when_selected: bool,
    /// Penalty for picking from the same folder group again, 0 to 100. 50 is the classic
    /// x0.5 / x0.8, 0 is off.
    pub folder_streak_strength: u8,
    /// When true a folder group is the first folder under the saved root, not the parent.
    pub folder_group_by_top_folder: bool,
    /// Boost for small folder groups, 0 (off) to 100 (every group equally likely).
    pub folder_balance: u8,
}

impl Default for FileRandomiserSettings {
    fn default() -> Self {
        FileRandomiserSettings {
            allow_process_tracking: false,
            randomness_level: 50,
            global_bookmarks: vec![],
            bookmark_preference: BookmarkPreference::default(),
            path_weights: HashMap::new(),
            path_weights_enabled: false,
            history_retention_days: 180,
            persist_recency: false,
            focus_opened_app: true,
            hide_bookmarks_until_hover: false,
            show_bookmark_when_selected: false,
            folder_streak_strength: 50,
            folder_group_by_top_folder: false,
            folder_balance: 0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub enum DarkModeOption {
    Light,
    Dark,
    #[default]
    System,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub enum LanguageOption {
    En,
    Nl,
    Bs,
    De,
    Pl,
}

impl Default for LanguageOption {
    fn default() -> Self {
        let locale = sys_locale::get_locale()
            .unwrap_or_else(|| "en".to_string())
            .to_lowercase();
        if locale.starts_with("nl") {
            LanguageOption::Nl
        } else if locale.starts_with("bs") {
            LanguageOption::Bs
        } else if locale.starts_with("de") {
            LanguageOption::De
        } else if locale.starts_with("pl") {
            LanguageOption::Pl
        } else {
            LanguageOption::En
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FileAuditorKeybinds {
    pub prev: String,
    pub next: String,
    pub delete: String,
    pub bookmarks: Vec<String>,
    pub clear_bookmark: String,
    pub stop: String,
    pub close_viewer: String,
}

impl Default for FileAuditorKeybinds {
    fn default() -> Self {
        Self {
            prev: "a".into(),
            next: "d".into(),
            delete: "s".into(),
            bookmarks: ["1", "2", "3", "4", "5", "6"].map(String::from).into(),
            clear_bookmark: "0".into(),
            stop: "Escape".into(),
            close_viewer: "w".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FileSorterSettings {
    /// Regex fragments (OR'd together) stripped from filenames before similarity matching.
    pub noise_patterns: Vec<String>,
    /// When true, filename matching preserves case instead of lowercasing.
    pub case_sensitive: bool,
    /// When true, folders a file was manually forced/dragged into become
    /// match candidates for other similarly-named unassigned files.
    pub auto_group_similar: bool,
    /// When true, a candidate folder whose normalized name (>= 3 chars)
    /// appears as a literal substring of a file's normalized name is
    /// treated as a full match, bypassing the similarity threshold.
    pub substring_match: bool,
}

impl Default for FileSorterSettings {
    fn default() -> Self {
        Self {
            noise_patterns: vec![
                r"(?i)\b(chapter|ch\.?|vol\.?|volume|episode|ep\.?|part|pt\.?)\s*\d+\b".into(),
                r"[-_\[\]()]+".into(),
                r"\b\d+\b".into(),
            ],
            case_sensitive: false,
            auto_group_similar: false,
            substring_match: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
pub struct FileAuditorSettings {
    pub allow_process_tracking: bool,
    pub global_close_viewer_shortcut: bool,
    pub keybinds: FileAuditorKeybinds,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct QuickLaunchEntry {
    pub id: String,
    pub label: String,
    pub action: String,
    pub preset: Option<String>,
    /// "folder" | "folderBackground" | "desktop"
    pub show_in: Vec<String>,
    pub hotkey: Option<String>,
    /// Only show in these folders (and below). Empty means everywhere.
    pub folders: Vec<String>,
}

/// What Apply tells the frontend. `explorer_restart_needed` is true on Windows when a running
/// Explorer still has an older copy of the shell extension DLL loaded.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickLaunchApplyResult {
    pub explorer_restart_needed: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct QuickLaunchSettings {
    pub entries: Vec<QuickLaunchEntry>,
}

impl Default for QuickLaunchSettings {
    fn default() -> Self {
        let show_in = || vec!["folder".to_string(), "folderBackground".to_string()];
        Self {
            entries: vec![
                QuickLaunchEntry {
                    id: "default-randomise".into(),
                    label: "Randomise here".into(),
                    action: "randomise-folder".into(),
                    show_in: show_in(),
                    ..Default::default()
                },
                QuickLaunchEntry {
                    id: "default-pick".into(),
                    label: "Pick a random file here".into(),
                    action: "pick-folder".into(),
                    show_in: show_in(),
                    ..Default::default()
                },
            ],
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub dark_mode: DarkModeOption,
    pub language: LanguageOption,
    pub custom_background: Option<String>,
    pub file_randomiser: FileRandomiserSettings,
    pub file_auditor: FileAuditorSettings,
    pub file_sorter: FileSorterSettings,
    pub bookmark_colors: Vec<BookmarkColorOption>,
    pub quick_launch: QuickLaunchSettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            dark_mode: Default::default(),
            language: Default::default(),
            custom_background: None,
            file_randomiser: Default::default(),
            file_auditor: Default::default(),
            file_sorter: Default::default(),
            quick_launch: Default::default(),
            bookmark_colors: vec![
                BookmarkColorOption {
                    hex: "#FF6B6B".to_string(),
                    label: "Red".to_string(),
                },
                BookmarkColorOption {
                    hex: "#6BCB77".to_string(),
                    label: "Green".to_string(),
                },
                BookmarkColorOption {
                    hex: "#FFD700".to_string(),
                    label: "Gold".to_string(),
                },
                BookmarkColorOption {
                    hex: "#4D96FF".to_string(),
                    label: "Blue".to_string(),
                },
                BookmarkColorOption {
                    hex: "#C77DFF".to_string(),
                    label: "Purple".to_string(),
                },
                BookmarkColorOption {
                    hex: "#FF922B".to_string(),
                    label: "Orange".to_string(),
                },
            ],
        }
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;

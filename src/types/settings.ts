import { Bookmark, BookmarkColorOption } from "./common";
import { FileSorterSettings } from "./filesorter";

/** Language options */
export type LanguageOption = "en" | "nl" | "bs" | "de" | "pl";

/** Dark mode options */
export type DarkModeOption = "light" | "dark" | "system";

/** Application settings */
export type ColorWeightEntry = {
  local: number;
  global: number;
};

export type BookmarkPreference = {
  enabled: boolean;
  colors: Record<string, ColorWeightEntry>;
};

export type FileAuditorKeybinds = {
  prev: string;
  next: string;
  delete: string;
  bookmarks: string[];
  clearBookmark: string;
  stop: string;
  closeViewer: string;
};

export type FileAuditorSettings = {
  allowProcessTracking?: boolean;
  globalCloseViewerShortcut?: boolean;
  keybinds: FileAuditorKeybinds;
};

export type AppSettings = {
  language: LanguageOption;
  darkMode: DarkModeOption;
  customBackground?: string;
  fileRandomiser: {
    allowProcessTracking: boolean;
    randomnessLevel: number;
    globalBookmarks: Bookmark[];
    bookmarkPreference: BookmarkPreference;
    pathWeights?: Record<string, number>;
    pathWeightsEnabled?: boolean;
    historyRetentionDays: number;
    persistRecency?: boolean;
    focusOpenedApp?: boolean;
    hideBookmarksUntilHover?: boolean;
    showBookmarkWhenSelected?: boolean;
    folderStreakStrength?: number;
    folderGroupByTopFolder?: boolean;
    folderBalance?: number;
  };
  fileAuditor?: FileAuditorSettings;
  fileSorter: FileSorterSettings;
  bookmarkColors: BookmarkColorOption[];
  quickLaunch: QuickLaunchSettings;
};

export type QuickLaunchAction =
  | "randomise-folder"
  | "pick-folder"
  | "open-preset"
  | "pick-preset"
  | "sort-folder"
  | "audit-folder";

export type QuickLaunchShowIn = "folder" | "folderBackground" | "desktop";

export type QuickLaunchEntry = {
  id: string;
  label: string;
  action: QuickLaunchAction;
  preset?: string;
  showIn: QuickLaunchShowIn[];
  hotkey?: string;
  folders?: string[];
};

export type QuickLaunchSettings = {
  entries: QuickLaunchEntry[];
};

/** What Apply returns; true on Windows when Explorer still runs an older shell extension DLL. */
export type QuickLaunchApplyResult = {
  explorerRestartNeeded: boolean;
};

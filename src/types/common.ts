/** Base file entry shared across modules */
export type FileEntryBase = {
  id: number;
  name: string;
  path: string;
  isDir: boolean;
};

/** Bookmark information for files */
export type Bookmark = {
  path: string; // absolute path
  hash: string; // content hash of the file
  color?: string | null;
};

/** Shared bookmark colour cycle used by UI and settings */
export type BookmarkColorOption = {
  hex: string;
  label: string;
};

export type BookmarkColor = string;

export const DEFAULT_BOOKMARK_COLOR_OPTIONS: BookmarkColorOption[] = [
  { hex: "#FF6B6B", label: "Red" },
  { hex: "#6BCB77", label: "Green" },
  { hex: "#FFD700", label: "Gold" },
  { hex: "#4D96FF", label: "Blue" },
  { hex: "#C77DFF", label: "Purple" },
  { hex: "#FF922B", label: "Orange" },
];

export type LaunchAction =
  | "randomise-folder"
  | "pick-folder"
  | "open-preset"
  | "pick-preset"
  | "sort-folder"
  | "audit-folder";

export type LaunchRequest = {
  action: LaunchAction;
  path: string | null;
  preset: string | null;
};

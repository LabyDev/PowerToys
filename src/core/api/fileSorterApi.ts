import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";
import { FileSorterState, FileSorterSettings } from "../../types/filesorter";

/**
 * Opens a native directory dialog and returns the selected path
 */
export const selectSortDirectory = () => {
  return invoke<string | null>("select_sort_directory");
};

/**
 * Triggers the sorting logic based on the current path, similarity, and filters
 */
export const sortFiles = (
  path: string,
  similarity: number,
  filters: FileSorterState,
) => {
  return invoke<void>("sort_files", { path, similarity, filters });
};

/**
 * Reverts the last sorting operation (Undo)
 */
export const restoreLastSort = () => {
  return invoke<void>("restore_last_sort");
};

/**
 * Returns a preview of what the sort will do (for the "Processing Preview" section)
 */
export const getSortPreview = (
  path: string,
  similarity: number,
  filters: FileSorterState,
) => {
  return invoke<
    FileSorterState & {
      excludedPaths?: string[];
      forcedTargets?: Record<string, string>;
    }
  >("get_sort_preview", { path, similarity, filters });
};

/**
 * Rebuilds the sort plan without re-crawling the filesystem. Use for changes
 * that don't affect the file listing (manual groups, noise patterns, case
 * sensitivity, similarity threshold, exclude/force-target).
 */
export const replanSort = () => {
  return invoke<
    FileSorterState & {
      excludedPaths?: string[];
      forcedTargets?: Record<string, string>;
    }
  >("replan_sort");
};

/**
 * Updates the similarity threshold in the backend
 */
export const setSimilarityThreshold = (threshold: number) => {
  return invoke<void>("set_similarity_threshold", { threshold });
};

/**
 * Emits a log message to the frontend console panel
 */
export const logFrontend = (message: string) => {
  return emit("file_sorter_log", `[ui] ${message}`);
};

/**
 * Exclude a file or folder from sorting
 */
export const excludePath = (path: string) => {
  return invoke<void>("exclude_path", { path });
};

/**
 * Include a previously excluded file or folder
 */
export const includePath = (path: string) => {
  return invoke<void>("include_path", { path });
};

/**
 * Force a specific target folder for a path
 */
export const forceTarget = (path: string) => {
  return invoke<void>("force_target", { path });
};

/**
 * Force a specific target folder for a path without opening a dialog
 * (used for drag-and-drop)
 */
export const setForcedTarget = (path: string, destination: string) => {
  return invoke<void>("set_forced_target", { path, destination });
};

/**
 * Renames a planned destination folder, re-pointing every file currently
 * routed to it and declaring the new name as a manual group
 */
export const renameTargetFolder = (oldPath: string, newName: string) => {
  return invoke<void>("rename_target_folder", { oldPath, newName });
};

/**
 * Reveal a file or folder in the system file explorer
 */
export const revealInExplorer = (path: string) => {
  return invoke<void>("reveal_in_explorer", { path });
};

/**
 * Declare a manual target group name so files can match against it even if
 * the folder doesn't exist on disk yet
 */
export const addManualGroup = (name: string) => {
  return invoke<void>("add_manual_group", { name });
};

/**
 * Declares multiple manual target group names at once (bulk import)
 */
export const addManualGroups = (names: string[]) => {
  return invoke<void>("add_manual_groups", { names });
};

/**
 * Remove a previously declared manual target group name
 */
export const removeManualGroup = (name: string) => {
  return invoke<void>("remove_manual_group", { name });
};

/**
 * Gets the current file sorter settings (noise patterns)
 */
export const getFileSorterSettings = () => {
  return invoke<FileSorterSettings>("get_file_sorter_settings");
};

/**
 * Sets the noise pattern list used to strip noise from filenames before matching
 */
export const setFileSorterNoisePatterns = (patterns: string[]) => {
  return invoke<void>("set_file_sorter_noise_patterns", { patterns });
};

/**
 * Toggles case-sensitive filename matching
 */
export const setFileSorterCaseSensitive = (enabled: boolean) => {
  return invoke<void>("set_file_sorter_case_sensitive", { enabled });
};

/**
 * Toggles self-learning auto-grouping: folders a file was manually
 * forced/dragged into become match candidates for similar unassigned files
 */
export const setFileSorterAutoGroupSimilar = (enabled: boolean) => {
  return invoke<void>("set_file_sorter_auto_group_similar", { enabled });
};

/**
 * Toggles substring-match bypass: a folder whose name appears literally
 * inside a file's name is treated as a full match regardless of threshold
 */
export const setFileSorterSubstringMatch = (enabled: boolean) => {
  return invoke<void>("set_file_sorter_substring_match", { enabled });
};

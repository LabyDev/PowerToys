import { invoke } from "@tauri-apps/api/core";
import {
  AppStateData,
  FileScore,
  RandomiserPreset,
} from "../../types/filerandomiser";
import { Bookmark } from "../../types/common";

export const getAppState = () => invoke<AppStateData>("get_app_state");

export const updateAppState = (newData: AppStateData) =>
  invoke("update_app_state", { newData });

export const addPathViaDialog = (label: string) =>
  invoke("add_path_via_dialog", { label });

export const removePath = (id: number) =>
  invoke<boolean>("remove_path", { id });

export const crawlPaths = (
  globalBookmarks: Bookmark[],
  localBookmarks: Bookmark[],
) => invoke("crawl_paths", { globalBookmarks, localBookmarks });

export const openFileById = (id: number, force = false) =>
  invoke("open_file_by_id", { id, force });

export const pickRandomFile = () => invoke("pick_random_file");

export const openPath = (path: string) => invoke("open_path", { path });

export const setPresetPathWeights = (weights: Record<string, number>) =>
  invoke("set_preset_path_weights", { weights });

export const updateFileBookmark = (
  hash: string,
  color: string | null,
  isGlobal: boolean,
) => invoke<void>("update_file_bookmark", { hash, color, isGlobal });

export const getFileScores = () => invoke<FileScore[]>("get_file_scores");

export const updateFileBookmarksBulk = (
  hashes: string[],
  color: string | null,
  isGlobal: boolean,
) => invoke<void>("update_file_bookmarks_bulk", { hashes, color, isGlobal });

export const saveCsv = (filename: string, content: string) =>
  invoke<void>("save_csv", { filename, content });

export const exportBookmarks = (bookmarks: Bookmark[], filename: string) =>
  invoke<void>("export_bookmarks", { bookmarks, filename });

export const randomiserLaunch = (
  path: string | null,
  preset: string | null,
  pick: boolean,
) =>
  invoke<RandomiserPreset | null>("randomiser_launch", { path, preset, pick });

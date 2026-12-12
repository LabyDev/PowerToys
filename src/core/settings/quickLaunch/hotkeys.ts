/**
 * Pure helpers and constants for the quick launch settings UI.
 *
 * Used by QuickLaunchSettings, QuickLaunchEntryCard, HotkeyInput and
 * LinuxHotkeyCommand. Nothing here renders anything, so it is easy to test.
 */

import type { KeyboardEvent } from "react";
import { platform } from "@tauri-apps/plugin-os";
import {
  QuickLaunchAction,
  QuickLaunchEntry,
  QuickLaunchShowIn,
} from "../../../types/settings";

/**
 * True when running on Linux. Windows registers hotkeys and context menu
 * entries for us; on Linux the user has to bind the hotkey themselves, so
 * several parts of the UI differ.
 */
export const isLinux = platform() === "linux";

/** Every action an entry can run, in the order shown in the dropdown. */
export const ACTIONS: QuickLaunchAction[] = [
  "randomise-folder",
  "pick-folder",
  "open-preset",
  "pick-preset",
  "sort-folder",
  "audit-folder",
];

/** Where an entry can appear in the file manager context menu. */
export const SHOW_IN: QuickLaunchShowIn[] = [
  "folder",
  "folderBackground",
  "desktop",
];

/**
 * Preset actions work on a saved preset instead of a folder. They are the only
 * ones that make sense on the desktop background, and the only ones that need
 * a preset picked.
 */
export const isPresetAction = (action: QuickLaunchAction) =>
  action === "open-preset" || action === "pick-preset";

/**
 * Turns a key press into "Ctrl+Alt+K" or "Ctrl+Shift+Alt+K".
 *
 * Returns null when the combination is not allowed. We require Ctrl+Alt and
 * forbid Meta (the Windows key) so a shortcut cannot collide with the OS ones.
 * Only letters, digits and F1 to F24 are accepted as the final key.
 */
export const hotkeyFromEvent = (e: KeyboardEvent): string | null => {
  if (!e.ctrlKey || !e.altKey || e.metaKey) return null;

  const isLetterOrDigit = /^[a-z0-9]$/i.test(e.key);
  const isFunctionKey = /^F([1-9]|1[0-9]|2[0-4])$/.test(e.key);

  let key: string | null = null;
  if (isLetterOrDigit) key = e.key.toUpperCase();
  else if (isFunctionKey) key = e.key;
  if (!key) return null;

  const shift = e.shiftKey ? "Shift+" : "";
  return `Ctrl+${shift}Alt+${key}`;
};

/** True when another entry already uses the same hotkey as `entry`. */
export const hasHotkeyClash = (
  entries: QuickLaunchEntry[],
  entry: QuickLaunchEntry,
) => {
  if (!entry.hotkey) return false;
  return entries.some((o) => o.id !== entry.id && o.hotkey === entry.hotkey);
};

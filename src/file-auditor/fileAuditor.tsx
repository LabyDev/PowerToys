import {
  ActionIcon,
  Box,
  Button,
  Checkbox,
  Divider,
  Group,
  Paper,
  ScrollArea,
  Stack,
  Text,
  Tooltip,
  Transition,
} from "@mantine/core";
import { BookmarkIcon, FolderOpenIcon } from "@phosphor-icons/react";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  useCallback,
  useEffect,
  useEffectEvent,
  useMemo,
  useRef,
  useState,
} from "react";
import { useLocation } from "react-router";
import { modals } from "@mantine/modals";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { useAppSettings } from "../core/hooks/useAppSettings";
import { DEFAULT_BOOKMARK_COLOR_OPTIONS } from "../types/common";
import * as auditorApi from "../core/api/fileAuditorApi";
import type { AuditFileEntry } from "../core/api/fileAuditorApi";
import {
  register as registerShortcut,
  unregister as unregisterShortcut,
} from "@tauri-apps/plugin-global-shortcut";
import "./fileAuditor.css";
import { formatBytes } from "../utils/formatBytes";
import { confirmOpen, isRiskyPath } from "../utils/confirmOpen";
import { displayKey } from "../utils/displayKey";
import { DEFAULT_AUDITOR_KEYBINDS } from "./auditorKeybinds";

function toAccelerator(key: string): string {
  if (key.length === 1) return key.toUpperCase();
  return key;
}

type GroupFile = AuditFileEntry & { globalIdx: number };

// Groups files by their folder relative to `folderPath`, sorted the same
// way the file list is displayed ("." root first, then alphabetically).
// Shared by the on-screen file list and by session resume, so resuming
// can locate a file's *sorted position* the same way the UI computes it.
function buildFileGroups(
  files: AuditFileEntry[],
  folderPath: string | null,
): { relFolder: string; files: GroupFile[] }[] {
  if (!folderPath || !files.length) return [];
  const sep = folderPath.includes("\\") ? "\\" : "/";
  const map = new Map<string, GroupFile[]>();
  for (let i = 0; i < files.length; i++) {
    const file = files[i];
    const parentFull = file.path.substring(0, file.path.lastIndexOf(sep));
    const relFolder = parentFull.startsWith(folderPath)
      ? parentFull.slice(folderPath.length).replace(/^[/\\]/, "") || "."
      : parentFull;
    const group = map.get(relFolder);
    if (group) group.push({ ...file, globalIdx: i });
    else map.set(relFolder, [{ ...file, globalIdx: i }]);
  }
  return Array.from(map.entries())
    .sort(([a], [b]) => {
      if (a === ".") return -1;
      if (b === ".") return 1;
      return a.localeCompare(b);
    })
    .map(([relFolder, files]) => ({ relFolder, files }));
}

function buildSortedIndices(
  files: AuditFileEntry[],
  folderPath: string | null,
): number[] {
  return buildFileGroups(files, folderPath).flatMap((g) =>
    g.files.map((f) => f.globalIdx),
  );
}

const SESSION_KEY = "fileAuditor_session";
type SavedSession = {
  folderPath: string;
  index: number;
  total: number;
  displayIndex?: number;
  // Identify the current file by content (size + mtime) hash, and by path
  // as a fallback, so resuming after the folder changed (a file was
  // renamed/added/removed while away) still lands on the right file
  // instead of a raw array index that may now point elsewhere.
  path?: string;
  hash?: string;
};
const loadSession = (): SavedSession | null => {
  try {
    return JSON.parse(localStorage.getItem(SESSION_KEY) ?? "null");
  } catch {
    return null;
  }
};
const saveSession = (
  folderPath: string,
  index: number,
  total: number,
  displayIndex?: number,
  path?: string,
  hash?: string,
) =>
  localStorage.setItem(
    SESSION_KEY,
    JSON.stringify({ folderPath, index, total, displayIndex, path, hash }),
  );
const clearSession = () => localStorage.removeItem(SESSION_KEY);

// Opens a file, first asking the user if it is an executable type.
// Resolves false when the user declined.
const openAuditFileConfirmed = async (
  path: string,
  track: boolean,
): Promise<boolean> => {
  if (
    isRiskyPath(path) &&
    !(await confirmOpen(path.split(/[\\/]/).pop() ?? path))
  )
    return false;
  await auditorApi.openAuditFile(path, track);
  return true;
};

const FileAuditor = () => {
  const location = useLocation();
  const { t } = useTranslation();
  const { settings, globalBookmarks, setGlobalBookmarks } = useAppSettings();

  const [files, setFiles] = useState<AuditFileEntry[]>([]);
  const [index, setIndex] = useState(0);
  const [isAuditing, setIsAuditing] = useState(false);
  const [folderPath, setFolderPath] = useState<string | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [autoOpen, setAutoOpen] = useState(true);
  const [viewerOpen, setViewerOpen] = useState(false);
  const [savedSession, setSavedSession] = useState<SavedSession | null>(null);

  useEffect(() => {
    setSavedSession(loadSession());
  }, []);

  // Activity re-runs this when the page is shown again, so resume the watcher.
  // Effect Event: reads the latest isAuditing/folderPath, while the effect
  // itself still runs only on show/hide (empty dependency array).
  const resumeWatcher = useEffectEvent(() => {
    if (isAuditing && folderPath)
      auditorApi.watchAuditFolder(folderPath).catch(() => {});
  });

  useEffect(() => {
    resumeWatcher();
    return () => {
      auditorApi.stopWatchingFolder().catch(() => {});
    };
  }, []);

  const autoOpenRef = useRef(true);
  const trackingEnabledRef = useRef(false);
  const sortedIndicesRef = useRef<number[]>([]);

  useEffect(() => {
    autoOpenRef.current = autoOpen;
  }, [autoOpen]);

  useEffect(() => {
    trackingEnabledRef.current =
      settings?.fileAuditor?.allowProcessTracking ?? false;
  }, [settings?.fileAuditor?.allowProcessTracking]);

  const indexRef = useRef(0);
  const filesRef = useRef<AuditFileEntry[]>([]);
  const scrollRef = useRef<HTMLDivElement>(null);

  const fileGroups = useMemo(
    () => buildFileGroups(files, folderPath),
    [files, folderPath],
  );

  const sortedPos = useMemo(
    () =>
      fileGroups.flatMap((g) => g.files.map((f) => f.globalIdx)).indexOf(index),
    [fileGroups, index],
  );

  useEffect(() => {
    indexRef.current = index;
    if (isAuditing && folderPath) {
      const current = filesRef.current[index];
      saveSession(
        folderPath,
        index,
        filesRef.current.length,
        sortedPos >= 0 ? sortedPos : undefined,
        current?.path,
        current?.hash,
      );
    }
  }, [index, isAuditing, folderPath, sortedPos]);
  useEffect(() => {
    filesRef.current = files;
  }, [files]);

  const bookmarkColors =
    settings?.bookmarkColors ?? DEFAULT_BOOKMARK_COLOR_OPTIONS;

  useEffect(() => {
    sortedIndicesRef.current = fileGroups.flatMap((g) =>
      g.files.map((f) => f.globalIdx),
    );
  }, [fileGroups]);

  type VirtualRow =
    | { type: "header"; label: string; key: string }
    | { type: "file"; file: GroupFile; key: string };

  const virtualRows = useMemo<VirtualRow[]>(
    () =>
      fileGroups.flatMap(({ relFolder, files: gf }) => [
        {
          type: "header" as const,
          label: relFolder === "." ? t("fileAuditor.rootFolder") : relFolder,
          key: `h:${relFolder}`,
        },
        ...gf.map((file) => ({ type: "file" as const, file, key: file.path })),
      ]),
    [fileGroups, t],
  );

  const rowVirtualizer = useVirtualizer({
    count: virtualRows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: (i) => (virtualRows[i]?.type === "header" ? 36 : 30),
    overscan: 15,
  });

  // Effect Event: the virtualizer and rows change identity every render, but
  // we only want to scroll when the selected index changes.
  const scrollToCurrent = useEffectEvent(() => {
    const idx = virtualRows.findIndex(
      (r) => r.type === "file" && r.file.globalIdx === index,
    );
    if (idx !== -1) rowVirtualizer.scrollToIndex(idx, { align: "center" });
  });

  useEffect(() => {
    scrollToCurrent();
  }, [index]);

  // Removes the file at `idx` (from an explicit delete, or a watcher-detected
  // external delete) and, if it was the current file, advances to the next
  // one in sorted order. If a different file was removed, the current
  // selection is kept pointed at the same file.
  const removeFileAt = useCallback(async (idx: number) => {
    const f = filesRef.current;
    const file = f[idx];
    if (!file) return;

    const remaining = f.filter((_, i) => i !== idx);
    filesRef.current = remaining;
    setFiles(remaining);

    if (!remaining.length) {
      setViewerOpen(false);
      setIsAuditing(false);
      return;
    }

    // Find next file in sorted visual order, skipping the removed entry.
    // sortedIndicesRef still has old indices; map them to remaining via path lookup.
    const remainingPaths = new Set(remaining.map((x) => x.path));
    const nextSorted = sortedIndicesRef.current
      .filter((gi) => f[gi] && remainingPaths.has(f[gi].path))
      .map((gi) => remaining.findIndex((x) => x.path === f[gi].path));
    const sortedPos = sortedIndicesRef.current.indexOf(idx);

    const wasCurrent = idx === indexRef.current;
    let nextIdx = wasCurrent
      ? (nextSorted[Math.min(sortedPos, nextSorted.length - 1)] ??
        Math.min(idx, remaining.length - 1))
      : remaining.findIndex((x) => x.path === f[indexRef.current]?.path);
    if (nextIdx === -1)
      nextIdx =
        nextSorted[Math.min(sortedPos, nextSorted.length - 1)] ??
        Math.min(idx, remaining.length - 1);

    indexRef.current = nextIdx;
    setIndex(nextIdx);
    if (wasCurrent && autoOpenRef.current) {
      if (
        await openAuditFileConfirmed(
          remaining[nextIdx].path,
          trackingEnabledRef.current,
        )
      )
        setViewerOpen(true);
    }
  }, []);

  // Updates the path/name of a file that was renamed externally (e.g. by an
  // image viewer correcting a mismatched extension) without disturbing the
  // current selection.
  const renameFileInPlace = useCallback((fromPath: string, toPath: string) => {
    const f = filesRef.current;
    const idx = f.findIndex((x) => x.path === fromPath);
    if (idx === -1) return;
    const sep = toPath.includes("\\") ? "\\" : "/";
    const name = toPath.slice(toPath.lastIndexOf(sep) + 1);
    const updated = f.map((x, i) =>
      i === idx ? { ...x, path: toPath, name } : x,
    );
    filesRef.current = updated;
    setFiles(updated);
  }, []);

  useEffect(() => {
    let unlistenRenamed: (() => void) | null = null;
    let unlistenRemoved: (() => void) | null = null;
    let cancelled = false;

    listen<{ fromPath: string; toPath: string }>(
      "audit-file-renamed",
      (event) => {
        renameFileInPlace(event.payload.fromPath, event.payload.toPath);
        auditorApi.renameTrackedFile(
          event.payload.fromPath,
          event.payload.toPath,
        );
      },
    ).then((fn) => {
      if (cancelled) fn();
      else unlistenRenamed = fn;
    });

    listen<{ path: string }>("audit-file-removed", (event) => {
      const idx = filesRef.current.findIndex(
        (x) => x.path === event.payload.path,
      );
      if (idx !== -1) removeFileAt(idx);
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenRemoved = fn;
    });

    return () => {
      cancelled = true;
      if (unlistenRenamed) unlistenRenamed();
      if (unlistenRemoved) unlistenRemoved();
    };
  }, [renameFileInPlace, removeFileAt]);

  const jumpTo = useCallback(
    async (idx: number) => {
      const f = filesRef.current;
      if (!f[idx]) return;
      if (
        trackingEnabledRef.current &&
        idx !== indexRef.current &&
        f[indexRef.current]
      )
        await auditorApi.closeTrackedFile(f[indexRef.current].path);
      indexRef.current = idx;
      setIndex(idx);
      if (autoOpenRef.current) {
        try {
          if (
            await openAuditFileConfirmed(
              f[idx].path,
              trackingEnabledRef.current,
            )
          )
            setViewerOpen(true);
        } catch (err) {
          if (err === "file_not_found") await removeFileAt(idx);
          else console.error("Open failed:", err);
        }
      }
    },
    [removeFileAt],
  );

  const currentFile = isAuditing ? (files[index] ?? null) : null;
  const currentBookmark = currentFile
    ? globalBookmarks?.find((b) => b.hash === currentFile.hash)
    : null;

  const navigate = useCallback(
    async (delta: number) => {
      const f = filesRef.current;
      const order = sortedIndicesRef.current;
      if (!f.length || !order.length) return;
      const currentPos = order.indexOf(indexRef.current);
      const startPos = currentPos === -1 ? 0 : currentPos;
      const nextPos = Math.max(0, Math.min(startPos + delta, order.length - 1));
      const next = order[nextPos];
      if (trackingEnabledRef.current && f[indexRef.current])
        await auditorApi.closeTrackedFile(f[indexRef.current].path);
      indexRef.current = next;
      setIndex(next);
      if (autoOpenRef.current) {
        try {
          if (
            await openAuditFileConfirmed(
              f[next].path,
              trackingEnabledRef.current,
            )
          )
            setViewerOpen(true);
        } catch (err) {
          if (err === "file_not_found") await removeFileAt(next);
          else console.error("Open failed:", err);
        }
      }
    },
    [removeFileAt],
  );

  const deletingRef = useRef(false);

  const deleteFile = useCallback(async () => {
    if (deletingRef.current) return;
    const file = filesRef.current[indexRef.current];
    if (!file) return;

    deletingRef.current = true;
    try {
      try {
        await auditorApi.deleteToTrash(file.path);
      } catch (err) {
        if (err !== "file_not_found") {
          console.error("Delete failed:", err);
          return;
        }
      }

      // Look the file up by path: the list may have changed during the await.
      const idx = filesRef.current.findIndex((x) => x.path === file.path);
      if (idx !== -1) await removeFileAt(idx);
    } finally {
      deletingRef.current = false;
    }
  }, [removeFileAt]);

  const setBookmark = useCallback(
    async (slot: number) => {
      const file = filesRef.current[indexRef.current];
      if (!file) return;
      const color = bookmarkColors[slot - 1]?.hex ?? null;
      await setGlobalBookmarks((existing) => {
        const without = existing.filter((b) => b.hash !== file.hash);
        return color
          ? [...without, { path: file.path, hash: file.hash, color }]
          : without;
      });
    },
    [bookmarkColors, setGlobalBookmarks],
  );

  const clearBookmark = useCallback(async () => {
    const file = filesRef.current[indexRef.current];
    if (!file) return;
    await setGlobalBookmarks((existing) =>
      existing.filter((b) => b.hash !== file.hash),
    );
  }, [setGlobalBookmarks]);

  const onKey = useEffectEvent(async (e: KeyboardEvent) => {
    const kb = settings?.fileAuditor?.keybinds ?? DEFAULT_AUDITOR_KEYBINDS;
    const tag = (e.target as HTMLElement).tagName;
    if (tag === "INPUT" || tag === "TEXTAREA") return;
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const key = e.key.toLowerCase();
    const isNav =
      key === kb.prev.toLowerCase() || key === kb.next.toLowerCase();
    if (e.repeat && !isNav) return;
    if (key === kb.prev.toLowerCase()) await navigate(-1);
    else if (key === kb.next.toLowerCase()) await navigate(1);
    else if (key === kb.delete.toLowerCase()) await deleteFile();
    else if (key === kb.clearBookmark.toLowerCase()) await clearBookmark();
    else if (
      (kb.closeViewer ?? "w").toLowerCase() === key &&
      autoOpen &&
      filesRef.current[indexRef.current] &&
      !(
        (settings?.fileAuditor?.globalCloseViewerShortcut ?? false) &&
        (settings?.fileAuditor?.allowProcessTracking ?? false)
      )
    ) {
      setViewerOpen(false);
      await auditorApi.closeTrackedFile(
        filesRef.current[indexRef.current].path,
      );
    } else if (key === kb.stop.toLowerCase()) {
      if (
        (settings?.fileAuditor?.allowProcessTracking ?? false) &&
        filesRef.current[indexRef.current]
      )
        await auditorApi.forgetTrackedFile(
          filesRef.current[indexRef.current].path,
        );
      await auditorApi.stopWatchingFolder();
      clearSession();
      setIsAuditing(false);
    } else {
      const effectiveBookmarkKeys = bookmarkColors.map(
        (_, i) => kb.bookmarks[i] ?? String(i + 1),
      );
      const slot = effectiveBookmarkKeys.findIndex(
        (k) => k.toLowerCase() === key,
      );
      if (slot !== -1) await setBookmark(slot + 1);
    }
  });

  useEffect(() => {
    if (!isAuditing) return;
    const onKeyDown = (e: KeyboardEvent) => onKey(e);
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isAuditing]);

  const allowTracking = settings?.fileAuditor?.allowProcessTracking ?? false;

  useEffect(() => {
    const globalEnabled =
      settings?.fileAuditor?.globalCloseViewerShortcut ?? false;
    if (
      !isAuditing ||
      !autoOpen ||
      !allowTracking ||
      !globalEnabled ||
      !viewerOpen
    )
      return;
    const kb = settings?.fileAuditor?.keybinds ?? DEFAULT_AUDITOR_KEYBINDS;
    const accelerator = toAccelerator(kb.closeViewer ?? "w");
    registerShortcut(accelerator, (event) => {
      if (event.state !== "Pressed") return;
      const f = filesRef.current[indexRef.current];
      if (f) {
        setViewerOpen(false);
        auditorApi.closeTrackedFile(f.path);
      }
    }).catch(console.error);
    return () => {
      unregisterShortcut(accelerator).catch(() => {});
    };
  }, [isAuditing, autoOpen, allowTracking, settings, viewerOpen]);

  const loadFolder = async (path: string) => {
    setIsLoading(true);
    try {
      const result = await auditorApi.auditListFiles(path);
      setFolderPath(path);
      setFiles(result);
      filesRef.current = result;
    } catch (err) {
      console.error("Failed to list folder:", err);
    } finally {
      setIsLoading(false);
    }
  };

  const handlePickFolder = async () => {
    const path = await auditorApi.pickAuditFolder();
    if (path) await loadFolder(path);
  };

  // Folder handed over by a launch request (handled once per navigation)
  const handledLaunchKey = useRef<string | null>(null);
  // Effect Event: reads the latest location.state and t without retriggering
  // the effect, which must run only when the navigation key changes.
  const handleLaunch = useEffectEvent(() => {
    if (handledLaunchKey.current === location.key) return;
    handledLaunchKey.current = location.key;
    const launchPath = (location.state as { launchPath?: string } | null)
      ?.launchPath;
    if (!launchPath) return;
    auditorApi
      .openAuditFolder(launchPath)
      .then(loadFolder)
      .catch(() =>
        modals.open({
          title: t("launch.title"),
          children: t("launch.pathNotFound", { path: launchPath }),
        }),
      );
  });

  useEffect(() => {
    handleLaunch();
  }, [location.key]);

  const handleStart = async () => {
    if (!files.length) return;
    const startIdx = sortedIndicesRef.current[0] ?? 0;
    clearSession();
    setIndex(startIdx);
    indexRef.current = startIdx;
    setIsAuditing(true);
    if (folderPath) await auditorApi.watchAuditFolder(folderPath);
    if (autoOpen) {
      if (
        await openAuditFileConfirmed(
          files[startIdx].path,
          trackingEnabledRef.current,
        )
      )
        setViewerOpen(true);
    }
  };

  const handleResume = async () => {
    if (!savedSession) return;
    setFolderPath(savedSession.folderPath);
    setIsLoading(true);
    try {
      const result = await auditorApi.auditListFiles(savedSession.folderPath);
      setFiles(result);
      filesRef.current = result;

      // Nothing left to audit: drop the stale session instead of auditing index -1.
      if (!result.length) {
        clearSession();
        setSavedSession(null);
        return;
      }

      // Prefer relocating the exact file we left off on (matched by content
      // hash, which survives a rename since it's derived from size+mtime,
      // then by path as a secondary check) so a renamed/moved file doesn't
      // land us somewhere else. Only if that file is genuinely gone do we
      // fall back to the saved sorted position, re-resolved against the
      // freshly loaded list, rather than reusing a raw array index that may
      // now point at an unrelated file.
      let resumeIdx = savedSession.hash
        ? result.findIndex((f) => f.hash === savedSession.hash)
        : -1;
      if (resumeIdx === -1 && savedSession.path)
        resumeIdx = result.findIndex((f) => f.path === savedSession.path);
      if (resumeIdx === -1) {
        const order = buildSortedIndices(result, savedSession.folderPath);
        const pos = Math.min(
          savedSession.displayIndex ?? savedSession.index,
          order.length - 1,
        );
        resumeIdx =
          order[pos] ?? Math.min(savedSession.index, result.length - 1);
      }
      setIndex(resumeIdx);
      indexRef.current = resumeIdx;
      setIsAuditing(true);
      await auditorApi.watchAuditFolder(savedSession.folderPath);
      if (autoOpenRef.current && result[resumeIdx]) {
        if (
          await openAuditFileConfirmed(
            result[resumeIdx].path,
            trackingEnabledRef.current,
          )
        )
          setViewerOpen(true);
      }
      setSavedSession(null);
    } catch (err) {
      console.error("Failed to resume session:", err);
      clearSession();
      setSavedSession(null);
    } finally {
      setIsLoading(false);
    }
  };

  const handleDiscard = () => {
    clearSession();
    setSavedSession(null);
  };

  const bookmarkColor = currentBookmark?.color ?? null;
  const kb = settings?.fileAuditor?.keybinds ?? DEFAULT_AUDITOR_KEYBINDS;

  if (isAuditing && currentFile) {
    return (
      <Box className="audit-fullscreen">
        <Group justify="space-between" align="center">
          <Text size="xl" fw={600}>
            {Math.max(0, sortedPos) + 1} / {files.length}
          </Text>
          <Button
            size="xs"
            variant="subtle"
            color="red"
            onClick={async () => {
              if (
                trackingEnabledRef.current &&
                filesRef.current[indexRef.current]
              )
                await auditorApi.forgetTrackedFile(
                  filesRef.current[indexRef.current].path,
                );
              await auditorApi.stopWatchingFolder();
              clearSession();
              setIsAuditing(false);
            }}
          >
            {t("fileAuditor.stopAudit")} [{displayKey(kb.stop)}]
          </Button>
        </Group>

        <Box className="audit-body">
          {/* Left column: file info + controls */}
          <Box className="audit-left">
            <Box
              style={{
                flex: 1,
                display: "flex",
                flexDirection: "column",
                justifyContent: "center",
              }}
            >
              <Stack gap="xs" className="audit-file-info">
                <Transition
                  mounted={!!bookmarkColor}
                  transition="fade"
                  duration={200}
                >
                  {(styles) => (
                    <Box
                      style={{
                        ...styles,
                        display: "inline-block",
                        alignSelf: "flex-start",
                        background: (bookmarkColor ?? "#888") + "28",
                        border: `1px solid ${bookmarkColor ?? "#888"}`,
                        borderRadius: 4,
                        padding: "2px 10px",
                        color: bookmarkColor ?? "#888",
                        fontSize: "0.7rem",
                        fontWeight: 700,
                        letterSpacing: "0.08em",
                        textTransform: "uppercase",
                      }}
                    >
                      {t("fileAuditor.bookmarked")}
                    </Box>
                  )}
                </Transition>
                <Text
                  fw={700}
                  className="audit-filename"
                  style={{ fontSize: "2rem" }}
                >
                  {currentFile.name}
                </Text>
                <Text size="md" c="dimmed" className="audit-filepath">
                  {currentFile.path}
                </Text>
                <Group gap="md">
                  <Text size="sm" c="dimmed">
                    {formatBytes(currentFile.size)}
                  </Text>
                  {currentFile.modifiedAt && (
                    <Text size="sm" c="dimmed">
                      {new Date(currentFile.modifiedAt).toLocaleString()}
                    </Text>
                  )}
                </Group>
              </Stack>
            </Box>

            <Stack gap="sm">
              <Group gap="xs" align="center">
                {bookmarkColors.map(({ hex, label }, i) => (
                  <Box
                    key={hex}
                    onClick={() => setBookmark(i + 1)}
                    title={`${label} [${i + 1}]`}
                    style={{
                      width: 28,
                      height: 28,
                      borderRadius: "50%",
                      background: hex,
                      cursor: "pointer",
                      border:
                        currentBookmark?.color === hex
                          ? "3px solid white"
                          : "2px solid transparent",
                      outline:
                        currentBookmark?.color === hex
                          ? "2px solid rgba(255,255,255,0.4)"
                          : "none",
                    }}
                  />
                ))}
                <Button size="xs" variant="subtle" onClick={clearBookmark}>
                  {t("fileAuditor.clearBookmark")} [
                  {displayKey(kb.clearBookmark)}]
                </Button>
              </Group>
              <Group gap="md">
                <Button
                  variant="default"
                  size="md"
                  onClick={() => navigate(-1)}
                >
                  ← {t("fileAuditor.keyPrev")} [{displayKey(kb.prev)}]
                </Button>
                <Button variant="default" size="md" onClick={() => navigate(1)}>
                  {t("fileAuditor.keyNext")} [{displayKey(kb.next)}] →
                </Button>
                <Button color="red" size="md" onClick={deleteFile}>
                  {t("fileAuditor.keyDelete")} [{displayKey(kb.delete)}]
                </Button>
                {autoOpen && allowTracking && (
                  <Button
                    variant="default"
                    size="md"
                    onClick={async () => {
                      const f = filesRef.current[indexRef.current];
                      if (f) {
                        setViewerOpen(false);
                        await auditorApi.closeTrackedFile(f.path);
                      }
                    }}
                  >
                    {t("fileAuditor.keyCloseViewer")} [
                    {displayKey(kb.closeViewer ?? "w")}]
                  </Button>
                )}
              </Group>
            </Stack>
          </Box>

          {/* Right column: file tree */}
          <ScrollArea
            className="audit-file-list"
            p="xs"
            viewportRef={scrollRef}
          >
            <Box
              style={{
                height: rowVirtualizer.getTotalSize(),
                position: "relative",
              }}
            >
              {rowVirtualizer.getVirtualItems().map((virtualItem) => {
                const row = virtualRows[virtualItem.index];
                return (
                  <Box
                    key={row.key}
                    style={{
                      position: "absolute",
                      top: 0,
                      left: 0,
                      width: "100%",
                      transform: `translateY(${virtualItem.start}px)`,
                    }}
                  >
                    {row.type === "header" ? (
                      <Divider
                        label={row.label}
                        labelPosition="left"
                        mt={virtualItem.index > 0 ? "sm" : 0}
                        mb="xs"
                      />
                    ) : (
                      (() => {
                        const { file } = row;
                        const isCurrent = file.globalIdx === index;
                        const fileBm = globalBookmarks?.find(
                          (b) => b.hash === file.hash,
                        );
                        return (
                          <Box
                            onClick={() => jumpTo(file.globalIdx)}
                            className="audit-item"
                            style={{
                              padding: "5px 8px 5px 14px",
                              borderRadius: 4,
                              cursor: "pointer",
                              borderLeft: `3px solid ${isCurrent ? "var(--mantine-color-blue-6)" : "transparent"}`,
                              background: isCurrent
                                ? "rgba(34,139,230,0.12)"
                                : "transparent",
                              fontWeight: isCurrent ? 600 : 400,
                              transition: "background 0.15s ease",
                            }}
                          >
                            <Group gap={4} align="center" wrap="nowrap">
                              <Text size="sm" truncate style={{ flex: 1 }}>
                                {file.name}
                              </Text>
                              {fileBm && (
                                <BookmarkIcon
                                  size={18}
                                  weight="fill"
                                  style={{
                                    color: fileBm.color ?? undefined,
                                    flexShrink: 0,
                                  }}
                                />
                              )}
                              <Tooltip
                                label={t("fileAuditor.revealInFolder")}
                                withArrow
                              >
                                <ActionIcon
                                  size="xs"
                                  variant="subtle"
                                  className="audit-item-action"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    auditorApi.revealInExplorer(file.path);
                                    jumpTo(file.globalIdx);
                                  }}
                                >
                                  <FolderOpenIcon size={12} />
                                </ActionIcon>
                              </Tooltip>
                            </Group>
                          </Box>
                        );
                      })()
                    )}
                  </Box>
                );
              })}
            </Box>
          </ScrollArea>
        </Box>
      </Box>
    );
  }

  return (
    <Box p="md" h="92vh" className="audit-setup">
      <Stack gap="md" style={{ maxWidth: 480, width: "100%" }}>
        <Text size="xl" fw={700}>
          {t("fileAuditor.title")}
        </Text>
        <Text size="sm" c="dimmed">
          {t("fileAuditor.description")}
        </Text>
        <Group>
          <Button onClick={handlePickFolder} loading={isLoading}>
            {folderPath
              ? t("fileAuditor.changeFolder")
              : t("fileAuditor.pickFolder")}
          </Button>
          <Transition mounted={!!folderPath} transition="fade" duration={250}>
            {(styles) => (
              <Text
                size="xs"
                c="dimmed"
                style={{
                  flex: 1,
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                  ...styles,
                }}
              >
                {folderPath}
              </Text>
            )}
          </Transition>
        </Group>
        {files.length > 0 && (
          <Text size="sm">
            {t("fileAuditor.filesFound", { count: files.length })}
          </Text>
        )}
        {savedSession && (
          <Paper withBorder p="md" radius="md">
            <Stack gap="xs">
              <Text fw={600}>{t("fileAuditor.resumeSession")}</Text>
              <Text size="sm" c="dimmed" truncate>
                {t("fileAuditor.resumeFolder", {
                  path: savedSession.folderPath,
                })}
              </Text>
              <Text size="sm">
                {t("fileAuditor.resumeFrom", {
                  index: (savedSession.displayIndex ?? savedSession.index) + 1,
                  total: savedSession.total,
                })}
              </Text>
              <Group gap="xs">
                <Button size="xs" onClick={handleResume} loading={isLoading}>
                  {t("fileAuditor.resume")}
                </Button>
                <Button
                  size="xs"
                  variant="subtle"
                  color="red"
                  onClick={handleDiscard}
                >
                  {t("fileAuditor.discardSession")}
                </Button>
              </Group>
            </Stack>
          </Paper>
        )}
        <Checkbox
          label={
            settings?.fileAuditor?.allowProcessTracking
              ? t("fileAuditor.autoOpenTracked")
              : t("fileAuditor.autoOpen")
          }
          description={t("fileAuditor.autoOpenDescription")}
          checked={autoOpen}
          onChange={(e) => setAutoOpen(e.currentTarget.checked)}
        />
        <Button onClick={handleStart} disabled={!files.length}>
          {t("fileAuditor.startAudit")}
        </Button>
      </Stack>
    </Box>
  );
};

export default FileAuditor;

import { useState, useEffect, useEffectEvent, useMemo, useRef } from "react";
import { useLocation } from "react-router";
import { modals } from "@mantine/modals";
import {
  Box,
  Group,
  Stack,
  LoadingOverlay,
  Badge,
  ScrollArea,
  Code,
  Slider,
  Text,
  Divider,
} from "@mantine/core";
import { useDebouncedCallback } from "@mantine/hooks";
import { useTranslation } from "react-i18next";
import Section from "../common/section";
import FileSorterToolbar from "./components/toolbar";
import SortPreviewTree from "./components/sortPreviewTree";
import ConsolePanel from "./components/consolePanel";
import ManualGroups from "./components/manualGroups";
import NoisePatterns from "./components/noisePatterns";
import MatchingOptions from "./components/matchingOptions";
import { FileSorterState } from "../types/filesorter";
import { formatBytes } from "../utils/formatBytes";
import { buildSortPreviewTree } from "../core/utilities/buildSortPreviewTree";
import {
  getSortPreview,
  replanSort,
  logFrontend,
  setSimilarityThreshold,
  selectSortDirectory,
  setSortDirectory,
  sortFiles,
  restoreLastSort,
} from "../core/api/fileSorterApi";

const FileSorter = () => {
  const location = useLocation();
  const { t } = useTranslation();

  const [showLoading, setShowLoading] = useState(false);
  const [state, setState] = useState<FileSorterState>({
    currentPath: null,
    similarityThreshold: 60,
    preview: [],
    stats: {
      filesToMove: 0,
      foldersToCreate: 0,
      totalFoldersAffected: 0,
      totalSizeToMove: 0,
    },
    hasRestorePoint: false,
    files: [],
    excludedPaths: new Set(),
    forcedTargets: new Map(),
    manualGroupNames: [],
  });

  const [similarity, setSimilarity] = useState(state.similarityThreshold);
  const [query, setQuery] = useState("");

  // Applies a FileSorterState payload from the backend to component state
  const applyBackendState = (
    backendState: FileSorterState & {
      excludedPaths?: string[];
      forcedTargets?: Record<string, string>;
    },
  ) => {
    setState({
      ...backendState,
      excludedPaths: new Set(backendState.excludedPaths || []),
      forcedTargets: new Map(Object.entries(backendState.forcedTargets || {})),
    });
    setSimilarity(backendState.similarityThreshold);
  };

  // Fetch full state from backend (re-crawls the filesystem)
  const fetchFullState = async () => {
    if (!state.currentPath) return;
    const backendState = await getSortPreview();
    applyBackendState(backendState);
  };

  // Rebuild the plan without re-crawling the filesystem
  const fetchReplan = async () => {
    if (!state.currentPath) return;
    const backendState = await replanSort();
    applyBackendState(backendState);
  };

  // Effect Event: applies the backend response from inside the mount effect
  // using the latest applyBackendState, without making it a dependency.
  const applyPreview = useEffectEvent(
    (backendState: Parameters<typeof applyBackendState>[0]) =>
      applyBackendState(backendState),
  );
  const hasFolder = useEffectEvent(() => !!state.currentPath);

  // Initial fetch on mount. setState happens inside .then, not synchronously.
  useEffect(() => {
    if (!hasFolder()) return;
    getSortPreview().then(applyPreview);
  }, []);

  // Apply similarity threshold. Done from the slider's change handler (debounced)
  // rather than an effect that watches state: it is a reaction to a user action.
  const applyThreshold = useDebouncedCallback(async (threshold: number) => {
    if (!state.currentPath) return;
    if (threshold === state.similarityThreshold) return;

    logFrontend(
      t("fileSorter.toolbar.applyingSimilarity", {
        threshold,
      }),
    );
    setShowLoading(true);
    try {
      await setSimilarityThreshold(threshold);
      await fetchReplan();
    } finally {
      setShowLoading(false);
    }
  }, 300);

  const handleSimilarityChange = (value: number) => {
    setSimilarity(value);
    applyThreshold(value);
  };

  // Refresh preview (full re-crawl)
  const refreshPreview = async () => {
    setShowLoading(true);
    try {
      await fetchFullState();
    } finally {
      setShowLoading(false);
    }
  };

  // Rebuild the plan only (no re-crawl) — for cheap UI changes
  const replanPreview = async () => {
    setShowLoading(true);
    try {
      await fetchReplan();
    } finally {
      setShowLoading(false);
    }
  };

  // Folder selection
  const loadFolder = async (path: string) => {
    logFrontend(t("fileSorter.toolbar.directorySet", { path }));
    setQuery("");

    // update state first
    setState((s) => ({ ...s, currentPath: path }));

    // fetch preview immediately using the selected path
    setShowLoading(true);
    try {
      const backendState: FileSorterState & {
        excludedPaths?: string[];
        forcedTargets?: Record<string, string>;
      } = await getSortPreview();

      setState({
        ...backendState,
        currentPath: path,
        excludedPaths: new Set(backendState.excludedPaths || []),
        forcedTargets: new Map(
          Object.entries(backendState.forcedTargets || {}),
        ),
      });
      setSimilarity(backendState.similarityThreshold);
    } finally {
      setShowLoading(false);
    }
  };

  const handleSelectFolder = async () => {
    const path = await selectSortDirectory();
    if (path) await loadFolder(path);
  };

  // Folder handed over by a launch request (handled once per navigation)
  const handledLaunchKey = useRef<string | null>(null);
  // Effect Event: reads the latest location.state, loadFolder and t, while the
  // effect still runs only when the navigation key changes.
  const handleLaunch = useEffectEvent(() => {
    if (handledLaunchKey.current === location.key) return;
    handledLaunchKey.current = location.key;
    const launchPath = (location.state as { launchPath?: string } | null)
      ?.launchPath;
    if (!launchPath) return;
    setSortDirectory(launchPath)
      .then(() => loadFolder(launchPath))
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

  // Refresh preview manually
  const handleRefresh = async () => {
    if (!state.currentPath) return;
    logFrontend(t("fileSorter.toolbar.refreshingPreview"));
    setQuery("");
    await refreshPreview();
  };

  // Sort files
  const handleSort = async () => {
    if (!state.currentPath) return;
    logFrontend(t("fileSorter.toolbar.sortingFiles"));
    setShowLoading(true);
    try {
      await sortFiles();
    } catch (e) {
      logFrontend(`Sort failed: ${e}`);
    } finally {
      // Backend clears the plan and re-crawls even on failure, so always
      // refresh here to pick up the true post-move state instead of
      // retrying against a stale plan.
      await fetchReplan();
      setShowLoading(false);
    }
  };

  // Restore last sort
  const handleRestore = async () => {
    logFrontend(t("fileSorter.toolbar.restoringLastSort"));
    setShowLoading(true);
    try {
      await restoreLastSort();
      await fetchReplan();
    } finally {
      setShowLoading(false);
    }
  };

  const filteredPreviewTree = useMemo(() => {
    if (!state.currentPath) return null;
    return buildSortPreviewTree(
      state.currentPath,
      state.files.filter((f) =>
        f.name.toLowerCase().includes(query.toLowerCase()),
      ),
      state.preview,
    );
  }, [state.currentPath, state.files, state.preview, query]);

  return (
    <Box p="md" h="92vh">
      <LoadingOverlay visible={showLoading} />

      <Stack h="100%" gap="md">
        <FileSorterToolbar
          query={query}
          onQueryChange={setQuery}
          currentPath={state.currentPath}
          onSelectFolder={handleSelectFolder}
          onSort={handleSort}
          onRestore={handleRestore}
          onRefresh={handleRefresh}
          hasRestorePoint={state.hasRestorePoint}
        />

        <Group align="stretch" style={{ flex: 1, minHeight: 0 }} wrap="nowrap">
          <Section title={t("fileSorter.title")} style={{ flex: 1 }}>
            {filteredPreviewTree ? (
              <SortPreviewTree
                root={filteredPreviewTree.root}
                plannedMovesBySource={filteredPreviewTree.plannedMovesBySource}
                searchQuery={query}
                excludedPaths={state.excludedPaths}
                forcedTargets={state.forcedTargets}
                replanPreview={replanPreview}
              />
            ) : (
              <ScrollArea h="100%" p="xs">
                <Code block>
                  {state.currentPath
                    ? t("fileSorter.preview.ready")
                    : t("fileSorter.preview.selectDirectory")}
                </Code>
              </ScrollArea>
            )}
          </Section>

          <Section
            title={t("fileSorter.configuration")}
            style={{ width: 300, minWidth: 300 }}
          >
            <ScrollArea
              style={{ height: "100%" }}
              scrollbarSize={8}
              type="auto"
            >
              <Stack gap="md" pr="sm">
                <Divider
                  label={t("fileSorter.stats.title") || "Stats"}
                  labelPosition="center"
                />

                <Stack gap="xs" style={{ width: "100%" }}>
                  <Badge
                    variant="light"
                    size="lg"
                    fullWidth
                    styles={{
                      root: {
                        display: "flex", // force block-level flex
                        flexDirection: "column",
                        width: "100%", // fill horizontal space
                        whiteSpace: "normal", // allow wrapping
                        overflow: "visible", // don’t cut off text
                        textAlign: "left",
                      },
                    }}
                  >
                    {t("fileSorter.stats.filesToMove")}:{" "}
                    {state.stats.filesToMove}
                  </Badge>

                  <Badge
                    color="cyan"
                    variant="light"
                    size="lg"
                    fullWidth
                    styles={{
                      root: {
                        display: "flex",
                        flexDirection: "column",
                        width: "100%",
                        whiteSpace: "normal",
                        overflow: "visible",
                        textAlign: "left",
                      },
                    }}
                  >
                    {t("fileSorter.stats.foldersToCreate")}:{" "}
                    {state.stats.foldersToCreate}
                  </Badge>

                  <Badge
                    color="green"
                    variant="light"
                    size="lg"
                    fullWidth
                    styles={{
                      root: {
                        display: "flex",
                        flexDirection: "column",
                        width: "100%",
                        whiteSpace: "normal",
                        overflow: "visible",
                        textAlign: "left",
                      },
                    }}
                  >
                    {t("fileSorter.stats.totalFoldersAffected")}:{" "}
                    {state.stats.totalFoldersAffected}
                  </Badge>

                  <Badge
                    color="orange"
                    variant="light"
                    size="lg"
                    fullWidth
                    styles={{
                      root: {
                        display: "flex",
                        flexDirection: "column",
                        width: "100%",
                        whiteSpace: "normal",
                        overflow: "visible",
                        textAlign: "left",
                      },
                    }}
                  >
                    {t("fileSorter.stats.totalSizeToMove")}:{" "}
                    {formatBytes(state.stats.totalSizeToMove)}
                  </Badge>
                </Stack>

                <Divider />

                <Box>
                  <Text size="sm" fw={500} mb="xs">
                    {t("fileSorter.matchThreshold")}: {similarity}%
                  </Text>
                  <Slider
                    value={similarity}
                    onChange={handleSimilarityChange}
                    min={10}
                    max={100}
                    step={5}
                  />
                </Box>

                <Divider />

                <MatchingOptions
                  disabled={!state.currentPath}
                  replanPreview={replanPreview}
                />

                <Divider />

                <ManualGroups
                  groupNames={state.manualGroupNames}
                  disabled={!state.currentPath}
                  replanPreview={replanPreview}
                />

                <Divider />

                <NoisePatterns
                  disabled={!state.currentPath}
                  replanPreview={replanPreview}
                />
              </Stack>
            </ScrollArea>
          </Section>
        </Group>

        <ConsolePanel currentPath={state.currentPath} searchQuery={query} />
      </Stack>
    </Box>
  );
};

export default FileSorter;

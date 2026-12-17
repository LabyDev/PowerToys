import {
  Box,
  Button,
  Checkbox,
  Divider,
  Group,
  Paper,
  Select,
  Slider,
  Stack,
  Text,
  Title,
} from "@mantine/core";
import { DownloadSimpleIcon } from "@phosphor-icons/react";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { platform } from "@tauri-apps/plugin-os";
import { invoke } from "@tauri-apps/api/core";

import { useAppSettings } from "../hooks/useAppSettings";
import {
  toggleProcessTracking,
  setRandomnessLevel,
} from "../api/appSettingsApi";
import { getPresets } from "../api/presetsApi";
import { exportBookmarks } from "../api/fileRandomiserApi";
import { AppSettings, ColorWeightEntry } from "../../types/settings";
import { DEFAULT_BOOKMARK_COLOR_OPTIONS } from "../../types/common";
import { RandomiserPreset } from "../../types/filerandomiser";
import FolderVarietySettings from "./folderVarietySettings";

const DEFAULT_ENTRY: ColorWeightEntry = { local: 1.0, global: 1.0 };

const sanitizeFilename = (name: string) => name.replace(/[\\/:*?"<>|]/g, "_");

const FileRandomiserSettings = () => {
  const { t } = useTranslation();
  const { settings, setSettings } = useAppSettings();
  const colorOptions =
    settings.bookmarkColors ?? DEFAULT_BOOKMARK_COLOR_OPTIONS;
  const pref = settings.fileRandomiser.bookmarkPreference;

  // Tracks the latest intended settings so rapid, consecutive saves (e.g.
  // toggling two checkboxes back to back) build on top of each other
  // instead of on a stale `settings` snapshot from before the previous
  // save's round trip resolved.
  const settingsRef = useRef(settings);
  useEffect(() => {
    settingsRef.current = settings;
  }, [settings]);

  // platform() is synchronous, so read it once during the first render.
  const [isLinux] = useState(() => {
    try {
      return platform() === "linux";
    } catch (err) {
      console.error("Failed to detect platform:", err);
      return false;
    }
  });

  const [presets, setPresets] = useState<RandomiserPreset[]>([]);
  const [selectedPresetId, setSelectedPresetId] = useState<string | null>(null);

  useEffect(() => {
    getPresets().then(setPresets).catch(console.error);
  }, []);

  const selectedPreset = presets.find((p) => p.id === selectedPresetId);

  const handleExportPresetBookmarks = async () => {
    if (!selectedPreset) return;
    try {
      await exportBookmarks(
        selectedPreset.bookmarks,
        `bookmarks-${sanitizeFilename(selectedPreset.name)}.json`,
      );
    } catch (err) {
      console.error("Failed to export preset bookmarks:", err);
    }
  };

  const [localRandomnessValue, setLocalRandomnessValue] = useState<number>(
    settings.fileRandomiser.randomnessLevel ?? 50,
  );

  // Builds the per-colour weight map shown by the sliders from the persisted preference.
  const buildColorWeights = (
    colors: Record<string, ColorWeightEntry> | undefined,
  ): Record<string, ColorWeightEntry> =>
    Object.fromEntries(
      colorOptions.map(({ hex }) => [hex, colors?.[hex] ?? DEFAULT_ENTRY]),
    );

  // Local slider state for color weights, avoids invoking on every drag tick
  const [localColorWeights, setLocalColorWeights] = useState<
    Record<string, ColorWeightEntry>
  >(() => buildColorWeights(pref?.colors));

  // ---- Sync from external settings changes ----
  // React's "adjust state while rendering" pattern: remember the previous
  // persisted value and re-seed the local copy when it changes, instead of
  // calling setState inside an effect (which costs an extra render pass).

  const persistedRandomness = settings.fileRandomiser.randomnessLevel;
  const [prevRandomness, setPrevRandomness] = useState(persistedRandomness);
  if (prevRandomness !== persistedRandomness) {
    setPrevRandomness(persistedRandomness);
    setLocalRandomnessValue(persistedRandomness ?? 50);
  }

  const [prevColors, setPrevColors] = useState(pref?.colors);
  if (prevColors !== pref?.colors) {
    setPrevColors(pref?.colors);
    setLocalColorWeights(buildColorWeights(pref?.colors));
  }

  // ---- Shared save helper ----

  const saveSettings = async (updated: AppSettings): Promise<void> => {
    settingsRef.current = updated;
    try {
      const result = await invoke<AppSettings>("set_app_settings", {
        settings: updated,
      });
      settingsRef.current = result;
      setSettings(result);
    } catch (err) {
      console.error("Failed to save settings:", err);
    }
  };

  // ---- Process tracking ----

  const handleProcessTrackingToggle = async (
    checked: boolean,
  ): Promise<void> => {
    if (isLinux) return;
    try {
      const updated = await toggleProcessTracking(checked);
      setSettings(updated);
    } catch (err) {
      console.error("Failed to toggle process tracking:", err);
    }
  };

  // ---- Randomness level (debounced) ----

  // Effect Event: always sees the latest settings but does not restart the
  // debounce timer when they change (only slider movement should).
  const persistRandomness = useEffectEvent(async (value: number) => {
    if (value === settings.fileRandomiser.randomnessLevel) return;
    try {
      const updated = await setRandomnessLevel(value);
      setSettings(updated);
    } catch (err) {
      console.error("Failed to update randomness level:", err);
    }
  });

  useEffect(() => {
    const handler = setTimeout(
      () => persistRandomness(localRandomnessValue),
      300,
    );
    return () => clearTimeout(handler);
  }, [localRandomnessValue]);

  // ---- Bookmark preference enabled toggle ----

  const handleBookmarkPrefToggle = async (checked: boolean): Promise<void> => {
    await saveSettings({
      ...settingsRef.current,
      fileRandomiser: {
        ...settingsRef.current.fileRandomiser,
        bookmarkPreference: {
          ...pref,
          enabled: checked,
        },
      },
    });
  };

  // ---- Color weight sliders (debounced) ----
  const colorWeightsDirtyRef = useRef(false);
  const handleColorWeight = (
    hex: string,
    scope: "local" | "global",
    value: number,
  ): void => {
    colorWeightsDirtyRef.current = true;
    setLocalColorWeights((prev: Record<string, ColorWeightEntry>) => ({
      ...prev,
      [hex]: { ...prev[hex], [scope]: value },
    }));
  };

  // Effect Event: reads the latest pref/saveSettings without retriggering the debounce.
  const persistColorWeights = useEffectEvent(
    async (colors: Record<string, ColorWeightEntry>) => {
      colorWeightsDirtyRef.current = false;
      await saveSettings({
        ...settingsRef.current,
        fileRandomiser: {
          ...settingsRef.current.fileRandomiser,
          bookmarkPreference: {
            ...pref,
            colors,
          },
        },
      });
    },
  );

  useEffect(() => {
    if (!colorWeightsDirtyRef.current) return;
    const handler = setTimeout(
      () => persistColorWeights(localColorWeights),
      400,
    );
    return () => clearTimeout(handler);
  }, [localColorWeights]);

  return (
    <Box p="lg" style={{ height: "calc(100vh - 32px)", overflowY: "auto" }}>
      <Paper shadow="sm" p="lg" radius="md" withBorder>
        <Stack gap="xl">
          <Title order={3}>{t("fileRandomiserSettings.title")}</Title>
          <Divider />

          {/* Process tracking */}
          <Stack gap="sm">
            <Title order={4}>
              {t("fileRandomiserSettings.processTracking.title")}
            </Title>
            <Text size="sm" c="dimmed">
              {isLinux
                ? t("fileRandomiserSettings.processTracking.unsupportedOnLinux")
                : t("fileRandomiserSettings.processTracking.description")}
            </Text>
            <Checkbox
              checked={
                isLinux ? false : settings.fileRandomiser.allowProcessTracking
              }
              disabled={isLinux}
              label={t("fileRandomiserSettings.processTracking.checkboxLabel")}
              description={
                isLinux
                  ? t(
                      "fileRandomiserSettings.processTracking.checkboxUnavailable",
                    )
                  : t(
                      "fileRandomiserSettings.processTracking.checkboxDescription",
                    )
              }
              onChange={(e) =>
                handleProcessTrackingToggle(e.currentTarget.checked)
              }
              size="md"
              color="red"
            />

            {/* Bring opened app to the front (Windows only) */}
            <Checkbox
              checked={
                isLinux
                  ? false
                  : (settings.fileRandomiser.focusOpenedApp ?? true)
              }
              disabled={isLinux}
              label={t("fileRandomiserSettings.focusOpenedApp.checkboxLabel")}
              description={t(
                "fileRandomiserSettings.focusOpenedApp.checkboxDescription",
              )}
              onChange={(e) =>
                saveSettings({
                  ...settingsRef.current,
                  fileRandomiser: {
                    ...settingsRef.current.fileRandomiser,
                    focusOpenedApp: e.currentTarget.checked,
                  },
                })
              }
              size="md"
              color="blue"
            />
          </Stack>

          <Divider />

          {/* Randomness */}
          <Stack gap="sm" mb="sm">
            <Title order={4}>
              {t("fileRandomiserSettings.randomness.title")}
            </Title>
            <Text size="sm" c="dimmed">
              {t("fileRandomiserSettings.randomness.description")}
            </Text>
            <Slider
              value={localRandomnessValue}
              onChange={setLocalRandomnessValue}
              min={0}
              max={100}
              step={1}
              marks={[
                {
                  value: 0,
                  label: t("fileRandomiserSettings.randomness.sliderMarks.0"),
                },
                {
                  value: 25,
                  label: t("fileRandomiserSettings.randomness.sliderMarks.25"),
                },
                {
                  value: 50,
                  label: t("fileRandomiserSettings.randomness.sliderMarks.50"),
                },
                {
                  value: 75,
                  label: t("fileRandomiserSettings.randomness.sliderMarks.75"),
                },
                {
                  value: 100,
                  label: t("fileRandomiserSettings.randomness.sliderMarks.100"),
                },
              ]}
            />
          </Stack>

          <Divider />

          {/* Folder variety */}
          <FolderVarietySettings />

          <Divider />

          {/* Bookmark preference */}
          <Stack gap="sm">
            <Title order={4}>
              {t("fileRandomiserSettings.bookmarkPreference.title")}
            </Title>
            <Text size="sm" c="dimmed">
              {t("fileRandomiserSettings.bookmarkPreference.description")}
            </Text>
            <Checkbox
              checked={pref?.enabled ?? false}
              label={t(
                "fileRandomiserSettings.bookmarkPreference.checkboxLabel",
              )}
              onChange={(e) =>
                handleBookmarkPrefToggle(e.currentTarget.checked)
              }
              size="md"
              color="yellow"
            />

            {pref?.enabled && (
              <Stack gap="lg" mt="xs">
                {colorOptions.map(({ hex, label }) => {
                  const entry: ColorWeightEntry =
                    localColorWeights[hex] ?? DEFAULT_ENTRY;
                  return (
                    <Group key={hex} align="flex-start" gap="md" wrap="nowrap">
                      {/* Swatch + label */}
                      <Stack
                        gap={2}
                        align="center"
                        style={{ flexShrink: 0, width: 44 }}
                      >
                        <Box
                          style={{
                            width: 20,
                            height: 20,
                            borderRadius: 4,
                            background: hex,
                          }}
                        />
                        <Text size="xs">{label}</Text>
                      </Stack>

                      {/* Local + global sliders */}
                      <Stack gap={6} style={{ flex: 1 }}>
                        <Group gap="xs" align="center" wrap="nowrap">
                          <Text
                            size="xs"
                            c="dimmed"
                            style={{ width: 42, flexShrink: 0 }}
                          >
                            {t(
                              "fileRandomiserSettings.bookmarkPreference.localLabel",
                            )}
                          </Text>
                          <Slider
                            value={entry.local}
                            onChange={(v: number) =>
                              handleColorWeight(hex, "local", v)
                            }
                            min={0}
                            max={5}
                            step={0.1}
                            style={{ flex: 1 }}
                            color="yellow"
                            label={(v: number) => v.toFixed(1)}
                          />
                          <Text
                            size="xs"
                            ff="monospace"
                            style={{
                              width: 28,
                              flexShrink: 0,
                              textAlign: "right",
                            }}
                          >
                            {entry.local.toFixed(1)}
                          </Text>
                        </Group>

                        <Group gap="xs" align="center" wrap="nowrap">
                          <Text
                            size="xs"
                            c="dimmed"
                            style={{ width: 42, flexShrink: 0 }}
                          >
                            {t(
                              "fileRandomiserSettings.bookmarkPreference.globalLabel",
                            )}
                          </Text>
                          <Slider
                            value={entry.global}
                            onChange={(v: number) =>
                              handleColorWeight(hex, "global", v)
                            }
                            min={0}
                            max={5}
                            step={0.1}
                            style={{ flex: 1 }}
                            color="blue"
                            label={(v: number) => v.toFixed(1)}
                          />
                          <Text
                            size="xs"
                            ff="monospace"
                            style={{
                              width: 28,
                              flexShrink: 0,
                              textAlign: "right",
                            }}
                          >
                            {entry.global.toFixed(1)}
                          </Text>
                        </Group>
                      </Stack>
                    </Group>
                  );
                })}
              </Stack>
            )}
          </Stack>

          <Divider />

          {/* Preset bookmark export */}
          <Stack gap="sm">
            <Title order={4}>
              {t("fileRandomiserSettings.presetBookmarkExport.title")}
            </Title>
            <Text size="sm" c="dimmed">
              {t("fileRandomiserSettings.presetBookmarkExport.description")}
            </Text>
            <Select
              label={t(
                "fileRandomiserSettings.presetBookmarkExport.presetSelectLabel",
              )}
              placeholder={t(
                "fileRandomiserSettings.presetBookmarkExport.presetSelectPlaceholder",
              )}
              value={selectedPresetId}
              onChange={setSelectedPresetId}
              data={presets.map((p) => ({ value: p.id, label: p.name }))}
            />
            <Group gap="sm">
              <Button
                variant="light"
                leftSection={<DownloadSimpleIcon size={16} />}
                onClick={handleExportPresetBookmarks}
                disabled={
                  !selectedPreset || selectedPreset.bookmarks.length === 0
                }
              >
                {t("fileRandomiserSettings.presetBookmarkExport.exportButton")}
              </Button>
            </Group>
            {selectedPreset && selectedPreset.bookmarks.length === 0 && (
              <Text size="xs" c="dimmed">
                {t("fileRandomiserSettings.presetBookmarkExport.noBookmarks")}
              </Text>
            )}
          </Stack>

          <Divider />

          {/* History retention */}
          <Stack gap="sm">
            <Title order={4}>
              {t("fileRandomiserSettings.historyRetention.title")}
            </Title>
            <Text size="sm" c="dimmed">
              {t("fileRandomiserSettings.historyRetention.description")}
            </Text>
            <Select
              value={String(
                settings.fileRandomiser.historyRetentionDays ?? 180,
              )}
              onChange={(v) =>
                saveSettings({
                  ...settingsRef.current,
                  fileRandomiser: {
                    ...settingsRef.current.fileRandomiser,
                    historyRetentionDays: Number(v),
                  },
                })
              }
              data={[
                {
                  value: "30",
                  label: t("fileRandomiserSettings.historyRetention.days30"),
                },
                {
                  value: "90",
                  label: t("fileRandomiserSettings.historyRetention.days90"),
                },
                {
                  value: "180",
                  label: t("fileRandomiserSettings.historyRetention.days180"),
                },
                {
                  value: "365",
                  label: t("fileRandomiserSettings.historyRetention.days365"),
                },
                {
                  value: "0",
                  label: t("fileRandomiserSettings.historyRetention.forever"),
                },
              ]}
              allowDeselect={false}
              style={{ maxWidth: 240 }}
            />
          </Stack>

          <Divider />

          {/* Persist recency */}
          <Stack gap="sm">
            <Title order={4}>
              {t("fileRandomiserSettings.persistRecency.title")}
            </Title>
            <Text size="sm" c="dimmed">
              {t("fileRandomiserSettings.persistRecency.description")}
            </Text>
            <Checkbox
              checked={settings.fileRandomiser.persistRecency ?? false}
              label={t("fileRandomiserSettings.persistRecency.checkboxLabel")}
              onChange={(e) =>
                saveSettings({
                  ...settingsRef.current,
                  fileRandomiser: {
                    ...settingsRef.current.fileRandomiser,
                    persistRecency: e.currentTarget.checked,
                  },
                })
              }
              size="md"
              color="blue"
            />
          </Stack>

          <Divider />

          {/* Path weights */}
          <Stack gap="sm">
            <Title order={4}>
              {t("fileRandomiserSettings.pathWeights.title")}
            </Title>
            <Text size="sm" c="dimmed">
              {t("fileRandomiserSettings.pathWeights.description")}
            </Text>
            <Checkbox
              checked={settings.fileRandomiser.pathWeightsEnabled ?? false}
              label={t("fileRandomiserSettings.pathWeights.checkboxLabel")}
              onChange={(e) =>
                saveSettings({
                  ...settingsRef.current,
                  fileRandomiser: {
                    ...settingsRef.current.fileRandomiser,
                    pathWeightsEnabled: e.currentTarget.checked,
                  },
                })
              }
              size="md"
              color="orange"
            />
          </Stack>

          <Divider />

          {/* Bookmark visibility */}
          <Stack gap="sm">
            <Title order={4}>
              {t("fileRandomiserSettings.bookmarkVisibility.title")}
            </Title>
            <Text size="sm" c="dimmed">
              {t("fileRandomiserSettings.bookmarkVisibility.description")}
            </Text>
            <Checkbox
              checked={settings.fileRandomiser.hideBookmarksUntilHover ?? false}
              label={t(
                "fileRandomiserSettings.bookmarkVisibility.hideUntilHoverLabel",
              )}
              onChange={(e) =>
                saveSettings({
                  ...settingsRef.current,
                  fileRandomiser: {
                    ...settingsRef.current.fileRandomiser,
                    hideBookmarksUntilHover: e.currentTarget.checked,
                  },
                })
              }
              size="md"
              color="grape"
            />
            <Checkbox
              checked={
                settings.fileRandomiser.showBookmarkWhenSelected ?? false
              }
              label={t(
                "fileRandomiserSettings.bookmarkVisibility.showWhenSelectedLabel",
              )}
              onChange={(e) =>
                saveSettings({
                  ...settingsRef.current,
                  fileRandomiser: {
                    ...settingsRef.current.fileRandomiser,
                    showBookmarkWhenSelected: e.currentTarget.checked,
                  },
                })
              }
              size="md"
              color="grape"
            />
          </Stack>
        </Stack>
      </Paper>
    </Box>
  );
};

export default FileRandomiserSettings;

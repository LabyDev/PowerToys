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
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { platform, Platform } from "@tauri-apps/plugin-os";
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

  const [isLinux, setIsLinux] = useState(false);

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

  // Local slider state for color weights — avoids invoking on every drag tick
  const [localColorWeights, setLocalColorWeights] = useState<
    Record<string, ColorWeightEntry>
  >(() =>
    Object.fromEntries(
      colorOptions.map(({ hex }) => [
        hex,
        pref?.colors?.[hex] ?? DEFAULT_ENTRY,
      ]),
    ),
  );

  // ---- Sync from external settings changes ----

  useEffect(() => {
    setLocalRandomnessValue(settings.fileRandomiser.randomnessLevel ?? 50);
  }, [settings.fileRandomiser.randomnessLevel]);

  useEffect(() => {
    setLocalColorWeights(
      Object.fromEntries(
        colorOptions.map(({ hex }) => [
          hex,
          pref?.colors?.[hex] ?? DEFAULT_ENTRY,
        ]),
      ),
    );
  }, [pref?.colors]);

  // ---- OS detection ----

  useEffect(() => {
    try {
      const currentPlatform: Platform = platform();
      setIsLinux(currentPlatform === "linux");
    } catch (err) {
      console.error("Failed to detect platform:", err);
    }
  }, []);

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

  useEffect(() => {
    const handler = setTimeout(async () => {
      if (localRandomnessValue !== settings.fileRandomiser.randomnessLevel) {
        try {
          const updated = await setRandomnessLevel(localRandomnessValue);
          setSettings(updated);
        } catch (err) {
          console.error("Failed to update randomness level:", err);
        }
      }
    }, 300);
    return () => clearTimeout(handler);
  }, [localRandomnessValue]);

  // ---- Bookmark preference enabled toggle ----

  const handleBookmarkPrefToggle = async (checked: boolean): Promise<void> => {
    await saveSettings({
      ...settings,
      fileRandomiser: {
        ...settings.fileRandomiser,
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

  useEffect(() => {
    if (!colorWeightsDirtyRef.current) return;
    const handler = setTimeout(async () => {
      colorWeightsDirtyRef.current = false;
      await saveSettings({
        ...settings,
        fileRandomiser: {
          ...settings.fileRandomiser,
          bookmarkPreference: {
            ...pref,
            colors: localColorWeights,
          },
        },
      });
    }, 400);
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
                  ...settings,
                  fileRandomiser: {
                    ...settings.fileRandomiser,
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
                  ...settings,
                  fileRandomiser: {
                    ...settings.fileRandomiser,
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
                  ...settings,
                  fileRandomiser: {
                    ...settings.fileRandomiser,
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

// "Folder variety" block of the File Randomiser settings: how strongly picks avoid
// repeating a folder, how much small folders are boosted, and how folders are grouped.
// Rendered by filerandomiserSettings.tsx. The weighting itself lives in
// src-tauri/src/file_randomiser/folder_group.rs.

import { Checkbox, Slider, Stack, Text, Title } from "@mantine/core";
import { useEffect, useEffectEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";

import { useAppSettings } from "../hooks/useAppSettings";
import { AppSettings } from "../../types/settings";

type NumericField = "folderStreakStrength" | "folderBalance";

const DEFAULTS: Record<NumericField, number> = {
  folderStreakStrength: 50,
  folderBalance: 0,
};

type VarietySliderProps = {
  field: NumericField;
  label: string;
  description: string;
};

/** A 0 to 100 slider that saves its field 300 ms after the last movement. */
const VarietySlider = ({ field, label, description }: VarietySliderProps) => {
  const { settings, setSettings } = useAppSettings();
  const persisted = settings.fileRandomiser[field] ?? DEFAULTS[field];
  const [value, setValue] = useState<number>(persisted);

  // Re-seed the local copy when the persisted value changes from elsewhere.
  const [prevPersisted, setPrevPersisted] = useState(persisted);
  if (prevPersisted !== persisted) {
    setPrevPersisted(persisted);
    setValue(persisted);
  }

  // Effect Event: reads the latest settings without restarting the debounce timer.
  const persist = useEffectEvent(async (next: number) => {
    if (next === persisted) return;
    const updated: AppSettings = {
      ...settings,
      fileRandomiser: { ...settings.fileRandomiser, [field]: next },
    };
    try {
      const result = await invoke<AppSettings>("set_app_settings", {
        settings: updated,
      });
      setSettings(result);
    } catch (err) {
      console.error(`Failed to save ${field}:`, err);
    }
  });

  useEffect(() => {
    const handler = setTimeout(() => persist(value), 300);
    return () => clearTimeout(handler);
  }, [value]);

  return (
    <Stack gap={4}>
      <Text size="sm" fw={500}>
        {label}
      </Text>
      <Text size="xs" c="dimmed">
        {description}
      </Text>
      <Slider value={value} onChange={setValue} min={0} max={100} step={1} />
    </Stack>
  );
};

const FolderVarietySettings = () => {
  const { t } = useTranslation();
  const { settings, setSettings } = useAppSettings();
  const p = "fileRandomiserSettings.folderVariety";

  const handleTopFolderToggle = async (checked: boolean): Promise<void> => {
    const updated: AppSettings = {
      ...settings,
      fileRandomiser: {
        ...settings.fileRandomiser,
        folderGroupByTopFolder: checked,
      },
    };
    try {
      const result = await invoke<AppSettings>("set_app_settings", {
        settings: updated,
      });
      setSettings(result);
    } catch (err) {
      console.error("Failed to save folderGroupByTopFolder:", err);
    }
  };

  return (
    <Stack gap="md">
      <Title order={4}>{t(`${p}.title`)}</Title>
      <Text size="sm" c="dimmed">
        {t(`${p}.description`)}
      </Text>

      {/* Streak strength */}
      <VarietySlider
        field="folderStreakStrength"
        label={t(`${p}.streakLabel`)}
        description={t(`${p}.streakDescription`)}
      />

      {/* Balance */}
      <VarietySlider
        field="folderBalance"
        label={t(`${p}.balanceLabel`)}
        description={t(`${p}.balanceDescription`)}
      />

      {/* Grouping */}
      <Checkbox
        checked={settings.fileRandomiser.folderGroupByTopFolder ?? false}
        label={t(`${p}.topLabel`)}
        description={t(`${p}.topDescription`)}
        onChange={(e) => handleTopFolderToggle(e.currentTarget.checked)}
        size="md"
        color="teal"
      />
    </Stack>
  );
};

export default FolderVarietySettings;

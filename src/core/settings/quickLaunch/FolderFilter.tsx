/**
 * "Only in these folders" chips plus an add button, for one quick launch entry.
 *
 * Used by QuickLaunchEntryCard, which only renders it when the entry appears
 * in a folder context menu. An empty list means the entry shows everywhere.
 */

import { Button, Group, Pill, Text } from "@mantine/core";
import { FolderOpenIcon } from "@phosphor-icons/react";
import { open } from "@tauri-apps/plugin-dialog";
import { useTranslation } from "react-i18next";

type Props = {
  folders: string[];
  onChange: (folders: string[]) => void;
};

/** Pill styles. See the comment on `root` for why flex is set explicitly. */
const pillStyles = {
  // Deliberate fix: Mantine 9 shrank these chips to ~10px wide inside a
  // wrapping Group. "0 1 auto" lets them size to their text and only shrink
  // (with an ellipsis) when the path is longer than the row.
  root: { flex: "0 1 auto", maxWidth: "100%", minWidth: 0 },
  label: {
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
  },
} as const;

const FolderFilter = ({ folders, onChange }: Props) => {
  const { t } = useTranslation();

  /** Opens the native folder picker and appends the choice (no duplicates). */
  const addFolder = async () => {
    const picked = await open({
      directory: true,
      multiple: false,
      title: t("settingsPage.quickLaunch.foldersPick"),
    });

    // The dialog returns null when cancelled.
    if (typeof picked !== "string" || folders.includes(picked)) return;
    onChange([...folders, picked]);
  };

  const removeFolder = (folder: string) =>
    onChange(folders.filter((f) => f !== folder));

  return (
    <Group gap={6}>
      <Text size="sm" fw={500}>
        {t("settingsPage.quickLaunch.folders")}
      </Text>

      {/* Hint shown while the list is empty */}
      {folders.length === 0 && (
        <Text size="xs" c="dimmed">
          {t("settingsPage.quickLaunch.foldersEverywhere")}
        </Text>
      )}

      {/* One removable chip per folder (full path on hover) */}
      {folders.map((folder) => (
        <Pill
          key={folder}
          title={folder}
          withRemoveButton
          onRemove={() => removeFolder(folder)}
          styles={pillStyles}
        >
          {folder}
        </Pill>
      ))}

      {/* Add button */}
      <Button
        size="compact-xs"
        variant="light"
        leftSection={<FolderOpenIcon size={14} />}
        onClick={addFolder}
      >
        {t("settingsPage.quickLaunch.foldersAdd")}
      </Button>
    </Group>
  );
};

export default FolderFilter;

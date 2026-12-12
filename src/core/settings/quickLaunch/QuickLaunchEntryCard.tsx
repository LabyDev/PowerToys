/**
 * One editable quick launch entry (a single row in the list).
 *
 * Used by QuickLaunchSettings. It is a dumb editor: it never saves anything
 * itself, it reports changes through `onChange` and the parent persists them.
 */

import {
  ActionIcon,
  Checkbox,
  Group,
  Paper,
  Select,
  Stack,
  Text,
  TextInput,
} from "@mantine/core";
import {
  DotsSixVerticalIcon,
  TrashIcon,
  WarningIcon,
} from "@phosphor-icons/react";
import { useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { useTranslation } from "react-i18next";
import { QuickLaunchAction, QuickLaunchEntry } from "../../../types/settings";
import FolderFilter from "./FolderFilter";
import HotkeyInput from "./HotkeyInput";
import LinuxHotkeyCommand from "./LinuxHotkeyCommand";
import { ACTIONS, SHOW_IN, isLinux, isPresetAction } from "./hotkeys";

type Props = {
  entry: QuickLaunchEntry;
  /** Names of saved presets, or null while they are still loading. */
  presetNames: string[] | null;
  /** True when another entry uses the same hotkey. */
  hotkeyClash: boolean;
  onChange: (patch: Partial<QuickLaunchEntry>) => void;
  onRemove: () => void;
};

/**
 * dnd-kit's useSortable makes the card draggable inside the parent's
 * SortableContext. Only the grip icon gets the drag listeners, so text fields
 * and dropdowns inside the card stay usable with the mouse.
 */
const QuickLaunchEntryCard = ({
  entry,
  presetNames,
  hotkeyClash,
  onChange,
  onRemove,
}: Props) => {
  const { t } = useTranslation();

  const { attributes, listeners, setNodeRef, transform, transition } =
    useSortable({ id: entry.id });

  const dragStyle: React.CSSProperties = {
    transform: CSS.Transform.toString(transform),
    transition,
  };

  const presetAction = isPresetAction(entry.action);

  // Only flag a missing preset once the list has loaded, to avoid a flash.
  const missingPreset =
    presetAction &&
    presetNames !== null &&
    (!entry.preset || !presetNames.includes(entry.preset));

  // Keep a deleted preset visible in the dropdown so the user can see what
  // the entry still points to (the error state explains the problem).
  const presetOptions = [...(presetNames ?? [])];
  if (entry.preset && !presetOptions.includes(entry.preset)) {
    presetOptions.push(entry.preset);
  }

  const needsLinuxCommand = isLinux && !!entry.hotkey && presetAction;
  const showLinuxFolderWarning = isLinux && !!entry.hotkey && !presetAction;

  // The desktop background has no folder, so a folder filter would do nothing
  // when "Desktop" is the only place the entry shows.
  const folderFilterApplies = entry.showIn.some((s) => s !== "desktop");

  /**
   * Switching action also cleans up fields that no longer apply: folder
   * actions cannot have a preset or appear on the desktop.
   */
  const handleActionChange = (value: string | null) => {
    if (!value) return;
    const action = value as QuickLaunchAction;

    if (isPresetAction(action)) {
      onChange({ action });
      return;
    }

    onChange({
      action,
      preset: undefined,
      showIn: entry.showIn.filter((s) => s !== "desktop"),
    });
  };

  const handleShowInChange = (place: (typeof SHOW_IN)[number], on: boolean) => {
    onChange({
      showIn: on
        ? [...entry.showIn, place]
        : entry.showIn.filter((x) => x !== place),
    });
  };

  return (
    <div ref={setNodeRef} style={dragStyle}>
      <Paper withBorder p="sm" radius="md">
        <Group align="flex-start" wrap="nowrap" gap="sm">
          {/* Drag handle */}
          <ActionIcon
            variant="subtle"
            color="gray"
            style={{ cursor: "grab", touchAction: "none" }}
            aria-label={t("settingsPage.quickLaunch.drag")}
            {...attributes}
            {...listeners}
          >
            <DotsSixVerticalIcon size={18} />
          </ActionIcon>

          <Stack gap="xs" style={{ flex: 1, minWidth: 0 }}>
            {/* Label, action, preset and hotkey */}
            <Group gap="xs" align="flex-start">
              <TextInput
                label={t("settingsPage.quickLaunch.label")}
                value={entry.label}
                onChange={(e) => onChange({ label: e.currentTarget.value })}
                style={{ flex: 1, minWidth: 160 }}
              />

              <Select
                label={t("settingsPage.quickLaunch.action")}
                value={entry.action}
                allowDeselect={false}
                onChange={handleActionChange}
                data={ACTIONS.map((a) => ({
                  value: a,
                  label: t(`settingsPage.quickLaunch.actions.${a}`),
                }))}
                style={{ width: 220 }}
              />

              {presetAction && (
                <Select
                  label={t("settingsPage.quickLaunch.preset")}
                  value={entry.preset ?? null}
                  onChange={(v) => onChange({ preset: v ?? undefined })}
                  data={presetOptions}
                  searchable
                  error={missingPreset || undefined}
                  style={{ width: 200 }}
                />
              )}

              <HotkeyInput
                value={entry.hotkey}
                onChange={(hotkey) => onChange({ hotkey })}
              />
            </Group>

            {/* Show in */}
            <Group gap="md">
              <Text size="sm" fw={500}>
                {t("settingsPage.quickLaunch.showIn")}
              </Text>
              {SHOW_IN.map((place) => (
                <Checkbox
                  key={place}
                  size="xs"
                  label={t(`settingsPage.quickLaunch.showInOptions.${place}`)}
                  disabled={place === "desktop" && !presetAction}
                  checked={entry.showIn.includes(place)}
                  onChange={(e) =>
                    handleShowInChange(place, e.currentTarget.checked)
                  }
                />
              ))}
            </Group>

            {/* Folder filter */}
            {folderFilterApplies && (
              <FolderFilter
                folders={entry.folders ?? []}
                onChange={(folders) => onChange({ folders })}
              />
            )}

            {/* Linux notes: folder hotkeys are unsupported, preset hotkeys need a command */}
            {showLinuxFolderWarning && (
              <Text size="xs" c="yellow">
                {t("settingsPage.quickLaunch.linuxFolderHotkey")}
              </Text>
            )}
            {needsLinuxCommand && <LinuxHotkeyCommand entry={entry} />}

            {/* Warnings */}
            {hotkeyClash && (
              <Group gap={6}>
                <WarningIcon size={16} color="var(--mantine-color-yellow-6)" />
                <Text size="xs" c="yellow">
                  {t("settingsPage.quickLaunch.hotkeyClash")}
                </Text>
              </Group>
            )}
            {missingPreset && (
              <Group gap={6}>
                <WarningIcon size={16} color="var(--mantine-color-yellow-6)" />
                <Text size="xs" c="yellow">
                  {t("settingsPage.quickLaunch.presetMissing", {
                    name: entry.preset ?? "",
                  })}
                </Text>
              </Group>
            )}
          </Stack>

          {/* Delete */}
          <ActionIcon
            color="red"
            variant="subtle"
            onClick={onRemove}
            aria-label={t("settingsPage.quickLaunch.delete")}
          >
            <TrashIcon size={18} />
          </ActionIcon>
        </Group>
      </Paper>
    </div>
  );
};

export default QuickLaunchEntryCard;

/**
 * The "Quick launch" section of the global settings page.
 *
 * Used by src/core/settings/settings.tsx. Lets the user manage a drag
 * sortable list of context menu entries, then "Apply" writes them to the OS
 * (Windows shell menu / Linux desktop files) and "Remove all" undoes that.
 * Editing the list only changes saved settings; nothing touches the OS until
 * Apply is pressed.
 */

import { useEffect, useState } from "react";
import { Alert, Button, Group, Stack, Text, Title } from "@mantine/core";
import { modals } from "@mantine/modals";
import { PlusIcon } from "@phosphor-icons/react";
import {
  DndContext,
  closestCenter,
  PointerSensor,
  useSensor,
  useSensors,
  DragEndEvent,
} from "@dnd-kit/core";
import {
  arrayMove,
  SortableContext,
  verticalListSortingStrategy,
} from "@dnd-kit/sortable";
import { useTranslation } from "react-i18next";
import {
  AppSettings,
  QuickLaunchApplyResult,
  QuickLaunchEntry,
} from "../../../types/settings";
import { getPresets } from "../../api/presetsApi";
import {
  quickLaunchApply,
  quickLaunchRemove,
  restartExplorer,
} from "../../api/appSettingsApi";
import QuickLaunchEntryCard from "./QuickLaunchEntryCard";
import { hasHotkeyClash, isLinux } from "./hotkeys";

type Props = {
  settings: AppSettings;
  setSettings: (partial: Partial<AppSettings>) => void;
};

/** Result of the last Apply / Remove all click, shown in an alert. */
type Feedback = { ok: boolean; message: string };

/**
 * The list uses dnd-kit's sortable (not plain up/down buttons) because entry
 * order is the order of the context menu, and dragging is the natural way to
 * reorder it.
 */
const QuickLaunchSettings = ({ settings, setSettings }: Props) => {
  const { t } = useTranslation();

  const entries = settings.quickLaunch?.entries ?? [];

  // null means "still loading", so cards do not flash a missing preset warning.
  const [presetNames, setPresetNames] = useState<string[] | null>(null);
  const [feedback, setFeedback] = useState<Feedback | null>(null);

  const sensors = useSensors(useSensor(PointerSensor));

  useEffect(() => {
    getPresets()
      .then((presets) => setPresetNames(presets.map((p) => p.name)))
      .catch(console.error);
  }, []);

  /** Persists a new list and clears stale feedback (it described the old list). */
  const save = (next: QuickLaunchEntry[]) => {
    setFeedback(null);
    setSettings({ quickLaunch: { entries: next } });
  };

  const update = (id: string, patch: Partial<QuickLaunchEntry>) =>
    save(entries.map((e) => (e.id === id ? { ...e, ...patch } : e)));

  const add = () =>
    save([
      ...entries,
      {
        id: crypto.randomUUID(),
        label: "",
        action: "randomise-folder",
        showIn: ["folder", "folderBackground"],
      },
    ]);

  const handleDragEnd = (event: DragEndEvent) => {
    const { active, over } = event;
    if (!over || active.id === over.id) return;

    const from = entries.findIndex((e) => e.id === active.id);
    const to = entries.findIndex((e) => e.id === over.id);
    save(arrayMove(entries, from, to));
  };

  /**
   * Windows keeps the old menu code loaded until Explorer restarts, so after an
   * update Apply alone is not enough. Restarting closes and reopens folder
   * windows, so the user decides when.
   */
  const askRestartExplorer = () =>
    modals.openConfirmModal({
      title: t("settingsPage.quickLaunch.restartExplorerTitle"),
      children: (
        <Text size="sm">
          {t("settingsPage.quickLaunch.restartExplorerMessage")}
        </Text>
      ),
      labels: {
        confirm: t("settingsPage.quickLaunch.restartExplorerConfirm"),
        cancel: t("settingsPage.quickLaunch.restartExplorerLater"),
      },
      onConfirm: () =>
        run(restartExplorer, "settingsPage.quickLaunch.explorerRestarted"),
    });

  /** Runs an OS-level action and turns the outcome into feedback. */
  const run = async (
    fn: () => Promise<QuickLaunchApplyResult | void>,
    okKey: string,
  ) => {
    try {
      const result = await fn();
      setFeedback({ ok: true, message: t(okKey) });
      if (result?.explorerRestartNeeded) askRestartExplorer();
    } catch (err) {
      setFeedback({
        ok: false,
        message: t("settingsPage.quickLaunch.error", { error: String(err) }),
      });
    }
  };

  return (
    <Stack gap="sm">
      {/* Header */}
      <Title order={5} mt="sm">
        {t("settingsPage.quickLaunch.title")}
      </Title>
      <Text size="sm" c="dimmed">
        {t("settingsPage.quickLaunch.description")}
      </Text>
      {!isLinux && (
        <Text size="xs" c="dimmed">
          {t("settingsPage.quickLaunch.windowsHint")}
        </Text>
      )}

      {/* Sortable entry list */}
      <DndContext
        sensors={sensors}
        collisionDetection={closestCenter}
        onDragEnd={handleDragEnd}
      >
        <SortableContext
          items={entries.map((e) => e.id)}
          strategy={verticalListSortingStrategy}
        >
          <Stack gap="xs">
            {entries.map((entry) => (
              <QuickLaunchEntryCard
                key={entry.id}
                entry={entry}
                presetNames={presetNames}
                hotkeyClash={hasHotkeyClash(entries, entry)}
                onChange={(patch) => update(entry.id, patch)}
                onRemove={() => save(entries.filter((e) => e.id !== entry.id))}
              />
            ))}
          </Stack>
        </SortableContext>
      </DndContext>

      {entries.length === 0 && (
        <Text size="xs" c="dimmed">
          {t("settingsPage.quickLaunch.empty")}
        </Text>
      )}

      {/* Buttons */}
      <Group gap="sm">
        <Button
          variant="light"
          leftSection={<PlusIcon size={16} />}
          onClick={add}
        >
          {t("settingsPage.quickLaunch.add")}
        </Button>
        <Button
          onClick={() =>
            run(
              () => quickLaunchApply(entries),
              "settingsPage.quickLaunch.applied",
            )
          }
        >
          {t("settingsPage.quickLaunch.apply")}
        </Button>
        <Button
          color="red"
          variant="outline"
          onClick={() =>
            run(quickLaunchRemove, "settingsPage.quickLaunch.removed")
          }
        >
          {t("settingsPage.quickLaunch.removeAll")}
        </Button>
      </Group>

      {/* Feedback */}
      {feedback && (
        <Alert color={feedback.ok ? "green" : "red"} variant="light">
          {feedback.message}
        </Alert>
      )}
    </Stack>
  );
};

export default QuickLaunchSettings;

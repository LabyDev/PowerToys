/**
 * Shows the shell command a Linux user must bind to their hotkey.
 *
 * Used by QuickLaunchEntryCard, only for preset entries that have a hotkey on
 * Linux. The component is mounted only while that is true.
 */

import { useEffect, useState } from "react";
import { Button, Code, CopyButton, Group, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { quickLaunchHotkeyCommand } from "../../api/appSettingsApi";
import { QuickLaunchEntry } from "../../../types/settings";

type Props = {
  entry: QuickLaunchEntry;
};

/**
 * Windows lets the app register a global hotkey itself. Linux desktops
 * (GNOME, KDE, ...) each manage shortcuts differently, so we cannot register
 * one reliably. Instead the backend builds the exact command line and the user
 * pastes it into their desktop's keyboard shortcut settings.
 *
 * The command is fetched from Rust because only the backend knows the real
 * executable path. Because the parent mounts this component only when a
 * command is needed, state is set only when the async call finishes, never
 * synchronously inside the effect.
 */
const LinuxHotkeyCommand = ({ entry }: Props) => {
  const { t } = useTranslation();

  const [command, setCommand] = useState<string | null>(null);

  useEffect(() => {
    quickLaunchHotkeyCommand(entry)
      .then(setCommand)
      .catch(() => setCommand(null));
  }, [entry]);

  if (!command) return null;

  return (
    <Group gap="xs" wrap="nowrap">
      <Text size="xs" c="dimmed">
        {t("settingsPage.quickLaunch.linuxBind")}
      </Text>

      {/* The command, scrollable because it can be long */}
      <Code style={{ flex: 1, overflowX: "auto", whiteSpace: "nowrap" }}>
        {command}
      </Code>

      {/* Copy button with a short "copied" confirmation */}
      <CopyButton value={command}>
        {({ copied, copy }) => (
          <Button size="compact-xs" variant="light" onClick={copy}>
            {copied
              ? t("settingsPage.quickLaunch.copied")
              : t("settingsPage.quickLaunch.copy")}
          </Button>
        )}
      </CopyButton>
    </Group>
  );
};

export default LinuxHotkeyCommand;

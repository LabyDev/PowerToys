/**
 * Hotkey recorder field for one quick launch entry.
 *
 * Used by QuickLaunchEntryCard. The user presses the combination instead of
 * typing it, so the stored string is always valid (see hotkeyFromEvent).
 */

import { TextInput } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { hotkeyFromEvent } from "./hotkeys";

type Props = {
  /** Current hotkey such as "Ctrl+Alt+K", or undefined when none is set. */
  value: string | undefined;
  /** Called with the new hotkey, or undefined when the user clears it. */
  onChange: (hotkey: string | undefined) => void;
};

/**
 * The input is readOnly on purpose: we never want typed characters in it.
 * Instead we listen to keydown, swallow the event, and write the recorded
 * combination ourselves. Backspace/Delete clears it and Tab is left alone so
 * keyboard users can still move focus away.
 */
const HotkeyInput = ({ value, onChange }: Props) => {
  const { t } = useTranslation();

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "Backspace" || e.key === "Delete") {
      onChange(undefined);
      return;
    }
    if (e.key === "Tab") return;

    // Stop the key from doing anything else (like triggering browser shortcuts).
    e.preventDefault();

    const hotkey = hotkeyFromEvent(e);
    if (hotkey) onChange(hotkey);
  };

  return (
    <TextInput
      label={t("settingsPage.quickLaunch.hotkey")}
      placeholder={t("settingsPage.quickLaunch.hotkeyPlaceholder")}
      value={value ?? ""}
      readOnly
      onKeyDown={handleKeyDown}
      style={{ width: 170 }}
    />
  );
};

export default HotkeyInput;

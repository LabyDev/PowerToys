import { modals } from "@mantine/modals";
import i18n from "../core/translations/i18";

const RISKY_EXTENSIONS = [
  "exe",
  "bat",
  "cmd",
  "msi",
  "lnk",
  "ps1",
  "vbs",
  "scr",
  "com",
];

export const isRiskyPath = (path: string): boolean =>
  RISKY_EXTENSIONS.includes(path.split(".").pop()?.toLowerCase() ?? "");

/** Asks the user to confirm opening a file that can run code. */
export const confirmOpen = (name: string): Promise<boolean> =>
  new Promise((resolve) => {
    modals.openConfirmModal({
      title: i18n.t("confirmOpen.title"),
      children: i18n.t("confirmOpen.message", { name }),
      labels: {
        confirm: i18n.t("confirmOpen.confirm"),
        cancel: i18n.t("confirmOpen.cancel"),
      },
      confirmProps: { color: "red" },
      onConfirm: () => resolve(true),
      onCancel: () => resolve(false),
      onClose: () => resolve(false),
    });
  });

import { invoke } from "@tauri-apps/api/core";

export type AuditFileEntry = {
  id: number;
  name: string;
  path: string;
  hash: string;
  size: number;
  modifiedAt: string | null;
};

export const pickAuditFolder = (): Promise<string | null> =>
  invoke<string | null>("pick_audit_folder");

export const auditListFiles = (path: string): Promise<AuditFileEntry[]> =>
  invoke<AuditFileEntry[]>("audit_list_files", { path });

export const openAuditFile = (path: string, track = false): Promise<void> =>
  invoke<void>("open_audit_file", { path, track });

export const forgetTrackedFile = (path: string): Promise<void> =>
  invoke<void>("forget_tracked_file", { path });

export const closeTrackedFile = (path: string): Promise<void> =>
  invoke<void>("close_tracked_file", { path });

export const renameTrackedFile = (
  fromPath: string,
  toPath: string,
): Promise<void> => invoke<void>("rename_tracked_file", { fromPath, toPath });

export const deleteToTrash = (path: string): Promise<void> =>
  invoke<void>("delete_to_trash", { path });

export const revealInExplorer = (path: string): Promise<void> =>
  invoke<void>("reveal_in_explorer", { path });

export const watchAuditFolder = (path: string): Promise<void> =>
  invoke<void>("watch_audit_folder", { path });

export const stopWatchingFolder = (): Promise<void> =>
  invoke<void>("stop_watching_folder");

export const openAuditFolder = (path: string): Promise<string> =>
  invoke<string>("open_audit_folder", { path });

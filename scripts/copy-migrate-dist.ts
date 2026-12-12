/**
 * Copies the bookmark converter's release binary into tools/migrate-bookmarks/dist/,
 * the folder whose files are attached to the GitHub release by hand.
 *
 * Run by `bun run build:migrate` after cargo has built the binary.
 */
import { copyFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";

const TOOL_DIR = "tools/migrate-bookmarks";
const exe =
  process.platform === "win32" ? "migrate-bookmarks.exe" : "migrate-bookmarks";

mkdirSync(join(TOOL_DIR, "dist"), { recursive: true });
copyFileSync(
  join(TOOL_DIR, "target", "release", exe),
  join(TOOL_DIR, "dist", exe),
);

console.log(`Copied ${exe} to ${TOOL_DIR}/dist/`);

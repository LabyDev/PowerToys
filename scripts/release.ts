import { execSync, spawnSync } from "child_process";
import {
  mkdirSync,
  readdirSync,
  copyFileSync,
  existsSync,
  readFileSync,
} from "fs";
import { join, basename } from "path";

const root = join(import.meta.dir, "..");
const bundleDir = join(root, "src-tauri", "target", "release", "bundle");
const outDir = join(root, "release");

const { version } = JSON.parse(
  readFileSync(join(root, "src-tauri", "tauri.conf.json"), "utf8"),
);

function toWslPath(winPath: string): string {
  return winPath
    .replace(/\\/g, "/")
    .replace(/^([A-Za-z]):/, (_, d) => `/mnt/${d.toLowerCase()}`);
}

function collectWindowsArtifacts(): string[] {
  const nsisDir = join(bundleDir, "nsis");
  if (!existsSync(nsisDir)) return [];
  return readdirSync(nsisDir)
    .filter((f) => f.endsWith(".exe") && f.includes(version))
    .map((f) => join(nsisDir, f));
}

console.log("=== Building Windows (NSIS) ===");
execSync("bunx tauri build --bundles nsis", { stdio: "inherit", cwd: root });

console.log(`\n=== Collecting artifacts (v${version}) ===`);
mkdirSync(outDir, { recursive: true });

// ---- Bookmark converter (Windows) ----
// Standalone tool for converting 3.x bookmarks; see tools/migrate-bookmarks/README.md.
console.log("\n=== Building bookmark converter (Windows) ===");
execSync("bun run build:migrate", { stdio: "inherit", cwd: root });
const migrateDist = join(root, "tools", "migrate-bookmarks", "dist");
copyFileSync(
  join(migrateDist, "migrate-bookmarks.exe"),
  join(outDir, `migrate-bookmarks_${version}_x64.exe`),
);

console.log("\n=== Building Linux via WSL2 (deb, AppImage, rpm) ===");
const wslRoot = toWslPath(root);
const wslOut = toWslPath(outDir);
// Pin CARGO_TARGET_DIR to a WSL-native path so we always know where artifacts land.
// Without this, if the user has CARGO_TARGET_DIR set in their WSL env, the Windows-side
// glob (and even find-from-project-dir) would miss the artifacts entirely.
const wslTargetDir = "$HOME/.powertoys-target";
// The frontend is identical on both platforms, so Linux reuses the dist/ the Windows
// build just produced (an empty beforeBuildCommand skips `bun run build`). Rebuilding it
// in WSL would fail anyway: node_modules was installed on Windows and only has Vite's
// Windows native bundler.
const skipFrontend = `--config '{"build":{"beforeBuildCommand":""}}'`;

// The shared node_modules only gets the Tauri CLI binary for the platform `bun install`
// ran on, so its Linux binary can be stale. Install the same CLI version into a WSL-only
// folder instead of running `bun install` in WSL, which would swap out the Windows binaries.
const { version: cliVersion } = JSON.parse(
  readFileSync(
    join(root, "node_modules", "@tauri-apps", "cli", "package.json"),
    "utf8",
  ),
);
const wslCliDir = "$HOME/.cache/labys-powertoys-tauri-cli";
const wslCmd = [
  // HOME can arrive as a Windows path when wsl is started from some Windows shells.
  `export HOME="$(getent passwd "$(id -un)" | cut -d: -f6)"`,
  `export PATH="$HOME/.cargo/bin:$HOME/.bun/bin:$PATH"`,
  `export CARGO_TARGET_DIR=${wslTargetDir}`,
  `mkdir -p ${wslCliDir}`,
  `(cd ${wslCliDir} && bun add @tauri-apps/cli@${cliVersion})`,
  `cd '${wslRoot}'`,
  // Run the CLI's entry through bun: its .bin launcher needs `node`, which WSL may not have.
  `bun ${wslCliDir}/node_modules/@tauri-apps/cli/tauri.js build --bundles deb,appimage,rpm ${skipFrontend}`,
  `find ${wslTargetDir}/release/bundle \\( -name "*${version}*.deb" -o -name "*${version}*.AppImage" -o -name "*${version}*.rpm" \\) -exec cp {} '${wslOut}/' \\;`,
  // Bookmark converter (Linux)
  `bash tools/migrate-bookmarks/build-linux.sh`,
  `cp tools/migrate-bookmarks/dist/migrate-bookmarks-linux '${wslOut}/migrate-bookmarks_${version}_linux_x64'`,
].join(" && ");
// Use spawnSync (no shell) so cmd.exe doesn't mangle the nested quotes in wslCmd.
const wslResult = spawnSync("wsl", ["--", "bash", "-c", wslCmd], {
  stdio: "inherit",
});
if (wslResult.status !== 0) process.exit(wslResult.status ?? 1);

const winArtifacts = collectWindowsArtifacts();
if (winArtifacts.length === 0) {
  console.error("No Windows .exe found in", join(bundleDir, "nsis"));
  process.exit(1);
}

for (const src of winArtifacts) {
  const dest = join(outDir, basename(src));
  copyFileSync(src, dest);
  console.log(" ", basename(src));
}

console.log(`\nDone. Check release/ for all artifacts.`);

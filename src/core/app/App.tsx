import { Activity, useEffect, useState } from "react";
import { NavBar } from "./NavBar";
import FileRandomiser from "../../file-randomiser/fileRandomiser";
import MainPage from "../mainpage/MainPage";
import { Routes, Route, useLocation } from "react-router";
import { motion, AnimatePresence } from "framer-motion";
import FileRandomiserSettings from "../settings/filerandomiserSettings";
import FileAuditorSettings from "../settings/fileAuditorSettings";
import Settings from "../settings/settings";
import { FileRandomiserProvider } from "../hooks/fileRandomiserStateProvider";
import { useLaunchRequest } from "../hooks/useLaunchRequest";
import FileSorter from "../../file-sorter/fileSorter";
import FileAuditor from "../../file-auditor/fileAuditor";
import StatsWindow from "../../file-randomiser/statsWindow";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { listen } from "@tauri-apps/api/event";
import { openFileById } from "../api/fileRandomiserApi";
import { confirmOpen } from "../../utils/confirmOpen";

const PageWrapper = ({ children }: { children: React.ReactNode }) => (
  <motion.div
    initial={{ opacity: 0, y: 10 }}
    animate={{ opacity: 1, y: 0 }}
    exit={{ opacity: 0, y: -10 }}
    transition={{ duration: 0.1 }}
    style={{ height: "100%" }}
  >
    {children}
  </motion.div>
);

const routes = [
  { path: "/", element: <MainPage /> },
  { path: "/FileRandomiserSettings", element: <FileRandomiserSettings /> },
  { path: "/FileAuditorSettings", element: <FileAuditorSettings /> },
  { path: "/Settings", element: <Settings /> },
  { path: "/Stats", element: <StatsWindow /> },
];

// Tool pages stay mounted (hidden) after their first visit to keep their state.
const toolPages = [
  { path: "/FileRandomiser", element: <FileRandomiser /> },
  { path: "/FileSorter", element: <FileSorter /> },
  { path: "/FileAuditor", element: <FileAuditor /> },
];

const LaunchRequestHandler = () => {
  useLaunchRequest();
  // Registered at app level so a cold-start pick can't fire before a page mounts.
  // Rust blocks executable types until the user confirms; then re-open with force.
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let cancelled = false;
    listen<[number, string]>("open-confirm-required", async (event) => {
      const [id, name] = event.payload;
      if (await confirmOpen(name)) await openFileById(id, true);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);
  return null;
};

export function App() {
  const location = useLocation();
  const isAtRoot = location.pathname === "/";
  const isStats = location.pathname === "/Stats";
  const isTool = toolPages.some((p) => p.path === location.pathname);
  const [visited, setVisited] = useState<string[]>([]);
  if (isTool && !visited.includes(location.pathname))
    setVisited([...visited, location.pathname]);

  useEffect(() => {
    if (isStats) return;
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    getCurrentWindow()
      .onCloseRequested(async (event) => {
        event.preventDefault();
        const statsWin = await WebviewWindow.getByLabel("stats");
        if (statsWin) await statsWin.close();
        await getCurrentWindow().destroy();
      })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [isStats]);

  return (
    <FileRandomiserProvider>
      <LaunchRequestHandler />
      {!isAtRoot && !isStats && <NavBar />}
      <AnimatePresence mode="wait" initial={false}>
        {!isTool && (
          <motion.div key={location.pathname} style={{ height: "100%" }}>
            <Routes location={location}>
              {routes.map(({ path, element }) => (
                <Route
                  key={path}
                  path={path}
                  element={<PageWrapper>{element}</PageWrapper>}
                />
              ))}
            </Routes>
          </motion.div>
        )}
      </AnimatePresence>
      {toolPages
        .filter((p) => visited.includes(p.path))
        .map(({ path, element }) => {
          const visible = location.pathname === path;
          return (
            <Activity key={path} mode={visible ? "visible" : "hidden"}>
              <motion.div
                initial={{ opacity: 0 }}
                animate={{ opacity: visible ? 1 : 0 }}
                transition={{ duration: 0.1 }}
                style={{ height: "100%" }}
              >
                {element}
              </motion.div>
            </Activity>
          );
        })}
    </FileRandomiserProvider>
  );
}

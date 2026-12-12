import React from "react";
import ReactDOM from "react-dom/client";
import "@mantine/core/styles.css";
import { MantineProvider } from "@mantine/core";
import { ModalsProvider } from "@mantine/modals";
import { BrowserRouter } from "react-router";
import "./main.css";
import { App } from "./core/app/App";
import { ErrorBoundary } from "./core/app/ErrorBoundary";
import { useAppSettings } from "./core/hooks/useAppSettings";
import BackgroundManager from "./core/utilities/backgroundManager";

function Root() {
  const { isDarkMode, loaded } = useAppSettings();

  if (!loaded) return null;

  return (
    <>
      {/* Prevent flash of wrong color scheme on load */}
      <MantineProvider
        defaultColorScheme={isDarkMode ? "dark" : "light"}
        forceColorScheme={isDarkMode ? "dark" : "light"}
      >
        <ModalsProvider>
          <BackgroundManager />
          <ErrorBoundary>
            <BrowserRouter>
              <App />
            </BrowserRouter>
          </ErrorBoundary>
        </ModalsProvider>
      </MantineProvider>
    </>
  );
}

// Disable the native browser context menu (right-click) app-wide — this is a
// desktop app, not a webpage, and the default menu exposes things like
// "Print" that make no sense here.
document.addEventListener("contextmenu", (e) => e.preventDefault());

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <Root />
  </React.StrictMode>,
);

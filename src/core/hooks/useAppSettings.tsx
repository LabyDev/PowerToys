import {
  useCallback,
  useEffect,
  useEffectEvent,
  useRef,
  useState,
} from "react";
import {
  getAppSettings,
  getGlobalBookmarks,
  setAppSettings,
  setGlobalBookmarks,
} from "../api/appSettingsApi";
import { AppSettings, LanguageOption } from "../../types/settings";
import { Bookmark } from "../../types/common";
import i18n from "../translations/i18";

export function useAppSettings() {
  const [settings, setSettingsState] = useState<AppSettings>({
    language: navigator.language.split("-")[0] as LanguageOption,
    darkMode: "system",
    quickLaunch: { entries: [] },
    customBackground: undefined,
    bookmarkColors: [],
    fileSorter: {
      noisePatterns: [],
      caseSensitive: false,
      autoGroupSimilar: false,
      substringMatch: false,
    },
    fileRandomiser: {
      allowProcessTracking: false,
      randomnessLevel: 50,
      globalBookmarks: [],
      bookmarkPreference: {
        enabled: false,
        colors: {},
      },
      historyRetentionDays: 180,
    },
  });

  const [globalBookmarks, setGlobalBookmarksState] = useState<Bookmark[]>([]);
  // Latest bookmarks, so rapid updates build on each other instead of on a stale render.
  const globalBookmarksRef = useRef<Bookmark[]>([]);
  const bookmarkSaveChain = useRef<Promise<unknown>>(Promise.resolve());
  const bookmarkSaveSeq = useRef(0);
  const [loaded, setLoaded] = useState(false);

  useEffect(() => {
    getAppSettings()
      .then((s) => {
        i18n.changeLanguage(s.language);
        setSettingsState(s);
        setLoaded(true);
      })
      .catch(console.error);
    getGlobalBookmarks()
      .then((b) => {
        globalBookmarksRef.current = b;
        setGlobalBookmarksState(b);
      })
      .catch(console.error);
  }, []);

  // Effect Event: reads the latest `loaded` without re-running the language
  // sync when it flips (the initial fetch above already applied the language).
  const syncLanguage = useEffectEvent(() => {
    if (!loaded) return;
    i18n.changeLanguage(settings.language);
  });

  useEffect(() => {
    syncLanguage();
  }, [settings.language]);

  const setSettings = useCallback(async (partial: Partial<AppSettings>) => {
    setSettingsState((prev) => {
      const newSettings: AppSettings = {
        ...prev,
        ...partial,
        fileRandomiser: {
          ...prev.fileRandomiser,
          ...partial.fileRandomiser,
        },
      };

      setAppSettings(newSettings).catch(console.error);
      return newSettings;
    });
  }, []);

  const fetchGlobalBookmarks = useCallback(async () => {
    try {
      const latest = await getGlobalBookmarks();
      globalBookmarksRef.current = latest;
      setGlobalBookmarksState(latest);
      return latest;
    } catch (err) {
      console.error("Failed to fetch global bookmarks:", err);
      return [];
    }
  }, []);

  const setGlobalBookmarksSettings = useCallback(
    async (next: Bookmark[] | ((prev: Bookmark[]) => Bookmark[])) => {
      const resolved =
        typeof next === "function" ? next(globalBookmarksRef.current) : next;
      globalBookmarksRef.current = resolved;
      setGlobalBookmarksState(resolved);
      const seq = ++bookmarkSaveSeq.current;
      const run = bookmarkSaveChain.current.then(async () => {
        try {
          await setGlobalBookmarks(resolved);
          // Only the newest save re-reads, so an older save can't overwrite newer edits.
          return seq === bookmarkSaveSeq.current
            ? await fetchGlobalBookmarks()
            : resolved;
        } catch (err) {
          console.error("Failed to set global bookmarks:", err);
          return [];
        }
      });
      bookmarkSaveChain.current = run;
      return run;
    },
    [fetchGlobalBookmarks],
  );

  const [systemDark, setSystemDark] = useState(
    window.matchMedia("(prefers-color-scheme: dark)").matches,
  );

  useEffect(() => {
    const listener = (e: MediaQueryListEvent) => setSystemDark(e.matches);
    const mq = window.matchMedia("(prefers-color-scheme: dark)");

    mq.addEventListener("change", listener);

    return () => mq.removeEventListener("change", listener);
  }, []);

  const isDarkMode =
    settings.darkMode === "system" ? systemDark : settings.darkMode === "dark";

  return {
    settings,
    setSettings,
    isDarkMode,
    loaded,
    globalBookmarks,
    setGlobalBookmarks: setGlobalBookmarksSettings,
    fetchGlobalBookmarks,
  };
}

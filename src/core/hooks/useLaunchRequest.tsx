import { useEffect, useEffectEvent } from "react";
import { useNavigate } from "react-router";
import { listen } from "@tauri-apps/api/event";
import { modals } from "@mantine/modals";
import { useTranslation } from "react-i18next";
import { LaunchRequest } from "../../types/common";
import { getLaunchRequest } from "../api/launchApi";
import { getAppState, randomiserLaunch } from "../api/fileRandomiserApi";
import { useFileRandomiser } from "./fileRandomiserStateProvider";

/** Applies launch requests from the CLI (cold start and forwarded second launches). */
export const useLaunchRequest = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const {
    setData,
    setIsCrawling,
    setFreshCrawl,
    setPresetState,
    setLastAppliedPreset,
  } = useFileRandomiser();

  const showError = (message: string) =>
    modals.open({ title: t("launch.title"), children: message });

  const handle = async (req: LaunchRequest) => {
    if (req.action === "sort-folder" || req.action === "audit-folder") {
      if (!req.path) return showError(t("launch.missingPath"));
      navigate(req.action === "sort-folder" ? "/FileSorter" : "/FileAuditor", {
        state: { launchPath: req.path },
      });
      return;
    }

    const isPreset = req.action.endsWith("-preset");
    if (isPreset ? !req.preset : !req.path) {
      return showError(
        t(isPreset ? "launch.missingPreset" : "launch.missingPath"),
      );
    }

    navigate("/FileRandomiser");
    setIsCrawling(true);
    try {
      const loaded = await randomiserLaunch(
        isPreset ? null : req.path,
        isPreset ? req.preset : null,
        req.action.startsWith("pick-"),
      );
      setLastAppliedPreset(loaded);
      setPresetState({
        currentId: loaded?.id ?? null,
        name: loaded?.name ?? "Untitled",
        dirty: false,
        bookmarks: loaded?.bookmarks ?? [],
      });
      setData(await getAppState());
      setFreshCrawl(true);
    } catch (e) {
      showError(
        e === "preset_not_found"
          ? t("launch.presetNotFound", { name: req.preset })
          : t("launch.pathNotFound", { path: req.path }),
      );
    } finally {
      setIsCrawling(false);
    }
  };

  const onLaunchRequest = useEffectEvent(handle);

  useEffect(() => {
    getLaunchRequest()
      .then((req) => req && onLaunchRequest(req))
      .catch(console.error);

    let unlisten: (() => void) | undefined;
    let cancelled = false;
    listen<LaunchRequest>("launch-request", (e) =>
      onLaunchRequest(e.payload),
    ).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);
};

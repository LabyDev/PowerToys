import { invoke } from "@tauri-apps/api/core";
import { LaunchRequest } from "../../types/common";

/** Returns the cold-start launch request once, then clears it. */
export const getLaunchRequest = () =>
  invoke<LaunchRequest | null>("get_launch_request");

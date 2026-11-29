import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";
import { usePlayer } from "./player";

type AndroidUpdate = { version: string; size: number };
type InstallStep = "permission" | "installer";

interface AndroidUpdater {
  current: string;
  update: AndroidUpdate | null;
  phase: "idle" | "checking" | "none" | "available" | "downloading" | InstallStep | "error";
  error: string | null;
  check: (silent?: boolean) => Promise<void>;
  install: () => Promise<void>;
}

export const useAndroidUpdater = create<AndroidUpdater>((set, get) => ({
  current: "",
  update: null,
  phase: "idle",
  error: null,
  check: async (silent = false) => {
    const previous = get();
    if (previous.phase === "checking" || previous.phase === "downloading") return;
    set({ phase: "checking", error: null });
    try {
      const update = await invoke<AndroidUpdate | null>("android_check_update");
      set({ update, phase: update ? "available" : "none" });
      if (silent && update && previous.update?.version !== update.version) {
        usePlayer.getState().pushToast("info", `Undertone ${update.version} is available in Settings → Updates.`);
      }
    } catch (e) {
      set(silent ? { phase: previous.phase, error: previous.error } : { phase: "error", error: String(e) });
    }
  },
  install: async () => {
    const { update, phase } = get();
    if (!update || phase === "checking" || phase === "downloading") return;
    set({ phase: "downloading", error: null });
    try {
      set({ phase: await invoke<InstallStep>("android_install_update", { version: update.version }) });
    } catch (e) {
      set({ phase: "error", error: String(e) });
    }
  },
}));

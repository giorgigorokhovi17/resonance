import { Download, Loader2, RefreshCw } from "lucide-react";
import { useAndroidUpdater } from "../../store/androidUpdater";
import { Section } from "../SettingsView";

export function AndroidUpdatesSection() {
  const { current, update, phase, error, check, install } = useAndroidUpdater();
  const busy = phase === "checking" || phase === "downloading";
  const status = {
    idle: "",
    checking: "Checking for updates…",
    none: "You’re on the latest Android version.",
    available: update ? `Version ${update.version} is available.` : "",
    downloading: "Preparing the update…",
    permission: "Allow installs from Undertone in Android settings. Then come back and tap Install update.",
    installer: "Confirm the update in Android’s installer.",
    error,
  }[phase];

  return (
    <Section title="Updates" description={current ? `Version ${current}` : undefined}>
      <div className="space-y-2">
        <div className="flex flex-wrap items-center gap-2">
          {update && (
            <button type="button" disabled={busy} onClick={install} className="inline-flex min-h-11 items-center gap-2 rounded-full bg-accent px-4 text-sm font-semibold text-on-accent disabled:opacity-60">
              {phase === "downloading" ? <Loader2 size={16} className="animate-spin" /> : <Download size={16} />} Install update
            </button>
          )}
          <button type="button" disabled={busy} onClick={() => check()} className="inline-flex min-h-11 items-center gap-2 rounded-full px-4 text-sm font-medium ring-1 ring-line hover:bg-hover disabled:opacity-60">
            <RefreshCw size={16} className={phase === "checking" ? "animate-spin" : ""} /> Check for updates
          </button>
        </div>
        <p aria-live="polite" className={phase === "error" ? "text-sm text-warn" : "text-sm text-muted"}>{status}</p>
      </div>
    </Section>
  );
}

import { ArrowDownToLine, BarChart3, ChevronLeft, ChevronRight, Download, FolderTree, Heart, ListMusic, ListOrdered, Menu, Music2, Pause, Play, RefreshCw, Search, Settings2, SkipForward, SlidersHorizontal, X } from "lucide-react";
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { useMiniPlayerSwipe } from "../hooks/useMiniPlayerSwipe";
import { api } from "../lib/api";
import { displayArtist } from "../lib/format";
import { useLiveCover, useLiveMotion } from "../store/library";
import { useListStyle } from "../store/listStyle";
import { livePosition, usePlayer } from "../store/player";
import { useUi, type View } from "../store/ui";
import { useMenu } from "./ContextMenu";
import { Cover } from "./Cover";
import { useDownloadsBadge } from "./DownloadsPanel";
import { DONATE_URL } from "./Sidebar";
import { Quality } from "./TrackRow";
import { ViewHeader } from "./ViewHeader";

const TABS: { label: string; icon: ReactNode; view: View; match: View["kind"][] }[] = [
  { label: "Songs", icon: <Music2 size={22} />, view: { kind: "songs" }, match: ["songs"] },
  { label: "Playlists", icon: <ListMusic size={22} />, view: { kind: "playlists" }, match: ["playlists", "playlist", "review"] },
  { label: "Search", icon: <Search size={22} />, view: { kind: "search", q: "" }, match: ["search"] },
  { label: "Sources", icon: <Download size={22} />, view: { kind: "sources" }, match: ["sources"] },
  { label: "More", icon: <Menu size={22} />, view: { kind: "more" }, match: ["more", "folders", "queue", "eq", "stats", "settings", "tracks"] },
];

/** The views with a tab of their own need no way back. */
const isTopLevel = (v: View) => v.kind === "playlists" ? !v.hidden : ["songs", "search", "sources", "more"].includes(v.kind);

export function BottomTabs() {
  const view = useUi((s) => s.view);
  const setView = useUi((s) => s.setView);
  const badge = useDownloadsBadge();
  const activeTab = TABS.findIndex((t) => t.match.includes(view.kind));
  return (
    <nav className="glass-bar relative flex h-[62px] shrink-0 items-stretch" aria-label="Main">
      <div aria-hidden="true" className="mobile-tab-highlight pointer-events-none absolute left-0 top-1.5 grid place-items-center"
        style={{ ["--active-tab" as string]: activeTab }}>
        <span className="h-8 w-11 rounded-xl bg-accent/15" />
      </div>
      {TABS.map((t, index) => {
        const on = activeTab === index;
        return (
          <button
            key={t.label}
            aria-current={on ? "page" : undefined}
            data-downloads-target={t.label === "Sources" || undefined}
            onClick={() => {
              if (t.view.kind !== "search" || view.kind !== "search") setView(t.view);
            }}
            className={`relative flex min-w-0 flex-1 flex-col items-center gap-0.5 pt-1.5 text-[11px] transition duration-200 active:scale-95 ${on ? "font-bold text-accent" : "font-medium text-muted"}`}
          >
            <span className="flex h-8 w-11 items-center justify-center">{t.icon}</span>
            {t.label}
            {t.label === "Sources" && badge > 0 && (
              <span className="absolute left-1/2 top-1.5 ml-1.5 flex h-4 min-w-4 items-center justify-center rounded-full bg-accent px-1 text-[10px] font-bold text-on-accent">
                {badge > 99 ? "99+" : badge}
              </span>
            )}
          </button>
        );
      })}
    </nav>
  );
}

function MiniProgress() {
  const status = usePlayer((s) => s.status);
  const bar = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let raf = 0;
    const duration = status?.duration ?? 0;
    const tick = () => {
      const progress = duration > 0 ? Math.max(0, Math.min(1, livePosition() / duration)) : 0;
      if (bar.current) bar.current.style.transform = `scaleX(${progress})`;
      if (status?.state === "playing") raf = requestAnimationFrame(tick);
    };
    tick();
    return () => cancelAnimationFrame(raf);
  }, [status]);
  return (
    <div aria-hidden="true" className="absolute inset-x-0 bottom-0 h-0.5 overflow-hidden bg-fg/10">
      <div ref={bar} className="h-full origin-left bg-gradient-to-r from-accent2 to-accent" style={{ transform: "scaleX(0)" }} />
    </div>
  );
}

function skipMiniPlayerTrack(direction: -1 | 1): boolean {
  const { status, queue, pushToast } = usePlayer.getState();
  const uid = status?.currentUid ?? queue.currentUid;
  const index = queue.items.findIndex((item) => item.uid === uid);
  const wraps = direction < 0 ? queue.repeat === "all" : queue.repeat !== "off";
  if (index < 0 || queue.items.length < 2 || (!queue.items[index + direction] && !wraps)) return false;
  const action = direction < 0 ? api.previous(true) : api.next();
  action.catch((e) => pushToast("error", String(e)));
  return true;
}

/** The song playing, above the tabs. Tap to open the full player or swipe to skip. */
export function MiniPlayer({ color }: { color: string | null }) {
  const track = usePlayer((s) => s.status?.track ?? s.queue.items.find((i) => i.uid === s.queue.currentUid)?.track ?? null);
  const playing = usePlayer((s) => s.status?.state === "playing");
  const uid = usePlayer((s) => s.status?.currentUid ?? s.queue.currentUid);
  const { content, handlers } = useMiniPlayerSwipe(uid + ":" + (track?.path ?? ""), skipMiniPlayerTrack);
  const coverId = useLiveCover(track);
  const motionId = useLiveMotion(track);
  const setNowPlaying = useUi((s) => s.setNowPlaying);
  const showQuality = useListStyle((s) => s.playerQuality);
  if (!track) return null;
  return (
    <div className="shrink-0 px-3 pb-2 pt-1">
      <div className="mobile-player-card relative flex h-[64px] touch-pan-y touch-pinch-zoom select-none items-center gap-0.5 overflow-hidden rounded-2xl pr-1 ring-1 ring-line"
        style={color ? { "--player-color": color } as CSSProperties : undefined} {...handlers}>
        <button aria-label="Open now playing" onClick={() => setNowPlaying(true)} className="h-full min-w-0 flex-1 overflow-hidden text-left active:bg-hover">
          <span ref={content} className="flex h-full min-w-0 items-center gap-3 pl-2">
            <span className="shrink-0">
              <Cover key={track.path} coverId={coverId} motionId={motionId} motion="tile" className="mobile-cover-in h-11 w-11" rounded="rounded-lg" iconSize={18} />
            </span>
            <span className="block min-w-0 flex-1">
              <span className="block truncate text-[14px] font-bold">{track.title}</span>
              <span className="flex min-w-0 items-center gap-2">
                <span className="min-w-0 truncate text-[12.5px] text-muted">{displayArtist(track)}</span>
                {showQuality && <Quality t={track} />}
              </span>
            </span>
          </span>
        </button>
        <button
          aria-label={playing ? "Pause" : "Play"}
          onClick={(e) => {
            e.stopPropagation();
            api.togglePlay();
          }}
          className="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-accent text-on-accent transition-transform active:scale-90 motion-reduce:transition-none"
        >
          <span key={String(playing)} className="mobile-icon-in">
            {playing ? <Pause size={21} fill="currentColor" strokeWidth={0} /> : <Play size={21} fill="currentColor" strokeWidth={0} className="translate-x-px" />}
          </span>
        </button>
        <button
          aria-label="Next"
          onClick={(e) => {
            e.stopPropagation();
            api.next();
          }}
          className="flex h-11 w-11 shrink-0 items-center justify-center transition-transform active:scale-85"
        >
          <SkipForward size={22} fill="currentColor" />
        </button>
        <MiniProgress />
      </div>
    </div>
  );
}

/** Search box on the Search tab, or the way back on a page without a tab. */
export function MobileTopBar() {
  const view = useUi((s) => s.view);
  if (view.kind === "search") return <SearchBar />;
  if (isTopLevel(view)) return null;
  return (
    <div className="relative flex h-12 shrink-0 items-center px-3">
      <button onClick={() => useUi.getState().goBack()} className="flex h-11 items-center gap-0.5 rounded-full px-2 text-sm font-semibold text-accent active:bg-hover">
        <ChevronLeft size={21} /> Back
      </button>
    </div>
  );
}

function SearchBar() {
  const view = useUi((s) => s.view);
  const setView = useUi((s) => s.setView);
  const [q, setQ] = useState(view.kind === "search" ? view.q : "");
  useEffect(() => {
    // Replace while typing so Back leaves Search rather than going through every letter.
    const h = setTimeout(() => setView({ kind: "search", q }, true), 140);
    return () => clearTimeout(h);
  }, [q]);
  return (
    <div className="mobile-page-in relative shrink-0 px-4 pb-2 pt-4">
      <Search size={19} className="pointer-events-none absolute left-7 top-10 -translate-y-1/2 text-accent" />
      <input
        autoFocus
        aria-label="Search your library"
        enterKeyHint="search"
        value={q}
        onChange={(e) => setQ(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
        }}
        placeholder="Songs, artists, albums"
        spellCheck={false}
        className="h-12 w-full rounded-2xl bg-panel pl-10 pr-12 text-fg outline-none ring-1 ring-line placeholder:text-muted focus:ring-accent"
      />
      {q && (
        <button aria-label="Clear search" onClick={() => setQ("")} className="absolute right-4 top-4 flex h-12 w-12 items-center justify-center text-muted">
          <X size={17} />
        </button>
      )}
    </div>
  );
}

function MoreRow({ icon, label, onClick, trailing, chevron = true }: { icon: ReactNode; label: string; onClick: () => void; trailing?: ReactNode; chevron?: boolean }) {
  return (
    <button onClick={onClick} className="flex min-h-15 w-full items-center gap-3 px-4 text-left text-[15px] font-medium active:bg-hover">
      <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-elev text-accent ring-1 ring-line">{icon}</span>
      <span className="min-w-0 flex-1 truncate">{label}</span>
      {trailing}
      {chevron && <ChevronRight size={18} className="text-faint" />}
    </button>
  );
}

/** Everything that doesn't get a bottom tab. */
export function MoreView() {
  const setView = useUi((s) => s.setView);
  const toggleDownloads = useUi((s) => s.toggleDownloads);
  const badge = useDownloadsBadge();
  const shortcuts = [
    { label: "Listening stats", icon: BarChart3, open: () => setView({ kind: "stats" }) },
    { label: "Sync with PC", icon: RefreshCw, open: () => setView({ kind: "settings", section: "sync" }) },
  ];
  return (
    <div className="h-full overflow-y-auto">
      <ViewHeader title="More" />
      <div className="mx-auto max-w-2xl space-y-4 px-4 pb-6">
        <div className="grid grid-cols-2 gap-3">
          {shortcuts.map(({ label, icon: Icon, open }) => (
            <button key={label} onClick={open} className="mobile-feature-panel flex min-h-28 min-w-0 flex-col items-start justify-between gap-3 rounded-3xl p-4 text-left text-sm font-bold ring-1 ring-line transition-transform active:scale-[0.98] motion-reduce:transition-none">
              <Icon size={26} strokeWidth={1.75} className="text-accent" />
              <span className="flex w-full items-center justify-between gap-1">{label}<ChevronRight size={16} className="shrink-0 text-muted" /></span>
            </button>
          ))}
        </div>
        <div className="divide-y divide-line overflow-hidden rounded-3xl bg-panel ring-1 ring-line">
          <MoreRow
            icon={<ArrowDownToLine size={20} />}
            label="Downloads"
            onClick={toggleDownloads}
            trailing={badge > 0 ? <span className="rounded-full bg-accent px-2 text-xs font-bold text-on-accent">{badge}</span> : undefined}
          />
          <MoreRow icon={<ListOrdered size={20} />} label="Queue" onClick={() => setView({ kind: "queue" })} />
          <MoreRow icon={<FolderTree size={20} />} label="Folders" onClick={() => setView({ kind: "folders" })} />
          <MoreRow icon={<SlidersHorizontal size={20} />} label="Equalizer" onClick={() => setView({ kind: "eq" })} />
          <MoreRow icon={<Settings2 size={20} />} label="Settings" onClick={() => setView({ kind: "settings" })} />
          <MoreRow
            icon={<Heart size={20} />}
            label="Support Undertone"
            chevron={false}
            onClick={() => api.openUrl(DONATE_URL).catch((e) => usePlayer.getState().pushToast("error", String(e)))}
          />
        </div>
      </div>
    </div>
  );
}

/**
 * The phone's Back button. The WebView handles Back through its history, so an entry is kept there
 * while there's something to go back to; with none, Back leaves the app as usual.
 */
export function useBackButton() {
  useEffect(() => {
    let armed = false;
    const canGoBack = () => {
      const u = useUi.getState();
      return !!useMenu.getState().open || !!u.backAction || u.lyricsOpen || u.queueOpen || u.downloadsOpen || u.nowPlaying || u.back.length > 0 || !!document.querySelector("[aria-modal=true]");
    };
    const arm = () => {
      if (!armed && canGoBack()) {
        armed = true;
        history.pushState(null, "");
      }
    };
    const onBack = () => {
      armed = false;
      const u = useUi.getState();
      const dialogs = document.querySelectorAll("[aria-modal=true]");
      const dialog = dialogs[dialogs.length - 1];
      if (useMenu.getState().open) useMenu.getState().close();
      else if (dialog) dialog.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      else if (u.lyricsOpen) u.setLyricsOpen(false);
      else if (u.queueOpen) u.toggleQueue();
      else if (u.downloadsOpen) u.toggleDownloads();
      else if (u.nowPlaying) u.setNowPlaying(false);
      else if (u.backAction) u.backAction();
      else u.goBack();
      arm();
    };
    window.addEventListener("popstate", onBack);
    const unUi = useUi.subscribe(arm);
    const unMenu = useMenu.subscribe(arm);
    const dialogs = new MutationObserver(arm);
    dialogs.observe(document.body, { childList: true, subtree: true });
    return () => {
      window.removeEventListener("popstate", onBack);
      unUi();
      unMenu();
      dialogs.disconnect();
    };
  }, []);
}

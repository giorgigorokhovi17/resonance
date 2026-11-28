import { EllipsisVertical, EyeOff, FileInput, Link2, ListMusic, Play, Plus } from "lucide-react";
import { useEffect, useRef } from "react";
import { openMenu, useMenu } from "../components/ContextMenu";
import { PrimaryButton, SecondaryButton } from "../components/EmptyState";
import { PlaylistCover } from "../components/PlaylistCover";
import { openPlaylistEditor } from "../components/PlaylistEditor";
import { openLinkImport } from "../components/LinkImportDialog";
import { ViewHeader } from "../components/ViewHeader";
import { usePinchDensity } from "../hooks/usePinchDensity";
import { api } from "../lib/api";
import { pickFiles } from "../lib/files";
import { isMobile } from "../lib/platform";
import type { Playlist } from "../lib/types";
import { useListStyle, zoomPlaylists } from "../store/listStyle";
import { usePlayer } from "../store/player";
import { usePlaylists } from "../store/playlists";
import { useUi } from "../store/ui";
import { playlistItemMenu, playPlaylist } from "./PlaylistView";

export async function importPlaylist() {
  const picked = await pickFiles({
    multiple: true,
    title: "Import playlist",
    filters: [
      { name: "Playlists (M3U, PLS, XSPF, WPL)", extensions: ["m3u", "m3u8", "pls", "xspf", "wpl"] },
      { name: "Undertone CSV export", extensions: ["csv"] },
    ],
  });
  for (const p of picked) {
    try {
      const r = await api.importPlaylist(p);
      const notes = [
        r.missing ? `${r.missing} file(s) not found` : "",
        r.skipped ? `${r.skipped} stream(s) or web link(s) left out` : "",
        r.review ? `${r.review} need${r.review === 1 ? "s" : ""} a decision (Export unmatched report)` : "",
      ].filter(Boolean);
      usePlayer
        .getState()
        .pushToast(
          r.missing ? "error" : "info",
          `${r.updated ? "Updated" : "Imported"} "${r.name}": ${r.total} songs${notes.length ? `, ${notes.join(", ")}` : ""}.`,
        );
      useUi.getState().setView({ kind: "playlist", id: r.id });
    } catch (e) {
      usePlayer.getState().pushToast("error", String(e));
    }
  }
}

function PlaylistCard({ p, density = 0 }: { p: Playlist; density?: number }) {
  const setView = useUi((s) => s.setView);
  if (isMobile) {
    return (
      <article className="relative min-w-0 select-none" onContextMenu={(e) => {
        if ((e.nativeEvent as PointerEvent).pointerType === "touch") e.preventDefault();
        else openMenu(e, playlistItemMenu(p));
      }}>
        <button data-playlist-open={p.id} aria-label={p.name} onClick={() => setView({ kind: "playlist", id: p.id })} className="block w-full rounded-2xl text-left transition-transform active:scale-[0.98] motion-reduce:transition-none">
          <PlaylistCover playlist={p} motion="tile" className="aspect-square w-full ring-1 ring-line" rounded="rounded-2xl" iconSize={36 - density * 6} />
          <span className={`block truncate px-0.5 pt-2.5 font-bold tracking-tight ${density ? "text-[13px]" : "text-[15px]"}`}>{p.name}</span>
          <span className="block truncate px-0.5 pb-0.5 text-xs text-muted">{p.description || `${p.trackCount} ${p.trackCount === 1 ? "song" : "songs"}`}</span>
        </button>
        <button aria-label={`Options for ${p.name}`} onClick={(e) => openMenu(e, playlistItemMenu(p))}
          className="group absolute right-1 top-1 flex h-11 w-11 items-start justify-end rounded-full text-white">
          <span className="grid size-6 place-items-center rounded-full bg-black/60 group-active:bg-black/80">
            <EllipsisVertical size={14} />
          </span>
        </button>
      </article>
    );
  }
  return (
    <div
      data-motion-hover
      onClick={() => setView({ kind: "playlist", id: p.id })}
      onContextMenu={(e) => openMenu(e, playlistItemMenu(p))}
      className="group min-w-0 cursor-pointer rounded-lg p-2.5 transition-colors duration-200 hover:bg-hover"
    >
      <div className="relative aspect-square w-full">
        <PlaylistCover playlist={p} motion="tile" className="h-full w-full shadow-[0_8px_24px_-8px_rgba(0,0,0,0.5)]" iconSize={48} />
        <button
          aria-label={`Play ${p.name}`}
          onClick={(e) => {
            e.stopPropagation();
            playPlaylist(p.id, 0, false);
          }}
          className="absolute bottom-2 right-2 flex h-11 w-11 translate-y-1.5 items-center justify-center rounded-full bg-accent text-on-accent opacity-0 shadow-lg transition-all duration-200 hover:scale-105 group-hover:translate-y-0 group-hover:opacity-100 mobile:hidden"
        >
          <Play size={18} fill="currentColor" strokeWidth={0} className="translate-x-px" />
        </button>
      </div>
      <div className="mt-2.5 flex items-center gap-1.5 text-[13.5px] font-medium">
        <span className="min-w-0 truncate">{p.name}</span>
        {p.hidden && (
          <span title="Hidden from the sidebar" className="shrink-0 text-faint">
            <EyeOff size={13} aria-label="Hidden from the sidebar" />
          </span>
        )}
      </div>
      <div className="truncate text-[12.5px] text-muted">
        {p.description || `${p.trackCount} song${p.trackCount === 1 ? "" : "s"}`}
      </div>
    </div>
  );
}

const TILE_WIDTH = [135, 86, 61];

function MobilePlaylists({ playlists }: { playlists: Playlist[] }) {
  const hiddenView = useUi((s) => s.view.kind === "playlists" && s.view.hidden === true);
  const setView = useUi((s) => s.setView);
  const density = useListStyle((s) => s.playlistDensity);
  const scrollRef = useRef<HTMLDivElement>(null);
  usePinchDensity(scrollRef, zoomPlaylists);
  const shown = playlists.filter((p) => !!p.hidden === hiddenView);
  const hiddenCount = playlists.filter((p) => p.hidden).length;

  useEffect(() => {
    const grid = scrollRef.current;
    if (!grid) return;

    const controller = new AbortController();
    const { signal } = controller;
    let timer: number | undefined;
    let x = 0;
    let y = 0;
    let held = false;
    const cancel = () => window.clearTimeout(timer);
    const start = (event: TouchEvent) => {
      cancel();
      if (event.touches.length !== 1 || !(event.target instanceof Element)) return;
      held = false;
      const button = event.target.closest<HTMLButtonElement>("[data-playlist-open]");
      if (!button || !grid.contains(button)) return;
      const playlist = playlists.find((p) => p.id === Number(button.dataset.playlistOpen));
      if (!playlist) return;
      x = event.touches[0].clientX;
      y = event.touches[0].clientY;
      timer = window.setTimeout(() => {
        const menu = useMenu.getState();
        if (menu.open) return;
        held = true;
        menu.show(x, y, playlistItemMenu(playlist));
      }, 500);
    };
    const move = (event: TouchEvent) => {
      const touch = event.touches[0];
      if (touch && Math.hypot(touch.clientX - x, touch.clientY - y) > 10) cancel();
    };
    const end = (event: TouchEvent) => {
      cancel();
      if (held && event.cancelable) event.preventDefault();
      if (!event.touches.length) held = false;
    };

    // Capture a second finger even when it lands outside the list, such as on the player.
    window.addEventListener("touchstart", start, { capture: true, passive: true, signal });
    grid.addEventListener("touchmove", move, { passive: true, signal });
    grid.addEventListener("scroll", cancel, { passive: true, signal });
    window.addEventListener("touchend", end, { capture: true, passive: false, signal });
    window.addEventListener("touchcancel", end, { capture: true, signal });
    return () => {
      cancel();
      controller.abort();
    };
  }, [playlists, hiddenView]);

  return (
    <div ref={scrollRef} className="h-full touch-pan-y overflow-y-auto">
      <ViewHeader
        title={hiddenView ? "Hidden playlists" : "Playlists"}
        subtitle={`${shown.length} playlist${shown.length === 1 ? "" : "s"}`}
        actions={!hiddenView && (
          <>
            <PrimaryButton onClick={() => openPlaylistEditor(null)}><Plus size={17} /> Create playlist</PrimaryButton>
            <SecondaryButton onClick={openLinkImport} title="Spotify, YouTube or Apple Music link"><Link2 size={16} /> From link</SecondaryButton>
            <SecondaryButton onClick={importPlaylist} title="M3U, PLS, XSPF, WPL or CSV file"><FileInput size={16} /> Import file</SecondaryButton>
            {hiddenCount > 0 && (
              <SecondaryButton onClick={() => setView({ kind: "playlists", hidden: true })}>
                <EyeOff size={16} /> Hidden playlists ({hiddenCount})
              </SecondaryButton>
            )}
          </>
        )}
      />
      {shown.length > 0 ? (
        <div className="grid gap-x-3 gap-y-5 px-4 pb-8" style={{ gridTemplateColumns: `repeat(auto-fill, minmax(min(${TILE_WIDTH[density]}px, 46%), 1fr))` }}>
          {shown.map((p) => <PlaylistCard key={p.id} p={p} density={density} />)}
        </div>
      ) : (
        <div className="flex flex-col items-center gap-3 px-4 py-12 text-center text-muted">
          <span className="grid size-16 place-items-center rounded-3xl bg-accent/10 text-accent"><ListMusic size={28} strokeWidth={1.5} /></span>
          <p className="text-[17px] font-semibold text-fg">{hiddenView ? "No hidden playlists" : hiddenCount ? "No visible playlists" : "No playlists yet"}</p>
        </div>
      )}
    </div>
  );
}

export function PlaylistsView() {
  const playlists = usePlaylists((s) => s.playlists);
  if (isMobile) return <MobilePlaylists playlists={playlists} />;
  return (
    <div className="h-full overflow-y-auto">
      <ViewHeader
        title="Playlists"
        subtitle={`${playlists.length} playlist${playlists.length === 1 ? "" : "s"}`}
        actions={
          <>
            <SecondaryButton onClick={openLinkImport} title="Spotify, YouTube or Apple Music link">
              <Link2 size={15} /> Import from link
            </SecondaryButton>
            <SecondaryButton onClick={importPlaylist} title="M3U, PLS, XSPF, WPL or CSV file">
              <FileInput size={15} /> Import file
            </SecondaryButton>
          </>
        }
      />
      <div className="grid grid-cols-[repeat(auto-fill,minmax(184px,1fr))] gap-1 px-6 pb-10 mobile:grid-cols-2 mobile:gap-3">
        <button
          onClick={() => openPlaylistEditor(null)}
          className="group cursor-pointer self-start rounded-lg p-2.5 text-left transition-colors duration-200 hover:bg-hover mobile:overflow-hidden mobile:rounded-2xl mobile:bg-panel mobile:p-0 mobile:ring-1 mobile:ring-line"
        >
          <div className="flex aspect-square w-full items-center justify-center rounded-lg border-2 border-dashed border-line text-muted transition-colors duration-200 group-hover:border-accent group-hover:text-accent mobile:rounded-none mobile:border-0 mobile:bg-accent/12 mobile:text-accent">
            <Plus size={44} strokeWidth={1.4} />
          </div>
          <div className="mt-2.5 text-[13.5px] font-medium mobile:px-3 mobile:pb-4 mobile:pt-0.5 mobile:font-semibold">Create playlist</div>
          <div className="text-[12.5px] text-muted mobile:hidden">Name, photo, description</div>
        </button>
        {playlists.map((p) => (
          <PlaylistCard key={p.id} p={p} />
        ))}
      </div>
    </div>
  );
}

import { AudioLines, Check, Clock3, EllipsisVertical, Trash2, X } from "lucide-react";
import { useEffect, type ReactNode } from "react";
import { displayArtist, fmtTime, isHiRes } from "../lib/format";
import type { Track } from "../lib/types";
import { liveCoverId } from "../store/library";
import { useListStyle } from "../store/listStyle";
import { usePlayer } from "../store/player";
import { useUi } from "../store/ui";
import { Cover } from "./Cover";

/** A file's format and resolution, as a small tag. */
export function Quality({ t, detailed = false }: { t: Track; detailed?: boolean }) {
  const hi = isHiRes(t);
  const khz = t.sampleRate ? +(t.sampleRate / 1000).toFixed(1) : null;
  const label = detailed
    ? [t.bitDepth && `${t.bitDepth}-bit`, khz && `${khz} kHz`, !t.bitDepth && t.bitrate && `${t.bitrate} kbps`].filter(Boolean).join(" / ")
    : t.bitDepth && khz ? `${t.bitDepth}/${khz}` : t.bitrate && t.bitrate >= 32 ? `${t.bitrate}k` : "";
  if (detailed && !t.codec && !label) return null;
  return (
    <span className="flex shrink-0 items-center gap-1.5 truncate text-[11.5px] mobile:overflow-visible">
      {(t.codec || !detailed) && (
        <span className={`rounded px-1 py-px text-[10px] font-semibold ring-1 ${hi ? "text-accent ring-accent/40" : "text-faint ring-line"}`}>
          {t.codec || "?"}
        </span>
      )}
      {label && <span className="text-muted">{label}</span>}
    </span>
  );
}

const COVER = { compact: 36, normal: 48, large: 60 };
const TITLE_SIZE = ["text-[15px]", "text-sm", "text-[13px]"];
const SEARCH_TITLE_SIZE = ["text-sm", "text-[13px]", "text-xs"];

/**
 * A song on a phone: tap plays it; the dots or a long press open its menu. With `selected` set
 * (true or false) the list is being selected from, and a tap ticks the song instead.
 */
export function TrackRow({
  track,
  subtitle,
  searchResult,
  dimmed,
  selected,
  onPlay,
  onMenu,
  trailing,
}: {
  track: Track;
  subtitle?: ReactNode;
  searchResult?: boolean;
  dimmed?: boolean;
  selected?: boolean;
  onPlay?: () => void;
  onMenu: (e: React.MouseEvent) => void;
  trailing?: ReactNode;
}) {
  const current = usePlayer((s) => s.status?.track?.path === track.path);
  const playing = usePlayer((s) => s.status?.state === "playing");
  const style = useListStyle();
  const expanded = style.songDensity === -1;
  const coverSize = COVER[style.size] - style.songDensity * (expanded ? 12 : 6);
  const titleSize = expanded ? "text-base" : (searchResult ? SEARCH_TITLE_SIZE : TITLE_SIZE)[style.songDensity];
  const titleLayout = searchResult ? "leading-snug [overflow-wrap:anywhere]" : expanded ? "line-clamp-2 leading-tight [overflow-wrap:anywhere]" : "truncate";
  const selecting = selected !== undefined;
  const artist = style.artist ? (subtitle ?? displayArtist(track)) : null;
  const album = (searchResult || expanded) && track.album;
  return (
    <div
      onClick={onPlay}
      onContextMenu={selecting ? (e) => e.preventDefault() : onMenu}
      className={`mx-2 flex items-center gap-2.5 rounded-xl pl-2 pr-0.5 transition-colors active:bg-hover ${searchResult ? (style.songDensity > 0 ? "flex-1 py-1.5" : "flex-1 py-2") : "h-full"} ${selected || current ? "bg-accent/10" : ""} ${dimmed ? "opacity-50" : ""}`}
    >
      {selecting && (
        <span className={`flex h-[22px] w-[22px] shrink-0 items-center justify-center rounded-full ring-2 ${selected ? "bg-accent text-on-accent ring-accent" : "ring-faint"}`}>
          {selected && <Check size={14} strokeWidth={3} />}
        </span>
      )}
      {style.cover && (
        <div className="relative shrink-0" style={{ width: coverSize, height: coverSize }}>
          <Cover coverId={liveCoverId(track)} className="size-full" rounded="rounded-lg" iconSize={18} />
          {current && (
            <span className="absolute inset-0 flex items-center justify-center rounded-lg bg-black/55">
              <AudioLines size={18} className={`text-white ${playing ? "animate-pulse" : ""}`} />
            </span>
          )}
        </div>
      )}
      <div className="min-w-0 flex-1">
        <div className={`${titleSize} ${titleLayout} ${style.bold ? "font-bold" : ""} ${current ? "font-semibold text-accent" : ""}`}>{track.title}</div>
        {expanded ? (
          <>
            {(artist || album) && (
              <div className="mt-0.5 truncate text-[13px] leading-tight text-muted">
                {artist}{artist && album && " · "}{album}
              </div>
            )}
            <div className="mt-1 flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-xs text-muted empty:hidden">
              {track.duration > 0 && (
                <span className="flex items-center gap-1 tabular">
                  <Clock3 size={12} aria-hidden="true" /> {fmtTime(track.duration)}
                </span>
              )}
              <Quality t={track} detailed />
            </div>
          </>
        ) : searchResult ? (
          <div className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs text-muted">
            {(artist || album) && (
              <span className="min-w-0 [overflow-wrap:anywhere]">
                {artist}{artist && album && " · "}{album}
              </span>
            )}
            {track.duration > 0 && <span className="tabular">{fmtTime(track.duration)}</span>}
            {style.quality && <Quality t={track} />}
          </div>
        ) : style.artist && <div className={`truncate text-muted ${style.songDensity ? "text-xs" : "text-[13px]"}`}>{artist}</div>}
      </div>
      {style.quality && !searchResult && !expanded && <Quality t={track} />}
      {trailing}
      {!selecting && (
        <button
          aria-label={`Options for ${track.title}`}
          onClick={(e) => {
            e.stopPropagation();
            onMenu(e);
          }}
          className="flex h-11 max-h-full w-11 shrink-0 items-center justify-center text-muted active:text-fg"
        >
          <EllipsisVertical size={19} />
        </button>
      )}
    </div>
  );
}

/** Across the top of a list while songs are being selected. */
export function SelectionBar({
  count,
  total,
  onAll,
  onClose,
  onDelete,
  onMenu,
}: {
  count: number;
  total: number;
  onAll: (all: boolean) => void;
  onClose: () => void;
  onDelete?: () => void;
  onMenu: (e: React.MouseEvent) => void;
}) {
  const all = count === total;
  return (
    <div className="glass-bar relative z-20 flex h-14 shrink-0 items-center gap-1 px-1 animate-in">
      <button aria-label="Stop selecting" onClick={onClose} className="flex h-11 w-11 items-center justify-center">
        <X size={21} />
      </button>
      <span className="min-w-0 flex-1 truncate text-[15px] font-semibold">{count} selected</span>
      <button onClick={() => onAll(!all)} className="h-11 rounded-full px-3 text-[14px] font-medium text-accent">
        {all ? "Select none" : "Select all"}
      </button>
      {onDelete && (
        <button aria-label="Delete selected songs" disabled={!count} onClick={onDelete} className="flex h-11 w-10 items-center justify-center text-warn disabled:opacity-30">
          <Trash2 size={19} />
        </button>
      )}
      <button aria-label="Options for the selected songs" disabled={!count} onClick={onMenu} className="flex h-11 w-10 items-center justify-center disabled:opacity-30">
        <EllipsisVertical size={20} />
      </button>
    </div>
  );
}

/** While `fn` is set, the phone's Back button runs it (see useBackButton). */
export function useBackAction(fn: (() => void) | null) {
  const on = !!fn;
  useEffect(() => {
    if (!on) return;
    useUi.setState({ backAction: fn });
    return () => useUi.setState({ backAction: null });
  }, [on]);
}

import { create } from "zustand";

type Density = 0 | 1 | 2;
type SongDensity = -1 | Density;

/** How the phone shows songs. Kept on the phone: it's about this screen, not the library. */
export interface ListStyle {
  size: "compact" | "normal" | "large";
  songDensity: SongDensity;
  playlistDensity: Density;
  cover: boolean;
  artist: boolean;
  bold: boolean;
  /** The quality tag on each song. */
  quality: boolean;
  /** The quality tag on the mini player. */
  playerQuality: boolean;
  /** See-through bars and cards. */
  glass: boolean;
}

const KEY = "list.style";
const DEFAULTS: ListStyle = { size: "normal", songDensity: 0, playlistDensity: 0, cover: true, artist: true, bold: false, quality: false, playerQuality: true, glass: true };

function load(): ListStyle {
  try {
    const style: ListStyle = { ...DEFAULTS, ...JSON.parse(localStorage.getItem(KEY) ?? "{}") };
    return {
      ...style,
      songDensity: style.songDensity === -1 || style.songDensity === 1 || style.songDensity === 2 ? style.songDensity : 0,
      playlistDensity: style.playlistDensity === 1 || style.playlistDensity === 2 ? style.playlistDensity : 0,
    };
  } catch {
    return DEFAULTS;
  }
}

const applyGlass = (on: boolean) => document.documentElement.classList.toggle("no-glass", !on);

export const useListStyle = create<ListStyle & { update: (p: Partial<ListStyle>) => void }>((set, get) => ({
  ...load(),
  update: (p) => {
    set(p);
    const { update: _, ...style } = get();
    applyGlass(style.glass);
    try {
      localStorage.setItem(KEY, JSON.stringify(style));
    } catch {
      /* ignore */
    }
  },
}));

applyGlass(useListStyle.getState().glass);

export function zoomSongList(steps: number) {
  const style = useListStyle.getState();
  const songDensity = Math.max(-1, Math.min(2, style.songDensity + steps)) as SongDensity;
  if (songDensity !== style.songDensity) style.update({ songDensity });
}

export function zoomPlaylists(steps: number) {
  const style = useListStyle.getState();
  const playlistDensity = Math.max(0, Math.min(2, style.playlistDensity + steps)) as Density;
  if (playlistDensity !== style.playlistDensity) style.update({ playlistDensity });
}

/** Height of a song row, including space for two title lines and metadata when expanded. */
export function rowHeight(s: Pick<ListStyle, "size" | "artist" | "songDensity">): number {
  const base = { compact: 52, normal: 64, large: 76 }[s.size];
  if (s.songDensity === -1) return base + 40;
  return base - s.songDensity * 6 - (s.artist ? 0 : 8);
}

export function useRowHeight(): number {
  return useListStyle((s) => rowHeight(s));
}

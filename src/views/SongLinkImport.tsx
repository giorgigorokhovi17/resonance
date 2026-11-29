import { Download, Loader2, Search } from "lucide-react";
import { useState } from "react";
import { api } from "../lib/api";
import { flyToDownloads } from "../lib/fly";
import { isMobile } from "../lib/platform";
import type { FoundFile, SongLink, SongLinkMatches } from "../lib/types";
import { usePlayer } from "../store/player";
import { useSoulseek } from "../store/soulseek";
import { FormatBadge } from "./SoulseekMissing";

const inputClass = "h-9 w-full min-w-0 rounded-md bg-bg px-3 text-[13px] text-fg outline-none ring-1 ring-line focus:ring-accent disabled:opacity-60 mobile:h-11 mobile:text-base";
const buttonClass = "inline-flex shrink-0 items-center gap-1.5 rounded-full px-3 py-1.5 text-[12.5px] font-semibold disabled:opacity-50 mobile:min-h-11";

export function SongLinkImport() {
  const signedIn = useSoulseek((s) => s.status.state === "signedIn");
  const ytReady = useSoulseek((s) => s.yt.enabled && s.yt.state === "ready");
  const [url, setUrl] = useState("");
  const [song, setSong] = useState<SongLink | null>(null);
  const [matches, setMatches] = useState<SongLinkMatches | null>(null);
  const [busy, setBusy] = useState<"reading" | "searching" | "downloading" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const canSearch = song && signedIn && song.title.trim() && song.artist.trim();
  const fallback = matches?.youtube;

  async function find() {
    if (busy || !url.trim() || (song && !canSearch)) return;
    setError(null);
    setMatches(null);
    try {
      let track = song;
      if (!track) {
        setBusy("reading");
        track = await api.readSongLink(url.trim());
        setSong(track);
      }
      if (useSoulseek.getState().status.state === "signedIn" && track.title.trim() && track.artist.trim()) {
        setBusy("searching");
        setMatches(await api.findSongLink(track));
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  }

  function editSong(next: SongLink) {
    setSong(next);
    setMatches(null);
    setError(null);
  }

  async function download(file: FoundFile, from: Element) {
    if (busy) return;
    setBusy("downloading");
    setError(null);
    const rect = from.getBoundingClientRect();
    try {
      const { username, path, size, name } = file;
      const added = await api.slskDownload([{ username, path, size, name }]);
      if (added) flyToDownloads(rect, added);
      usePlayer.getState().pushToast("info", added ? "Added to Downloads." : "Already in the download queue.");
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  }

  return (
    <div className="space-y-3">
      <form
        className="space-y-3"
        onSubmit={(e) => {
          e.preventDefault();
          void find();
        }}
      >
        <div className="flex flex-wrap items-center gap-2">
          <input
            aria-label="YouTube song link"
            autoComplete="off"
            placeholder="Paste a YouTube or YouTube Music link"
            value={url}
            disabled={!!busy}
            onChange={(e) => {
              setUrl(e.target.value);
              setSong(null);
              setMatches(null);
              setError(null);
            }}
            className={`${inputClass} flex-1 basis-56`}
          />
          <button type="submit" disabled={!!busy || !url.trim() || (song !== null && !canSearch)} className={`${buttonClass} accent-gradient text-on-accent`}>
            {busy === "reading" || busy === "searching" ? <Loader2 size={14} className="animate-spin" /> : <Search size={14} />}
            {song ? "Search Soulseek" : "Find song"}
          </button>
        </div>
        {song && (
          <div className="grid gap-2 sm:grid-cols-2">
            <label className="space-y-1 text-[12px] text-muted">
              <span>Song title</span>
              <input value={song.title} disabled={!!busy} onChange={(e) => editSong({ ...song, title: e.target.value })} className={inputClass} />
            </label>
            <label className="space-y-1 text-[12px] text-muted">
              <span>Artist</span>
              <input value={song.artist} disabled={!!busy} onChange={(e) => editSong({ ...song, artist: e.target.value })} className={inputClass} />
            </label>
          </div>
        )}
      </form>
      <div className="space-y-2 text-[12.5px] text-muted" aria-live="polite">
        {busy === "reading" && <p>Reading the YouTube link…</p>}
        {busy === "searching" && <p>Searching Soulseek for the best copy…</p>}
        {busy === "downloading" && <p>Adding to Downloads…</p>}
        {!busy && song && !signedIn && !matches && <p>Sign in to Soulseek {isMobile ? "on the Soulseek tab" : "below"} to search for this song.</p>}
        {!busy && song && signedIn && !canSearch && <p>Enter the song title and artist to search Soulseek.</p>}
        {error && <p className="text-warn">{error}</p>}
        {matches && (matches.files.length > 0 ? (
          <ul className="divide-y divide-line overflow-hidden rounded-lg bg-bg ring-1 ring-line">
            {matches.files.map((file, index) => (
              <li key={JSON.stringify([file.username, file.path])} className="flex flex-wrap items-center gap-x-3 gap-y-2 px-3 py-2">
                <div className="min-w-0 flex-1 basis-44">
                  <p className="break-words font-medium text-fg">{file.name}</p>
                  <p className="break-words text-[11.5px] text-faint">{file.username} · {file.freeSlots ? "Free slot" : "In the user's queue"}</p>
                </div>
                <FormatBadge f={file} />
                <button
                  type="button"
                  disabled={!!busy || !signedIn}
                  onClick={(e) => void download(file, e.currentTarget)}
                  className={`${buttonClass} ${index === 0 ? "accent-gradient text-on-accent" : "text-fg ring-1 ring-line hover:bg-hover"}`}
                  aria-label={`${index === 0 ? "Download best match for" : "Download"} ${file.name} from ${file.username}`}
                >
                  <Download size={14} /> {index === 0 ? "Download best match" : "Download"}
                </button>
              </li>
            ))}
          </ul>
        ) : (
          <div className="space-y-2">
            <p>No matching FLAC or 320 kbps MP3 found on Soulseek.</p>
            {ytReady && fallback && !isMobile && (
              <button type="button" disabled={!!busy} onClick={(e) => void download(fallback, e.currentTarget)} className={`${buttonClass} text-fg ring-1 ring-line hover:bg-hover`}>
                <Download size={14} /> Download from YouTube
                <FormatBadge f={fallback} />
              </button>
            )}
            {!isMobile && !ytReady && <p>Turn on YouTube downloads below to get the linked video’s audio.</p>}
          </div>
        ))}
      </div>
    </div>
  );
}

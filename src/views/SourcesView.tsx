import { ArrowDownToLine, Cloud, Download, Link2, ListPlus, TvMinimalPlay } from "lucide-react";
import { useState, type ReactNode } from "react";
import { useDownloadsBadge } from "../components/DownloadsPanel";
import { openLinkImport } from "../components/LinkImportDialog";
import { ViewHeader } from "../components/ViewHeader";
import { isMobile } from "../lib/platform";
import { useUi } from "../store/ui";
import { SongLinkImport } from "./SongLinkImport";
import { SoulseekPanel } from "./SoulseekPanel";
import { YouTubePanel } from "./YouTubePanel";

/**
 * Getting music in from elsewhere. Soulseek downloads go into a library folder; playlist links
 * (Spotify, YouTube, Apple Music) are matched against files you already have.
 */
export function SourcesView() {
  if (isMobile) return <MobileSources />;
  return (
    <div className="h-full overflow-y-auto pb-8">
      <div className="mx-auto max-w-3xl">
        <ViewHeader title="Sources" subtitle="Get music and playlists in from other places." />
        <div className="space-y-4 px-8 mobile:space-y-3 mobile:px-3">
          <SourceCard
            icon={<Link2 size={20} />}
            name="Import song from link"
            kind="Recommended"
            body="Paste a YouTube or YouTube Music link to find a high-quality copy on Soulseek."
            live
          >
            <SongLinkImport />
          </SourceCard>

          <SourceCard
            icon={<Download size={20} />}
            name="Soulseek"
            kind="Download"
            body="Search the Soulseek network and download files straight into a library folder. Downloaded files are read-only, like the rest of your library."
            live
          >
            <SoulseekPanel />
          </SourceCard>

          <SourceCard
            icon={<TvMinimalPlay size={20} />}
            name="YouTube"
            kind="Download"
            body="For songs Soulseek doesn't have: finds them on YouTube Music and downloads the audio with yt-dlp. Lower quality, but almost everything is there."
            live
          >
            <YouTubePanel />
          </SourceCard>

          <SourceCard
            icon={<ListPlus size={20} />}
            name="Spotify, YouTube and Apple Music"
            kind="Playlist import"
            body="Paste a public playlist or album link; no sign-in. Songs you have are matched to your files. The rest stay in the playlist as missing, and you can get them from Soulseek or YouTube."
            live
          >
            <button
              onClick={openLinkImport}
              className="accent-gradient text-on-accent inline-flex items-center gap-1.5 rounded-full px-4 py-1.5 text-[12.5px] font-semibold"
            >
              <Link2 size={14} /> Import playlist from link
            </button>
          </SourceCard>

          <SourceCard
            icon={<Cloud size={20} />}
            name="SoundCloud"
            kind="Playlist import"
            body="Import SoundCloud sets and match them to your files."
            planned={["Not planned yet"]}
          />
        </div>
      </div>
    </div>
  );
}

const MOBILE_SOURCES = [
  { name: "Soulseek", icon: Download },
  { name: "Import", icon: Link2 },
] as const;

function MobileSources() {
  const [source, setSource] = useState<(typeof MOBILE_SOURCES)[number]["name"]>("Soulseek");
  const toggleDownloads = useUi((s) => s.toggleDownloads);
  const active = useDownloadsBadge();

  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-2xl pb-6">
        <div className="flex flex-wrap items-center justify-between gap-2 px-4 pb-4 pt-5">
          <h1 className="mobile-page-title font-display">Sources</h1>
          <button onClick={toggleDownloads} className="inline-flex min-h-11 items-center gap-2 rounded-full bg-panel px-3 text-sm font-medium ring-1 ring-line active:bg-hover">
            <ArrowDownToLine size={17} className="text-accent" /> Downloads
            {active > 0 && <span className="rounded-full bg-accent/15 px-1.5 text-xs text-accent">{active > 99 ? "99+" : active}</span>}
          </button>
        </div>
        <div className="space-y-4 px-4">
          <div className="grid grid-cols-2 gap-1 rounded-2xl bg-elev p-1 ring-1 ring-line" role="group" aria-label="Music sources">
            {MOBILE_SOURCES.map(({ name, icon: Icon }) => (
              <button key={name} aria-pressed={source === name} onClick={() => setSource(name)}
                className="flex min-h-11 items-center justify-center gap-2 rounded-xl text-sm font-semibold text-muted transition-colors aria-pressed:bg-accent aria-pressed:text-on-accent motion-reduce:transition-none">
                <Icon size={19} />
                {name}
              </button>
            ))}
          </div>
          <section key={source} aria-label={source} className="mobile-page-in min-w-0 space-y-4">
            {source === "Soulseek" && <SoulseekPanel />}
            {source === "Import" && (
              <>
                <div className="mobile-feature-panel space-y-3 rounded-3xl p-4 ring-1 ring-line">
                  <h2 className="text-base font-semibold">Import song from link</h2>
                  <p className="text-sm text-muted">Paste a YouTube link to find the song on Soulseek.</p>
                  <SongLinkImport />
                </div>
                <div className="mobile-feature-panel space-y-4 rounded-3xl p-4 ring-1 ring-line">
                  <p className="text-sm text-muted">Bring in a playlist or album from Spotify, YouTube, or Apple Music.</p>
                  <button onClick={openLinkImport} className="inline-flex min-h-11 items-center gap-2 rounded-full bg-accent px-4 font-semibold text-on-accent">
                    <Link2 size={16} /> Import playlist from link
                  </button>
                </div>
              </>
            )}
          </section>
        </div>
      </div>
    </div>
  );
}

function SourceCard({
  icon,
  name,
  kind,
  body,
  planned = [],
  live = false,
  children,
}: {
  icon: ReactNode;
  name: string;
  kind: string;
  body: string;
  planned?: string[];
  /** Working, rather than a placeholder. */
  live?: boolean;
  children?: ReactNode;
}) {
  return (
    <section className="rounded-xl bg-panel p-5 ring-1 ring-line mobile:p-4" aria-disabled={!live}>
      <div className="flex items-start gap-4 mobile:block">
        <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-bg text-accent ring-1 ring-line mobile:hidden">{icon}</div>
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <h2 className="text-[15px] font-semibold">{name}</h2>
            <span className="text-[12px] text-muted">{kind}</span>
            {!live && (
              <span className="ml-auto rounded-full bg-bg px-2.5 py-0.5 text-[11px] font-semibold uppercase tracking-wider text-faint ring-1 ring-line">
                Coming soon
              </span>
            )}
          </div>
          <p className="mt-1 text-[12.5px] leading-relaxed text-muted">{body}</p>
          {planned.length > 0 && (
            <ul className="mt-3 space-y-1 text-[12.5px] text-faint">
              {planned.map((p) => (
                <li key={p} className="flex items-center gap-2">
                  <span className="h-1 w-1 rounded-full bg-faint" />
                  {p}
                </li>
              ))}
            </ul>
          )}
          {children && <div className={live ? "mt-4" : "pointer-events-none mt-4 select-none opacity-60"}>{children}</div>}
        </div>
      </div>
    </section>
  );
}

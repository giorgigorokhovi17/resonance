//! Tauri commands for the Sources page.

use serde::Serialize;
use tauri::State;

use super::soulseek::{self, DownloadRequest, Job, Status};
use crate::settings::SoulseekSettings;
use crate::AppState;

type CmdResult<T> = Result<T, String>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlskSettingsView {
    #[serde(flatten)]
    pub settings: SoulseekSettings,
    /// The folder downloads actually go to (the setting, or the default), if there is one.
    pub effective_folder: Option<String>,
    /// Whether that folder is inside a library folder, so downloads show up in the library.
    pub in_library: bool,
}

fn library_folders(state: &AppState) -> Vec<String> {
    state.library.folders().map(|f| f.into_iter().map(|f| f.path).collect()).unwrap_or_default()
}

fn settings_view(state: &AppState) -> SlskSettingsView {
    let settings = state.settings.get().soulseek;
    let libs = library_folders(state);
    #[cfg(target_os = "android")]
    let folder = Some(std::path::PathBuf::from(crate::android_soulseek::PUBLISHED_ROOT));
    #[cfg(not(target_os = "android"))]
    let folder = soulseek::download_folder(settings.download_folder.as_deref(), &libs);
    let in_library = folder.as_ref().is_some_and(|f| {
        let f = f.to_string_lossy().replace('\\', "/").to_lowercase();
        libs.iter().any(|l| {
            let l = l.replace('\\', "/").trim_end_matches('/').to_lowercase();
            f == l || f.starts_with(&format!("{l}/"))
        })
    });
    SlskSettingsView { settings, effective_folder: folder.map(|f| f.to_string_lossy().into_owned()), in_library }
}

fn download_target_folder(state: &AppState) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        let _ = state;
        crate::android_soulseek::staging_dir()
            .map(|p| p.to_string_lossy().into_owned())
            .ok_or_else(|| "App storage isn't ready yet.".into())
    }
    #[cfg(not(target_os = "android"))]
    {
        settings_view(state)
            .effective_folder
            .ok_or_else(|| "Choose a download folder first, or add a library folder in Settings.".into())
    }
}

#[tauri::command]
pub fn slsk_status(state: State<'_, AppState>) -> Status {
    state.soulseek.status()
}

#[tauri::command]
pub async fn slsk_sign_in(state: State<'_, AppState>, username: String, password: String, remember: bool) -> CmdResult<Status> {
    let slsk = state.soulseek.clone();
    let settings = state.settings.get().soulseek;
    tauri::async_runtime::spawn_blocking(move || slsk.sign_in(username, password, remember, settings))
        .await
        .map_err(|e| e.to_string())?
}

/// Sign in again with the saved account.
#[tauri::command]
pub async fn slsk_reconnect(state: State<'_, AppState>) -> CmdResult<Status> {
    let slsk = state.soulseek.clone();
    tauri::async_runtime::spawn_blocking(move || slsk.reconnect()).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn yt_status(state: State<'_, AppState>) -> super::youtube::YtStatus {
    state.youtube.status()
}

/// Turn YouTube downloads on (installing yt-dlp and QuickJS when needed) or off.
#[tauri::command]
pub fn yt_set_enabled(state: State<'_, AppState>, enabled: bool) -> super::youtube::YtStatus {
    state.settings.update(|s| s.youtube.enabled = enabled);
    state.youtube.set_enabled(enabled);
    state.youtube.status()
}

/// Try installing the YouTube tools again after a failure.
#[tauri::command]
pub fn yt_install(state: State<'_, AppState>) {
    state.youtube.install();
}

#[tauri::command]
pub fn slsk_sign_out(state: State<'_, AppState>, forget: bool) {
    state.soulseek.sign_out(forget);
}

#[tauri::command]
pub fn slsk_search(state: State<'_, AppState>, query: String) -> CmdResult<u64> {
    state.soulseek.search(query)
}

#[tauri::command]
pub fn slsk_stop_search(state: State<'_, AppState>) {
    state.soulseek.stop_search();
}

#[tauri::command]
pub fn slsk_downloads(state: State<'_, AppState>) -> Vec<Job> {
    state.soulseek.jobs()
}

#[tauri::command]
pub fn slsk_download(state: State<'_, AppState>, items: Vec<DownloadRequest>) -> CmdResult<usize> {
    let folder = download_target_folder(&state)?;
    state.soulseek.download(std::path::Path::new(&folder), items)
}

#[tauri::command]
pub fn slsk_cancel(state: State<'_, AppState>, id: u64) {
    state.soulseek.cancel(id);
}

#[tauri::command]
pub fn slsk_retry(state: State<'_, AppState>, id: u64) -> CmdResult<()> {
    state.soulseek.retry(id)
}

#[tauri::command]
pub fn slsk_clear_finished(state: State<'_, AppState>) {
    state.soulseek.clear_finished();
}

#[tauri::command]
pub fn slsk_settings(state: State<'_, AppState>) -> SlskSettingsView {
    settings_view(&state)
}

/// Saves Soulseek options. Listening changes apply at the next sign-in.
#[tauri::command]
pub fn slsk_update_settings(state: State<'_, AppState>, settings: SoulseekSettings) -> SlskSettingsView {
    let saved = state.settings.update(|s| {
        s.soulseek = SoulseekSettings {
            download_folder: settings.download_folder.map(|f| f.trim().to_string()).filter(|f| !f.is_empty()),
            listen: settings.listen,
            listen_port: if settings.listen_port < 1024 { 2234 } else { settings.listen_port },
            wifi_only: settings.wifi_only,
        };
    });
    state.soulseek.set_settings(saved.soulseek);
    settings_view(&state)
}

// ---- paste-a-link import ----------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkImport {
    #[serde(flatten)]
    pub outcome: crate::library::interchange::ImportOutcome,
    /// "Spotify", "YouTube" or "Apple Music".
    pub service: &'static str,
    /// Set when the service only gave part of the playlist.
    pub note: Option<String>,
}

/// Whether `url` is a link Undertone can import (for live feedback while typing).
#[tauri::command]
pub fn check_link(url: String) -> Option<super::links::LinkInfo> {
    super::links::parse_link(&url).map(|l| l.info())
}

/// Read a public Spotify / YouTube / Apple Music playlist or album link and import it: every
/// song goes through the matcher; ones you don't have stay in the playlist as missing, ready to
/// be found on Soulseek. Importing the same link again updates its playlist.
#[tauri::command]
pub async fn import_link(app: tauri::AppHandle, state: State<'_, AppState>, url: String) -> CmdResult<LinkImport> {
    use tauri::Emitter;
    let link = super::links::parse_link(&url)
        .ok_or("That isn't a public Spotify, YouTube or Apple Music playlist or album link.")?;
    let fetched = super::links::fetch(&link).await.map_err(|e| format!("{e:#}"))?;
    let lib = state.library.clone();
    let playlist = fetched.playlist;
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        crate::library::interchange::import_into_db(&mut lib.db.lock(), &playlist, std::path::Path::new("."))
            .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = app.emit("playlists:changed", ());
    Ok(LinkImport { outcome, service: link.info().service, note: fetched.note })
}

#[tauri::command]
pub async fn read_song_link(url: String) -> CmdResult<super::links::song::SongLink> {
    #[cfg(target_os = "android")]
    {
        let id = super::links::song::video_id(&url).ok_or("Paste a YouTube or YouTube Music song link.")?;
        tauri::async_runtime::spawn_blocking(move || crate::android_commands::read_song_metadata(id)).await.map_err(|e| e.to_string())?
    }
    #[cfg(not(target_os = "android"))]
    {
        super::links::song::read(&url).await
    }
}

#[derive(Serialize)]
pub struct SongLinkMatches {
    files: Vec<super::missing::Found>,
    youtube: Option<super::missing::Found>,
}

/// Search for one song without creating a playlist. Only offer the linked video after a miss.
#[tauri::command]
pub async fn find_song_link(state: State<'_, AppState>, song: super::links::song::SongLink) -> CmdResult<SongLinkMatches> {
    use super::{missing, youtube};
    use crate::library::interchange::TrackRef;

    if !youtube::valid_video_id(&song.id) {
        return Err("Paste a YouTube or YouTube Music song link.".into());
    }
    let title = song.title.trim().to_string();
    let artist = song.artist.trim().to_string();
    if title.is_empty() || artist.is_empty() {
        return Err("Enter the song title and artist first.".into());
    }
    let reference = TrackRef { title: title.clone(), artists: vec![artist.clone()], ..Default::default() };
    let queries = missing::queries(&reference);
    if queries.is_empty() {
        return Err("The title and artist are too short to search for.".into());
    }
    let slsk = state.soulseek.clone();
    let matches = tauri::async_runtime::spawn_blocking(move || missing::search_soulseek(&slsk, &reference, &queries, None))
        .await
        .map_err(|e| e.to_string())?;
    if !matches.files.is_empty() {
        return Ok(SongLinkMatches { files: matches.files, youtube: None });
    }
    if let Some(error) = matches.error {
        return Err(error);
    }
    let video = youtube::Details { id: song.id, title, artist, album: String::new(), duration: None, channel: String::new() };
    Ok(SongLinkMatches { files: Vec::new(), youtube: cfg!(desktop).then(|| youtube::found(&video, None)) })
}

// ---- missing songs → Soulseek -----------------------------------------------------------------

/// Find the songs an imported playlist is missing: entries with nothing like them in the library,
/// plus (Soulseek first) ones waiting for review, which may be a different version. `keys` limits
/// it to some entries. Results arrive as `slsk:find` events. With `mode` "soulseekFirst" nothing
/// downloads until approved; with "youtube" (the user's choice when importing a YouTube playlist)
/// every song found downloads right away.
#[tauri::command]
pub async fn find_missing(
    state: State<'_, AppState>,
    playlist_id: i64,
    keys: Option<Vec<String>>,
    mode: Option<super::missing::FindMode>,
) -> CmdResult<usize> {
    use super::missing::FindMode;
    let mode = mode.unwrap_or_default();
    let signed_in = state.soulseek.status().state == soulseek::ConnState::SignedIn;
    let yt_ready = state.youtube.ready();
    match mode {
        FindMode::YouTube if !yt_ready => return Err("Turn on YouTube downloads in Settings → Sources first.".into()),
        FindMode::SoulseekFirst if !signed_in && !yt_ready => {
            return Err("Sign in to Soulseek, or turn on YouTube downloads (Sources page).".into())
        }
        _ => {}
    }
    let lib = state.library.clone();
    let review = tauri::async_runtime::spawn_blocking(move || {
        crate::library::interchange::playlist_review(&mut lib.db.lock(), playlist_id).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    // Taking YouTube's copy is for songs not in the library at all.
    let pending = if mode == FindMode::YouTube { Vec::new() } else { review.pending };
    let refs: Vec<(String, crate::library::interchange::TrackRef)> = review
        .missing
        .into_iter()
        .chain(pending)
        .filter(|i| keys.as_ref().is_none_or(|k| k.contains(&i.result.ref_key)))
        .map(|i| (i.result.ref_key, i.reference))
        .collect();
    if refs.is_empty() {
        return Err("Nothing in this playlist is missing.".into());
    }
    let on_found: Option<super::missing::OnFound> = if mode == FindMode::YouTube {
        let folder = download_target_folder(&state)?;
        let slsk = state.soulseek.clone();
        Some(std::sync::Arc::new(move |key: &str, f: &super::missing::Found| {
            let req = DownloadRequest { username: f.username.clone(), path: f.path.clone(), size: f.size, link_key: Some(key.into()), name: Some(f.name.clone()) };
            if let Err(e) = slsk.download(std::path::Path::new(&folder), vec![req]) {
                log::warn!("couldn't start a YouTube download: {e}");
            }
        }))
    } else {
        None
    };
    Ok(state.finder.start(state.soulseek.clone(), Some(state.youtube.clone()), playlist_id, refs, mode, on_found))
}

/// Look on Soulseek for better copies of a playlist's YouTube downloads. Results arrive as
/// `slsk:find` events, keyed `upgrade:<path>`. Nothing downloads until approved, and YouTube is
/// never asked again.
#[tauri::command]
pub async fn find_better_copies(state: State<'_, AppState>, playlist_id: i64) -> CmdResult<usize> {
    use super::missing::{upgrade_ref, FindMode, UPGRADE_KEY};
    use crate::library::{db, interchange::TrackRef};
    if state.soulseek.status().state != soulseek::ConnState::SignedIn {
        return Err("Sign in to Soulseek first.".into());
    }
    let lib = state.library.clone();
    let refs = tauri::async_runtime::spawn_blocking(move || -> CmdResult<Vec<(String, TrackRef)>> {
        let items = db::playlist_items(&lib.db.lock(), playlist_id).map_err(|e| e.to_string())?;
        let mut items: Vec<(String, Option<String>)> = items.into_iter().filter(|(p, _)| super::youtube::is_download(p)).collect();
        let mut seen = std::collections::HashSet::new();
        items.retain(|(p, _)| seen.insert(p.clone()));
        let paths: Vec<String> = items.iter().map(|(p, _)| p.clone()).collect();
        let tracks = lib.resolve_paths(&paths);
        let conn = lib.db.lock();
        let stored = |key: &Option<String>| {
            let json = db::match_ref_json(&conn, key.as_deref()?).ok().flatten()?;
            serde_json::from_str::<TrackRef>(&json).ok()
        };
        Ok(tracks
            .into_iter()
            .zip(&items)
            .filter(|((_, missing), _)| !missing)
            .map(|((t, _), (path, key))| (format!("{UPGRADE_KEY}{path}"), upgrade_ref(&t, stored(key))))
            .collect())
    })
    .await
    .map_err(|e| e.to_string())??;
    if refs.is_empty() {
        return Err("No song in this playlist came from YouTube.".into());
    }
    Ok(state.finder.start(state.soulseek.clone(), None, playlist_id, refs, FindMode::SoulseekFirst, None))
}

#[tauri::command]
pub fn stop_find(state: State<'_, AppState>, playlist_id: i64) {
    state.finder.stop(playlist_id);
}

/// Cancel the Soulseek search for one song (skipped if waiting, stopped if running).
#[tauri::command]
pub fn skip_find(state: State<'_, AppState>, key: String) {
    state.finder.skip(&key);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FindStatus {
    pub running: bool,
    pub results: Vec<super::missing::FindResult>,
}

/// Results found so far for these entries (kept while the app runs).
#[tauri::command]
pub fn find_results(state: State<'_, AppState>, playlist_id: i64, keys: Vec<String>) -> FindStatus {
    FindStatus { running: state.finder.is_running(playlist_id), results: state.finder.results(&keys) }
}

/// Download approved files; each one replaces its playlist entry when it finishes.
#[tauri::command]
pub fn download_found(state: State<'_, AppState>, items: Vec<DownloadRequest>) -> CmdResult<usize> {
    if items.iter().any(|i| i.link_key.is_none()) {
        return Err("Each file needs the playlist entry it's for.".into());
    }
    let folder = download_target_folder(&state)?;
    state.soulseek.download(std::path::Path::new(&folder), items)
}

/// Other versions of one missing song (original, slowed, hardstyle, …), on Soulseek and YouTube.
/// Reuses the last result for that song unless `fresh`.
#[tauri::command]
pub async fn find_versions(state: State<'_, AppState>, playlist_id: i64, key: String, fresh: bool) -> CmdResult<super::versions::VersionsResult> {
    if !fresh {
        if let Some(r) = state.versions.cached(&key) {
            return Ok(r);
        }
    }
    if state.soulseek.status().state != soulseek::ConnState::SignedIn && !state.youtube.ready() {
        return Err("Sign in to Soulseek, or turn on YouTube downloads (Sources page).".into());
    }
    let lib = state.library.clone();
    let k = key.clone();
    let review = tauri::async_runtime::spawn_blocking(move || {
        crate::library::interchange::playlist_review(&mut lib.db.lock(), playlist_id).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    let reference = review
        .missing
        .into_iter()
        .chain(review.pending)
        .find(|i| i.result.ref_key == k)
        .map(|i| i.reference)
        .ok_or("That song isn't missing from this playlist any more.")?;
    let (versions, slsk, yt) = (state.versions.clone(), state.soulseek.clone(), state.youtube.clone());
    tauri::async_runtime::spawn_blocking(move || versions.search(slsk, Some(yt), key, reference)).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cancel_versions(state: State<'_, AppState>) {
    state.versions.cancel();
}

//! Tauri commands (the UI's API).

use std::collections::HashSet;
use std::path::Path;

use tauri::{AppHandle, Emitter, Manager, State};

use crate::audio::engine::{Command, PlayerStatus, MAX_CROSSFADE};
use crate::audio::eq::EqSettings;
use crate::audio::output::{self, DeviceInfo};
use crate::audio::types::{OutputMode, ReplayGainMode};
use crate::library::db::{self, Folder, Media, Playlist};
use crate::library::interchange::{self, ImportOutcome, PlaylistItem};
use crate::library::media::{self as media_files, Backdrop, MediaKind, Purpose};
use crate::library::{csv, m3u, recycle, xspf};
use crate::library::model::{is_audio_file, Track};
use crate::library::ScanRequest;
use crate::queue::{QueueSnapshot, RepeatMode};
use crate::settings::{EqPreset, Settings};
use crate::AppState;

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub fn emit_queue(app: &AppHandle, state: &AppState) {
    let snap = state.engine.queue.lock().snapshot();
    state.queue_dirty.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = app.emit("queue:changed", snap);
}

fn emit_playlists(app: &AppHandle) {
    let _ = app.emit("playlists:changed", ());
}

/// Expand dropped/opened paths: folders are walked recursively, files filtered to audio.
fn expand_paths(paths: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for p in paths {
        let path = Path::new(p);
        if path.is_dir() {
            let mut files: Vec<String> = walkdir::WalkDir::new(path)
                .into_iter()
                .filter_map(|e| e.ok())
                .filter(|e| e.file_type().is_file() && is_audio_file(e.path()))
                .map(|e| e.path().to_string_lossy().to_string())
                .collect();
            files.sort_by_key(|f| f.to_lowercase());
            out.extend(files);
        } else if path.is_file() && is_audio_file(path) {
            out.push(p.clone());
        }
    }
    out
}

fn start_queue(app: &AppHandle, state: &AppState, tracks: Vec<Track>, start: usize) {
    let item = state.engine.queue.lock().replace(tracks, start);
    if let Some(item) = item {
        state.engine.send(Command::PlayItem { uid: item.uid, start: 0.0, paused: false });
    }
    emit_queue(app, state);
}

/// Play files handed to the app from outside (command line / second instance).
pub fn open_external(app: &AppHandle, paths: Vec<String>) {
    use tauri::Manager;
    let app = app.clone();
    std::thread::spawn(move || {
        let Some(state) = app.try_state::<AppState>() else { return };
        let files = expand_paths(&paths);
        let tracks: Vec<Track> =
            state.library.resolve_paths(&files).into_iter().filter(|(_, m)| !m).map(|(t, _)| t).collect();
        if !tracks.is_empty() {
            start_queue(&app, &state, tracks, 0);
        }
    });
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

// ---- playback ---------------------------------------------------------------------------------

#[tauri::command]
pub fn get_status(state: State<'_, AppState>) -> PlayerStatus {
    state.engine.status()
}

/// Play arbitrary files or folders (Explorer drag & drop, file picker, "Open with").
#[tauri::command]
pub async fn play_files(app: AppHandle, state: State<'_, AppState>, paths: Vec<String>) -> CmdResult<()> {
    let lib = state.library.clone();
    let tracks: Vec<Track> = tauri::async_runtime::spawn_blocking(move || {
        let files = expand_paths(&paths);
        lib.resolve_paths(&files).into_iter().filter(|(_, missing)| !missing).map(|(t, _)| t).collect()
    })
    .await
    .map_err(err)?;
    if tracks.is_empty() {
        return Err("No playable audio files were selected.".into());
    }
    start_queue(&app, &state, tracks, 0);
    Ok(())
}

/// Play files by path (playlists may reference files outside the library).
#[tauri::command]
pub async fn play_paths(app: AppHandle, state: State<'_, AppState>, paths: Vec<String>, start: usize) -> CmdResult<()> {
    let lib = state.library.clone();
    let start_path = paths.get(start).cloned();
    let tracks: Vec<Track> = tauri::async_runtime::spawn_blocking(move || {
        lib.resolve_paths(&paths).into_iter().filter(|(_, missing)| !missing).map(|(t, _)| t).collect()
    })
    .await
    .map_err(err)?;
    if tracks.is_empty() {
        return Err("None of these files can be found.".into());
    }
    let start = start_path.and_then(|p| tracks.iter().position(|t| t.path == p)).unwrap_or(0);
    start_queue(&app, &state, tracks, start);
    Ok(())
}

#[tauri::command]
pub fn toggle_play(state: State<'_, AppState>) {
    state.engine.send(Command::Toggle);
}

#[tauri::command]
pub fn play(state: State<'_, AppState>) {
    state.engine.send(Command::Play);
}

#[tauri::command]
pub fn pause(state: State<'_, AppState>) {
    state.engine.send(Command::Pause);
}

#[tauri::command]
pub fn stop(state: State<'_, AppState>) {
    state.engine.send(Command::Stop);
}

#[tauri::command]
pub fn next_track(state: State<'_, AppState>) {
    state.engine.send(Command::Next);
}

#[tauri::command]
pub fn previous_track(state: State<'_, AppState>, skip_restart: Option<bool>) {
    let command = if skip_restart.unwrap_or(false) { Command::SkipBackward } else { Command::Previous };
    state.engine.send(command);
}

#[tauri::command]
pub fn seek(state: State<'_, AppState>, position: f64) {
    state.engine.send(Command::Seek(position));
}

#[tauri::command]
pub fn set_volume(state: State<'_, AppState>, volume: f64) {
    state.engine.set_volume(volume);
    state.settings.update(|s| s.volume = volume.clamp(0.0, 1.0));
}

#[tauri::command]
pub fn set_muted(state: State<'_, AppState>, muted: bool) {
    state.engine.set_muted(muted);
}

// ---- library ----------------------------------------------------------------------------------

#[tauri::command]
pub fn get_library_folders(state: State<'_, AppState>) -> CmdResult<Vec<Folder>> {
    state.library.folders().map_err(err)
}

/// Android: asks for the audio permission if needed and opens the system folder picker. Returns
/// the picked folder's path, or None when cancelled. Desktop uses the dialog plugin instead.
#[tauri::command]
pub async fn pick_music_folder() -> CmdResult<Option<String>> {
    #[cfg(target_os = "android")]
    {
        tauri::async_runtime::spawn_blocking(crate::android_library::pick_folder).await.map_err(err)?
    }
    #[cfg(not(target_os = "android"))]
    {
        Err("Only the Android app has this picker.".into())
    }
}

/// Android: the system file picker. Returns the paths of copies in the app's cache (documents
/// there aren't files the app can open by path). Desktop uses the dialog plugin instead.
#[tauri::command]
pub async fn pick_files(multiple: bool) -> CmdResult<Vec<String>> {
    #[cfg(target_os = "android")]
    {
        tauri::async_runtime::spawn_blocking(move || crate::android_library::pick_files(multiple)).await.map_err(err)?
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = multiple;
        Err("Only the Android app has this picker.".into())
    }
}

/// Android: where to write an export before `export_file` copies it out (in the app's cache).
#[tauri::command]
pub fn export_path(app: AppHandle, name: String) -> CmdResult<String> {
    let safe: String = name.chars().map(|c| if c == '/' || c == '\\' || c.is_control() { '_' } else { c }).collect();
    let dir = app.path().app_cache_dir().map_err(err)?.join("export");
    std::fs::create_dir_all(&dir).map_err(err)?;
    Ok(dir.join(safe).to_string_lossy().to_string())
}

/// Android: opens the system "save as" screen for `name` and copies the file at `path` there.
/// False when cancelled. The cache copy is removed either way.
#[tauri::command]
pub async fn export_file(path: String, name: String) -> CmdResult<bool> {
    #[cfg(target_os = "android")]
    {
        let p = path.clone();
        let saved = tauri::async_runtime::spawn_blocking(move || crate::android_library::export_file(&p, &name)).await.map_err(err)?;
        let _ = std::fs::remove_file(&path);
        saved
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (path, name);
        Err("Only the Android app has this screen.".into())
    }
}

#[tauri::command]
pub fn add_library_folder(state: State<'_, AppState>, path: String) -> CmdResult<Vec<Folder>> {
    let p = Path::new(&path);
    if !p.is_dir() {
        return Err(format!("\"{path}\" is not a folder."));
    }
    // Avoid overlapping roots: a folder inside an existing root would be scanned twice.
    let existing = state.library.folders().map_err(err)?;
    if let Some(parent) = existing.iter().find(|f| p.starts_with(&f.path)) {
        return Err(format!("\"{path}\" is already part of the library (inside \"{}\").", parent.path));
    }
    state.library.add_folder(&path).map_err(err)?;
    state.library.set_watching(state.settings.get().watch_folders);
    state.library.folders().map_err(err)
}

#[tauri::command]
pub fn remove_library_folder(app: AppHandle, state: State<'_, AppState>, id: i64) -> CmdResult<Vec<Folder>> {
    state.library.remove_folder(id).map_err(err)?;
    state.library.set_watching(state.settings.get().watch_folders);
    let _ = app.emit("library:changed", crate::library::scan::ScanSummary::default());
    state.library.folders().map_err(err)
}

#[tauri::command]
pub fn rescan_library(state: State<'_, AppState>, force: bool) {
    state.library.request_scan(ScanRequest::All { force });
}

#[tauri::command]
pub fn is_scanning(state: State<'_, AppState>) -> bool {
    state.library.is_scanning()
}

#[tauri::command]
pub async fn get_tracks(state: State<'_, AppState>) -> CmdResult<Vec<Track>> {
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || lib.tracks())
        .await
        .map_err(err)?
        .map_err(err)
}

/// Replace the queue with library tracks (in the given order) and start at `start`.
#[tauri::command]
pub fn play_tracks(app: AppHandle, state: State<'_, AppState>, ids: Vec<i64>, start: usize) -> CmdResult<()> {
    let tracks = state.library.tracks_by_ids(&ids).map_err(err)?;
    if tracks.is_empty() {
        return Err("Those tracks are no longer in the library.".into());
    }
    let item = state.engine.queue.lock().replace(tracks, start);
    if let Some(item) = item {
        state.engine.send(Command::PlayItem { uid: item.uid, start: 0.0, paused: false });
    }
    emit_queue(&app, &state);
    Ok(())
}

/// Add library tracks to the queue: after the current track (`next`) or at the end.
#[tauri::command]
pub fn enqueue_tracks(app: AppHandle, state: State<'_, AppState>, ids: Vec<i64>, next: bool) -> CmdResult<usize> {
    let tracks = state.library.tracks_by_ids(&ids).map_err(err)?;
    let n = tracks.len();
    let start_now = {
        let mut q = state.engine.queue.lock();
        let was_empty = q.current().is_none();
        let items = if next { q.insert_next(tracks) } else { q.append(tracks) };
        if was_empty {
            items.first().map(|i| i.uid)
        } else {
            None
        }
    };
    match start_now {
        Some(uid) => state.engine.send(Command::PlayItem { uid, start: 0.0, paused: false }),
        None => state.engine.send(Command::QueueChanged),
    }
    emit_queue(&app, &state);
    Ok(n)
}

// ---- output -----------------------------------------------------------------------------------

#[tauri::command]
pub async fn list_devices() -> CmdResult<Vec<DeviceInfo>> {
    tauri::async_runtime::spawn_blocking(output::list_output_devices)
        .await
        .map_err(err)?
        .map_err(err)
}

#[tauri::command]
pub fn set_output(app: AppHandle, state: State<'_, AppState>, mode: OutputMode, device_id: Option<String>) -> Settings {
    state.engine.send(Command::SetOutput { mode, device_id: device_id.clone() });
    let s = state.settings.update(|s| {
        s.output_mode = mode;
        s.device_id = device_id;
    });
    let _ = app.emit("settings:changed", &s);
    s
}

// ---- queue ------------------------------------------------------------------------------------

#[tauri::command]
pub fn get_queue(state: State<'_, AppState>) -> QueueSnapshot {
    state.engine.queue.lock().snapshot()
}

#[tauri::command]
pub fn play_queue_item(state: State<'_, AppState>, uid: u64) {
    state.engine.send(Command::PlayItem { uid, start: 0.0, paused: false });
}

#[tauri::command]
pub fn remove_from_queue(app: AppHandle, state: State<'_, AppState>, uids: Vec<u64>) {
    state.engine.queue.lock().remove(&uids);
    state.engine.send(Command::QueueChanged);
    emit_queue(&app, &state);
}

#[tauri::command]
pub fn move_queue_item(app: AppHandle, state: State<'_, AppState>, from: usize, to: usize) {
    state.engine.queue.lock().move_item(from, to);
    state.engine.send(Command::QueueChanged);
    emit_queue(&app, &state);
}

#[tauri::command]
pub fn clear_queue(app: AppHandle, state: State<'_, AppState>) {
    state.engine.queue.lock().clear();
    state.engine.send(Command::QueueChanged);
    emit_queue(&app, &state);
}

#[tauri::command]
pub fn set_shuffle(app: AppHandle, state: State<'_, AppState>, shuffle: bool) {
    state.engine.queue.lock().set_shuffle(shuffle);
    state.engine.send(Command::QueueChanged);
    emit_queue(&app, &state);
    #[cfg(target_os = "android")]
    {
        let repeat = state.engine.queue.lock().repeat;
        crate::smtc::push_modes(shuffle, repeat);
    }
}

#[tauri::command]
pub fn set_repeat(app: AppHandle, state: State<'_, AppState>, repeat: RepeatMode) {
    state.engine.queue.lock().repeat = repeat;
    state.engine.send(Command::QueueChanged);
    emit_queue(&app, &state);
    #[cfg(target_os = "android")]
    {
        let shuffle = state.engine.queue.lock().shuffle;
        crate::smtc::push_modes(shuffle, repeat);
    }
}

// ---- settings ---------------------------------------------------------------------------------

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.get()
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    pub theme: Option<String>,
    pub close_to_tray: Option<bool>,
    pub watch_folders: Option<bool>,
    pub island: Option<bool>,
    pub island_options: Option<crate::settings::IslandOptions>,
    pub hotkeys: Option<crate::settings::HotkeySettings>,
    pub phone_sync: Option<crate::settings::PhoneSyncSettings>,
    pub pc_sync: Option<crate::settings::PcSyncSettings>,
    pub replay_gain: Option<ReplayGainMode>,
    pub replay_gain_preamp: Option<f64>,
    pub crossfade: Option<f64>,
    pub appearance: Option<crate::settings::Appearance>,
}

#[tauri::command]
pub fn update_settings(app: AppHandle, state: State<'_, AppState>, patch: SettingsPatch) -> Settings {
    let rg_changed = patch.replay_gain.is_some() || patch.replay_gain_preamp.is_some();
    let crossfade_changed = patch.crossfade.is_some();
    let appearance = patch.appearance.map(|a| {
        let mut a = a.normalized();
        if a.background.as_ref().is_some_and(|b| !media_exists(&state, &b.media_id, false)) {
            a.background = None;
        }
        a
    });
    let s = state.settings.update(|s| {
        if let Some(v) = patch.theme {
            s.theme = v;
        }
        if let Some(v) = patch.close_to_tray {
            s.close_to_tray = v;
        }
        if let Some(v) = patch.watch_folders {
            s.watch_folders = v;
        }
        if let Some(v) = patch.island {
            s.island = v;
        }
        if let Some(v) = patch.island_options {
            s.island_options = v.normalized();
        }
        if let Some(v) = patch.hotkeys.clone() {
            s.hotkeys = v.normalized();
        }
        if let Some(v) = patch.phone_sync.clone() {
            // The key isn't changed from the page (only by New link).
            s.phone_sync = crate::settings::PhoneSyncSettings { key: s.phone_sync.key.clone(), ..v }.normalized();
        }
        if let Some(v) = patch.pc_sync.clone() {
            s.pc_sync = v;
        }
        if let Some(v) = patch.replay_gain {
            s.replay_gain = v;
        }
        if let Some(v) = patch.replay_gain_preamp {
            s.replay_gain_preamp = v.clamp(-15.0, 15.0);
        }
        if let Some(v) = patch.crossfade.filter(|v| v.is_finite()) {
            s.crossfade = v.clamp(0.0, MAX_CROSSFADE);
        }
        if let Some(v) = appearance {
            s.appearance = v;
        }
    });
    if rg_changed {
        state.engine.send(Command::SetReplayGain { mode: s.replay_gain, preamp_db: s.replay_gain_preamp });
    }
    crate::island::set_click_through(s.island_options.click_through);
    if patch.phone_sync.is_some() {
        apply_phone_sync(&app, s.phone_sync.clone());
    }
    if patch.hotkeys.is_some() {
        // Registering waits on the main thread, which runs this command.
        let (app, keys) = (app.clone(), s.hotkeys.clone());
        tauri::async_runtime::spawn_blocking(move || crate::hotkeys::apply(&app, &keys));
    }
    if let Some(on) = patch.island {
        // This command runs on the main thread, and building a window there waits on the main
        // thread itself: on Windows the app freezes. Do it from another thread.
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if on {
                crate::island::open(&app);
            } else {
                crate::island::close(&app);
            }
        });
    }
    if crossfade_changed {
        state.engine.send(Command::SetCrossfade(s.crossfade));
    }
    let _ = app.emit("settings:changed", &s);
    s
}

// ---- playlists --------------------------------------------------------------------------------

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistEntry {
    pub track: Track,
    pub missing: bool,
    /// The imported reference this entry came from, if any (for review and Soulseek search).
    pub ref_key: Option<String>,
    /// One of our YouTube downloads, so a better copy can be looked for on Soulseek.
    pub from_youtube: bool,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDetail {
    pub playlist: Playlist,
    pub entries: Vec<PlaylistEntry>,
}

/// Off the main thread: waiting for the database (say, during a rescan) must not freeze the
/// windows. The island asks for this when its folder button is clicked.
#[tauri::command]
pub async fn get_playlists(state: State<'_, AppState>) -> CmdResult<Vec<Playlist>> {
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || db::playlists(&lib.db.lock()).map_err(err)).await.map_err(err)?
}

#[tauri::command]
pub fn create_playlist(app: AppHandle, state: State<'_, AppState>, name: String, ids: Vec<i64>) -> CmdResult<i64> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Playlist name cannot be empty.".into());
    }
    let paths: Vec<String> = state.library.tracks_by_ids(&ids).map_err(err)?.into_iter().map(|t| t.path).collect();
    let id = {
        let mut conn = state.library.db.lock();
        let id = db::create_playlist(&conn, name).map_err(err)?;
        db::set_playlist_paths(&mut conn, id, &paths).map_err(err)?;
        id
    };
    emit_playlists(&app);
    Ok(id)
}

#[tauri::command]
pub fn rename_playlist(app: AppHandle, state: State<'_, AppState>, id: i64, name: String) -> CmdResult<()> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Playlist name cannot be empty.".into());
    }
    db::rename_playlist(&state.library.db.lock(), id, name).map_err(err)?;
    emit_playlists(&app);
    Ok(())
}

#[tauri::command]
pub fn delete_playlist(app: AppHandle, state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    db::delete_playlist(&state.library.db.lock(), id).map_err(err)?;
    emit_playlists(&app);
    Ok(())
}

#[tauri::command]
pub async fn get_playlist(state: State<'_, AppState>, id: i64) -> CmdResult<PlaylistDetail> {
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || -> CmdResult<PlaylistDetail> {
        let (playlist, items) = {
            let conn = lib.db.lock();
            let p = db::playlists(&conn)
                .map_err(err)?
                .into_iter()
                .find(|p| p.id == id)
                .ok_or_else(|| "Playlist not found.".to_string())?;
            (p, db::playlist_items(&conn, id).map_err(err)?)
        };
        let paths: Vec<String> = items.iter().map(|(p, _)| p.clone()).collect();
        let resolved = lib.resolve_paths(&paths);
        let conn = lib.db.lock();
        let entries = resolved
            .into_iter()
            .zip(items)
            .map(|((mut track, missing), (_, ref_key))| {
                // A song you don't have: show what the source called it, not a file name.
                if missing {
                    if let Some(r) = ref_key
                        .as_deref()
                        .and_then(|k| db::match_ref_json(&conn, k).ok().flatten())
                        .and_then(|j| serde_json::from_str::<interchange::TrackRef>(&j).ok())
                    {
                        track.title = if r.title.is_empty() { track.title } else { r.title };
                        track.artist = r.artists.join(", ");
                        track.album = r.album;
                        track.duration = r.duration_ms.map(|ms| ms as f64 / 1000.0).unwrap_or(0.0);
                    }
                }
                let from_youtube = !missing && crate::sources::youtube::is_download(&track.path);
                PlaylistEntry { track, missing, ref_key, from_youtube }
            })
            .collect();
        Ok(PlaylistDetail { playlist, entries })
    })
    .await
    .map_err(err)?
}

/// Append library tracks to a playlist.
#[tauri::command]
pub fn add_to_playlist(app: AppHandle, state: State<'_, AppState>, id: i64, ids: Vec<i64>) -> CmdResult<usize> {
    let add: Vec<String> = state.library.tracks_by_ids(&ids).map_err(err)?.into_iter().map(|t| t.path).collect();
    let n = add.len();
    {
        let mut conn = state.library.db.lock();
        let mut paths = db::playlist_paths(&conn, id).map_err(err)?;
        paths.extend(add);
        db::set_playlist_paths(&mut conn, id, &paths).map_err(err)?;
    }
    emit_playlists(&app);
    Ok(n)
}

/// Replace a playlist's contents (used for reordering and removing entries).
#[tauri::command]
pub fn set_playlist_paths(app: AppHandle, state: State<'_, AppState>, id: i64, paths: Vec<String>) -> CmdResult<()> {
    db::set_playlist_paths(&mut state.library.db.lock(), id, &paths).map_err(err)?;
    emit_playlists(&app);
    Ok(())
}

/// Import an M3U/M3U8, PLS, XSPF or WPL file. Importing the same file again updates its playlist.
#[tauri::command]
pub async fn import_playlist(app: AppHandle, state: State<'_, AppState>, path: String) -> CmdResult<ImportOutcome> {
    let lib = state.library.clone();
    let res = tauri::async_runtime::spawn_blocking(move || -> CmdResult<ImportOutcome> {
        let file = Path::new(&path);
        let pl = interchange::parse_file(file).map_err(|e| format!("{e:#}"))?;
        let base = file.parent().unwrap_or(Path::new("."));
        interchange::import_into_db(&mut lib.db.lock(), &pl, base).map_err(err)
    })
    .await
    .map_err(err)??;
    emit_playlists(&app);
    Ok(res)
}

/// Export a playlist as XSPF or CSV (by extension) or extended M3U8 (anything else).
#[tauri::command]
pub async fn export_playlist(state: State<'_, AppState>, id: i64, path: String) -> CmdResult<usize> {
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || -> CmdResult<usize> {
        let (name, paths) = {
            let conn = lib.db.lock();
            let name = db::playlists(&conn).map_err(err)?.into_iter().find(|p| p.id == id).map(|p| p.name).unwrap_or_default();
            (name, db::playlist_paths(&conn, id).map_err(err)?)
        };
        let items: Vec<PlaylistItem> = lib
            .resolve_paths(&paths)
            .into_iter()
            .map(|(t, _)| PlaylistItem { track: interchange::track_ref_from_track(&t), added_at: None })
            .collect();
        let n = items.len();
        let pl = interchange::Playlist { name, source: "resonance".into(), source_id: None, items };
        let file = Path::new(&path);
        let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        match ext.as_str() {
            "xspf" => xspf::write_file(file, &pl),
            "csv" => csv::write_file(file, &pl),
            _ => m3u::write_file(file, &pl),
        }
        .map_err(err)?;
        Ok(n)
    })
    .await
    .map_err(err)?
}

/// The review screen for a playlist: imported entries waiting for a decision (with ranked
/// candidates and reasons), entries decided earlier (for undo), and counts of the rest.
#[tauri::command]
pub async fn get_playlist_review(state: State<'_, AppState>, id: i64) -> CmdResult<interchange::PlaylistReview> {
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || interchange::playlist_review(&mut lib.db.lock(), id).map_err(err))
        .await
        .map_err(err)?
}

/// Songs from the library that fit a playlist (library/recommend.rs). Nothing goes online.
#[tauri::command]
pub async fn get_recommendations(state: State<'_, AppState>, id: i64, limit: usize) -> CmdResult<Vec<crate::library::recommend::Recommendation>> {
    use crate::library::recommend::{play_history, recommend};
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || -> CmdResult<_> {
        let (tracks, paths, plays) = {
            let conn = lib.db.lock();
            (db::all_tracks(&conn).map_err(err)?, db::playlist_paths(&conn, id).map_err(err)?, play_history(&conn).map_err(err)?)
        };
        Ok(recommend(&tracks, &paths, &plays, limit.min(50)))
    })
    .await
    .map_err(err)?
}

/// Songs like a playlist's that the user doesn't have, from Deezer (sources/similar.rs). Only
/// when the user clicks "Find more online"; sends the playlist's main artist names.
#[tauri::command]
pub async fn find_similar_online(state: State<'_, AppState>, id: i64, limit: usize) -> CmdResult<Vec<crate::sources::similar::OnlineSuggestion>> {
    let lib = state.library.clone();
    let (members, tracks) = tauri::async_runtime::spawn_blocking(move || -> CmdResult<_> {
        let conn = lib.db.lock();
        let tracks = db::all_tracks(&conn).map_err(err)?;
        let paths: HashSet<String> = db::playlist_paths(&conn, id).map_err(err)?.into_iter().collect();
        let members: Vec<Track> = tracks.iter().filter(|t| paths.contains(&t.path)).cloned().collect();
        Ok((members, tracks))
    })
    .await
    .map_err(err)??;
    crate::sources::similar::find(&members, &tracks, limit.min(40)).await.map_err(err)
}

/// Add a song the user doesn't have to a playlist. It shows as missing there and can be found
/// with the playlist's missing-songs search, like an imported song.
#[tauri::command]
pub async fn add_reference_to_playlist(app: AppHandle, state: State<'_, AppState>, id: i64, reference: interchange::TrackRef) -> CmdResult<String> {
    let lib = state.library.clone();
    let key = tauri::async_runtime::spawn_blocking(move || interchange::append_ref(&mut lib.db.lock(), id, &reference).map_err(err))
        .await
        .map_err(err)??;
    emit_playlists(&app);
    Ok(key)
}

/// Decide for an imported reference: "accept" a file (`path`), "missing", "skip", or "clear" to
/// undo. Applies to every playlist that has the reference; decisions are never asked again.
#[tauri::command]
pub async fn decide_match(app: AppHandle, state: State<'_, AppState>, key: String, decision: String, path: Option<String>) -> CmdResult<usize> {
    let lib = state.library.clone();
    let n = tauri::async_runtime::spawn_blocking(move || {
        interchange::decide(&mut lib.db.lock(), &key, &decision, path.as_deref()).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(err)??;
    emit_playlists(&app);
    Ok(n)
}

/// Write a CSV of a playlist's imported entries that aren't matched to a local file, with the
/// reason and the best candidate. Returns how many rows were written.
#[tauri::command]
pub async fn export_unmatched_report(state: State<'_, AppState>, id: i64, path: String) -> CmdResult<usize> {
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || -> CmdResult<usize> {
        let rows = interchange::rematch_playlist(&mut lib.db.lock(), id).map_err(err)?;
        let n = rows.iter().filter(|(_, _, m)| m.accepted.is_none()).count();
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(crate::library::matcher::unmatched_report(&rows).as_bytes());
        std::fs::write(&path, bytes).map_err(|e| format!("Cannot write {path}: {e}"))?;
        Ok(n)
    })
    .await
    .map_err(err)?
}

/// Save the current queue as a new playlist.
#[tauri::command]
pub fn save_queue_as_playlist(app: AppHandle, state: State<'_, AppState>, name: String) -> CmdResult<i64> {
    let paths: Vec<String> = state.engine.queue.lock().snapshot().items.into_iter().map(|i| i.track.path).collect();
    let id = {
        let mut conn = state.library.db.lock();
        let id = db::create_playlist(&conn, name.trim()).map_err(err)?;
        db::set_playlist_paths(&mut conn, id, &paths).map_err(err)?;
        id
    };
    emit_playlists(&app);
    Ok(id)
}

// ---- equalizer --------------------------------------------------------------------------------

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoEqImport {
    pub eq: EqSettings,
    pub name: String,
    pub warnings: Vec<String>,
}

fn presets_file(app: &AppHandle) -> CmdResult<std::path::PathBuf> {
    use tauri::Manager;
    Ok(app.path().app_config_dir().map_err(err)?.join("eq_presets.json"))
}

pub(crate) fn read_presets(app: &AppHandle) -> CmdResult<Vec<EqPreset>> {
    let f = presets_file(app)?;
    Ok(std::fs::read(&f).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default())
}

pub(crate) fn write_presets(app: &AppHandle, presets: &[EqPreset]) -> CmdResult<()> {
    let f = presets_file(app)?;
    let tmp = f.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(presets).map_err(err)?).map_err(err)?;
    std::fs::rename(&tmp, &f).map_err(err)
}

/// Apply EQ settings live and persist them.
#[tauri::command]
pub fn set_eq(state: State<'_, AppState>, eq: EqSettings) -> EqSettings {
    let eq = eq.normalized();
    state.engine.set_eq(eq.clone());
    state.settings.update(|s| s.eq = eq.clone());
    eq
}

#[tauri::command]
pub fn get_eq_presets(app: AppHandle) -> CmdResult<Vec<EqPreset>> {
    read_presets(&app)
}

#[tauri::command]
pub fn save_eq_preset(app: AppHandle, name: String, eq: EqSettings) -> CmdResult<Vec<EqPreset>> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("Preset name cannot be empty.".into());
    }
    let mut presets = read_presets(&app)?;
    let mut eq = eq.normalized();
    eq.preset_name = Some(name.clone());
    match presets.iter_mut().find(|p| p.name.eq_ignore_ascii_case(&name)) {
        Some(p) => p.eq = eq,
        None => presets.push(EqPreset { name, eq }),
    }
    presets.sort_by_key(|p| p.name.to_lowercase());
    write_presets(&app, &presets)?;
    Ok(presets)
}

#[tauri::command]
pub fn delete_eq_preset(app: AppHandle, name: String) -> CmdResult<Vec<EqPreset>> {
    let mut presets = read_presets(&app)?;
    presets.retain(|p| p.name != name);
    write_presets(&app, &presets)?;
    Ok(presets)
}

/// Parse an AutoEQ ParametricEQ.txt (Equalizer APO format). Does not apply it.
#[tauri::command]
pub fn import_autoeq(path: String) -> CmdResult<AutoEqImport> {
    let p = Path::new(&path);
    let text = std::fs::read_to_string(p).map_err(|e| format!("Cannot read {path}: {e}"))?;
    let (mut eq, warnings) = crate::audio::eq::parse_autoeq(&text)?;
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    // "Sennheiser HD 600 ParametricEQ" -> "Sennheiser HD 600"
    let name = stem.replace("ParametricEQ", "").replace("Parametric EQ", "").trim().trim_end_matches(['-', '_']).trim().to_string();
    let name = if name.is_empty() { "AutoEQ".to_string() } else { name };
    eq.preset_name = Some(name.clone());
    Ok(AutoEqImport { eq, name, warnings })
}

/// Brings the main window up (from the island).
#[tauri::command]
pub fn show_main_window(app: AppHandle) {
    crate::show_main(&app);
}

/// Whether the main window is minimised or in the tray (the island may show only then).
#[tauri::command]
pub fn island_main_away(app: AppHandle) -> bool {
    crate::island::main_away(&app)
}

/// Moves and resizes the island in one step (physical pixels).
#[tauri::command]
pub fn island_set_bounds(app: AppHandle, x: i32, y: i32, w: u32, h: u32) {
    crate::island::set_bounds(&app, x, y, w, h);
}

/// Global shortcuts that couldn't be set up (taken by another app, or not valid).
#[tauri::command]
pub fn get_hotkey_problems() -> Vec<crate::hotkeys::Problem> {
    crate::hotkeys::problems()
}

/// Turns the global shortcuts off while Settings records a new one (Windows would otherwise act
/// on the keys instead of passing them to the page), and back on after.
#[tauri::command]
pub fn pause_hotkeys(app: AppHandle, state: State<'_, AppState>, paused: bool) {
    let keys = state.settings.get().hotkeys;
    // Registering waits on the main thread, which runs this command.
    tauri::async_runtime::spawn_blocking(move || {
        if paused {
            crate::hotkeys::suspend(&app);
        } else {
            crate::hotkeys::apply(&app, &keys);
        }
    });
}

/// Starts or stops the phone sync server off the main thread, then tells the page how it went.
fn apply_phone_sync(app: &AppHandle, sync: crate::settings::PhoneSyncSettings) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let status = crate::phone::apply(&app, &sync);
        let _ = app.emit("phone:status", status);
    });
}

/// Phone sync: whether it's running, the link and its QR code.
#[tauri::command]
pub fn get_phone_sync() -> crate::phone::PhoneStatus {
    crate::phone::status()
}

/// A new secret link for phone sync; the old one stops working.
#[tauri::command]
pub fn new_phone_link(app: AppHandle, state: State<'_, AppState>) -> Settings {
    let s = state.settings.update(|s| s.phone_sync.key = crate::settings::new_key());
    apply_phone_sync(&app, s.phone_sync.clone());
    let _ = app.emit("settings:changed", &s);
    s
}

/// What the PC behind this link offers, for picking playlists.
#[tauri::command]
pub async fn pc_sync_offer(state: State<'_, AppState>, link: String) -> CmdResult<undertone_core::pc_sync::Offer> {
    let link = undertone_core::pc_sync::Link::parse(&link)?;
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || undertone_core::pc_sync::offer(&lib, link)).await.map_err(err)?
}

/// Syncs with the PC in the background; progress arrives as `pcsync:status`.
#[tauri::command]
pub fn pc_sync_start(app: AppHandle) -> CmdResult<()> {
    crate::pc_sync::start(&app)
}

#[tauri::command]
pub fn pc_sync_cancel() {
    crate::pc_sync::cancel();
}

#[tauri::command]
pub fn pc_sync_status() -> undertone_core::pc_sync::Status {
    crate::pc_sync::status()
}

/// Returns and clears a PC sync link received from an `undertone://sync` QR scan.
#[tauri::command]
pub fn pc_sync_take_pending_link() -> Option<String> {
    crate::pc_sync::take_pending_link()
}

/// Speed and reverb. Applied at once and kept for next time.
#[tauri::command]
pub fn set_effects(app: AppHandle, state: State<'_, AppState>, effects: crate::settings::EffectSettings) -> Settings {
    let effects = effects.normalized();
    state.engine.set_effects(effects.speed, effects.reverb);
    let s = state.settings.update(|s| s.effects = effects);
    let _ = app.emit("settings:changed", &s);
    s
}

/// Where the pill is inside the island window (physical pixels); clicks elsewhere go through.
#[tauri::command]
pub fn island_set_pill(x: i32, y: i32, w: i32, h: i32) {
    crate::island::set_pill([x, y, w, h]);
}

/// The backend has finished starting. The windows can load before it has (slower on a busy PC),
/// and every other command needs what it sets up.
#[tauri::command]
pub fn app_ready(app: AppHandle) -> bool {
    use tauri::Manager;
    app.try_state::<crate::AppState>().is_some()
}

/// The island's options or playlist panel is open: it takes clicks without Alt held.
#[tauri::command]
pub fn island_set_panel(open: bool) {
    crate::island::set_panel(open);
}

/// Open an https:// link (e.g. the donate page) in the default browser.
#[tauri::command]
pub async fn open_url(_app: AppHandle, url: String) -> CmdResult<()> {
    let ok = url.starts_with("https://") && !url.chars().any(|c| c.is_whitespace() || c == '"' || c.is_control());
    if !ok {
        return Err("Only https:// links can be opened.".into());
    }
    #[cfg(mobile)]
    {
        use tauri_plugin_opener::OpenerExt;
        _app.opener().open_url(&url, None::<&str>).map_err(err)?;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", &url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Cannot open {url}: {e}"))?;
    }
    Ok(())
}

// ---- customization ----------------------------------------------------------------------------

#[tauri::command]
pub fn update_playlist(app: AppHandle, state: State<'_, AppState>, id: i64, name: String, description: String) -> CmdResult<()> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Playlist name cannot be empty.".into());
    }
    db::update_playlist(&state.library.db.lock(), id, name, description.trim()).map_err(err)?;
    emit_playlists(&app);
    Ok(())
}

#[tauri::command]
pub fn set_playlist_pinned(app: AppHandle, state: State<'_, AppState>, id: i64, pinned: bool) -> CmdResult<()> {
    db::set_playlist_pinned(&state.library.db.lock(), id, pinned).map_err(err)?;
    emit_playlists(&app);
    Ok(())
}

/// Hide a playlist from the sidebar, or show it again. It stays on the Playlists page.
#[tauri::command]
pub fn set_playlist_hidden(app: AppHandle, state: State<'_, AppState>, id: i64, hidden: bool) -> CmdResult<()> {
    db::set_playlist_hidden(&state.library.db.lock(), id, hidden).map_err(err)?;
    emit_playlists(&app);
    Ok(())
}

/// `ids`: the playlists in the order the sidebar should show them.
#[tauri::command]
pub fn reorder_playlists(app: AppHandle, state: State<'_, AppState>, ids: Vec<i64>) -> CmdResult<()> {
    db::set_playlist_order(&mut state.library.db.lock(), &ids).map_err(err)?;
    emit_playlists(&app);
    Ok(())
}

fn emit_media(app: &AppHandle) {
    let _ = app.emit("media:changed", ());
}

/// Whether `id` is a stored media file (with `animated`, a GIF or video rather than a photo).
fn media_exists(state: &AppState, id: &str, animated: bool) -> bool {
    let row = db::media_by_id(&state.library.db.lock(), id).ok().flatten();
    row.is_some_and(|m| !animated || m.kind.animated()) && state.library.media.file(id).is_some()
}

/// What `stage_media` made of a file.
#[derive(serde::Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Staged {
    /// A still picture for a cover, stored in the artwork cache like any other cover.
    Cover { cover_id: String },
    /// A still picture for a background, stored and ready to use.
    Ready { media: Media },
    /// A GIF or video copied into the app, waiting for `commit_media` with its size, length and
    /// poster (the frontend reads those from the file).
    Pending { id: String, kind: MediaKind, mime: String, bytes: u64 },
}

/// Check a photo, GIF or video for `purpose` and copy it into the app's cache (the original file
/// isn't needed afterwards). Refusals come back as plain messages.
#[tauri::command]
pub async fn stage_media(app: AppHandle, state: State<'_, AppState>, path: String, purpose: Purpose) -> CmdResult<Staged> {
    let lib = state.library.clone();
    let staged = tauri::async_runtime::spawn_blocking(move || -> CmdResult<Staged> {
        let checked = media_files::read_checked(Path::new(&path), purpose)?;
        let unreadable = || "That picture can't be read.".to_string();
        if checked.format.kind() != MediaKind::Image {
            let id = lib.media.put(&checked.data, checked.format.ext()).map_err(err)?;
            return Ok(Staged::Pending {
                id,
                kind: checked.format.kind(),
                mime: checked.format.mime().into(),
                bytes: checked.data.len() as u64,
            });
        }
        if purpose == Purpose::Cover {
            return lib.covers.store(&checked.data).map(|cover_id| Staged::Cover { cover_id }).ok_or_else(unreadable);
        }
        let (data, format, width, height) = media_files::fit_still_image(checked.data, checked.format)?;
        let poster_id = lib.covers.store(&data).ok_or_else(unreadable)?;
        let id = lib.media.put(&data, format.ext()).map_err(err)?;
        let media = Media {
            id,
            kind: MediaKind::Image,
            mime: format.mime().into(),
            width,
            height,
            duration_ms: None,
            bytes: data.len() as u64,
            poster_id: Some(poster_id),
        };
        db::put_media(&lib.db.lock(), &media).map_err(err)?;
        Ok(Staged::Ready { media })
    })
    .await
    .map_err(err)??;
    if matches!(staged, Staged::Ready { .. }) {
        emit_media(&app);
    }
    Ok(staged)
}

/// Finish importing a GIF or video from `stage_media`: `width`, `height` and `duration_ms` were
/// read from the file by the frontend, `poster` is its first frame (base64 JPEG or PNG).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn commit_media(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    purpose: Purpose,
    width: u32,
    height: u32,
    duration_ms: Option<u64>,
    poster: String,
) -> CmdResult<Media> {
    use base64::Engine as _;
    let lib = state.library.clone();
    let media = tauri::async_runtime::spawn_blocking(move || -> CmdResult<Media> {
        let gone = || "That file is no longer available. Choose it again.".to_string();
        let (path, mime) = lib.media.file(&id).ok_or_else(gone)?;
        let format = match mime {
            "video/mp4" => media_files::Format::Mp4,
            "video/webm" => media_files::Format::WebM,
            "image/gif" => media_files::Format::Gif { animated: true },
            "image/webp" => media_files::Format::Webp { animated: true },
            _ => return Err(gone()),
        };
        let bytes = std::fs::metadata(&path).map_err(|_| gone())?.len();
        media_files::check_size(format, purpose, bytes)?;
        if format.kind() == MediaKind::Video {
            media_files::check_video(purpose, width, height, duration_ms.unwrap_or(0))?;
        }
        let frame = base64::engine::general_purpose::STANDARD
            .decode(poster.trim_start_matches("data:image/jpeg;base64,").trim_start_matches("data:image/png;base64,"))
            .map_err(err)?;
        let poster_id = lib.covers.store(&frame).ok_or_else(|| "Couldn't make a still frame of that file.".to_string())?;
        let media = Media {
            id,
            kind: format.kind(),
            mime: mime.into(),
            width,
            height,
            duration_ms: duration_ms.filter(|_| format.kind() == MediaKind::Video),
            bytes,
            poster_id: Some(poster_id),
        };
        db::put_media(&lib.db.lock(), &media).map_err(err)?;
        Ok(media)
    })
    .await
    .map_err(err)??;
    emit_media(&app);
    Ok(media)
}

/// Drop a staged file that the frontend refused (too long, too large…). Files already in use stay.
#[tauri::command]
pub fn discard_media(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    if db::media_by_id(&state.library.db.lock(), &id).map_err(err)?.is_none() {
        state.library.media.remove(&id);
    }
    Ok(())
}

/// Lyrics for a song, from a `.lrc` file next to it or its tags (never from the network).
/// `None` when it has none.
#[tauri::command]
pub async fn get_lyrics(state: State<'_, AppState>, path: String) -> CmdResult<Option<crate::library::lyrics::Lyrics>> {
    let library = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let p = Path::new(&path);
        if !is_audio_file(p) {
            return None;
        }
        let saved = db::saved_lyrics(&library.db.lock(), &path).ok().flatten();
        crate::library::lyrics::read(p, saved)
    })
    .await
    .map_err(err)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsSearch {
    pub lyrics: Option<crate::library::lyrics::Lyrics>,
    /// Why there are none, in plain words.
    pub message: Option<String>,
}

/// Looks the song's lyrics up on LRCLIB (only when the user asks) and keeps what's found in the
/// database. The music file is never changed.
#[tauri::command]
pub async fn search_lyrics(state: State<'_, AppState>, path: String) -> CmdResult<LyricsSearch> {
    use crate::sources::lyrics_search::{find, Found};
    let track = {
        let conn = state.library.db.lock();
        db::track_by_path(&conn, &path).map_err(err)?
    };
    let track = match track {
        Some(t) => t,
        None => {
            // A file played from outside the library: its tags are enough to search with.
            let p = Path::new(&path);
            if !is_audio_file(p) {
                return Err("That isn't a song.".into());
            }
            crate::library::tags::read_track(p, false).map_err(|_| "Couldn't read this song's tags.")?.0
        }
    };
    let no = |m: &str| Ok(LyricsSearch { lyrics: None, message: Some(m.to_string()) });
    match find(&track).await.map_err(err)? {
        Found::Lyrics(text) => match crate::library::lyrics::from_text(&text, "lrclib") {
            Some(lyrics) => {
                db::save_lyrics(&state.library.db.lock(), &path, &text, "lrclib").map_err(err)?;
                Ok(LyricsSearch { lyrics: Some(lyrics), message: None })
            }
            None => no("No lyrics found for this song."),
        },
        Found::Instrumental => no("LRCLIB lists this song as instrumental."),
        Found::Nothing => no("No lyrics found for this song."),
    }
}

/// Forgets lyrics found online for a song (when they're wrong).
#[tauri::command]
pub fn remove_found_lyrics(state: State<'_, AppState>, path: String) -> CmdResult<()> {
    db::delete_saved_lyrics(&state.library.db.lock(), &path).map_err(err)
}

/// Listening stats for plays started in `from..to` (unix seconds).
#[tauri::command]
pub async fn get_stats(state: State<'_, AppState>, from: i64, to: i64, tz_offset_min: i64) -> CmdResult<crate::library::stats::Stats> {
    let library = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::library::stats::stats(&library.db.lock(), from, to, tz_offset_min.clamp(-14 * 60, 14 * 60), 10)
    })
    .await
    .map_err(err)?
    .map_err(err)
}

#[tauri::command]
pub fn clear_play_history(state: State<'_, AppState>) -> CmdResult<()> {
    state.library.db.lock().execute("DELETE FROM plays", []).map_err(err)?;
    Ok(())
}

#[tauri::command]
pub fn get_sleep_timer(state: State<'_, AppState>) -> crate::sleep::SleepStatus {
    state.sleep.status()
}

/// `minutes` pauses after that long; `end_of_song` stops when the playing song ends; neither
/// turns the timer off.
#[tauri::command]
pub fn set_sleep_timer(state: State<'_, AppState>, minutes: Option<u32>, end_of_song: bool) -> crate::sleep::SleepStatus {
    state.sleep.set(minutes, end_of_song)
}

/// Every stored photo, GIF and video, with its kind, size and poster.
#[tauri::command]
pub fn get_media(state: State<'_, AppState>) -> CmdResult<Vec<Media>> {
    db::media(&state.library.db.lock()).map_err(err)
}

/// Set (or with `None`, remove) a playlist's photo. `motion_id` is a GIF or video from
/// `commit_media`; `cover_id` is then its poster.
#[tauri::command]
pub fn set_playlist_cover(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    cover_id: Option<String>,
    motion_id: Option<String>,
) -> CmdResult<()> {
    if let Some(c) = &cover_id {
        if state.library.covers.file(c, false).is_none() {
            return Err("That image is no longer available.".into());
        }
    }
    if motion_id.as_deref().is_some_and(|m| !media_exists(&state, m, true)) {
        return Err("That GIF or video is no longer available.".into());
    }
    db::set_playlist_cover(&state.library.db.lock(), id, cover_id.as_deref(), motion_id.as_deref()).map_err(err)?;
    emit_playlists(&app);
    Ok(())
}

/// Set (or with `None`, remove) the photo, GIF or video behind a playlist's page.
#[tauri::command]
pub fn set_playlist_background(app: AppHandle, state: State<'_, AppState>, id: i64, background: Option<Backdrop>) -> CmdResult<()> {
    let background = match background {
        Some(b) => {
            let b = b.normalized().ok_or_else(|| "That background is no longer available.".to_string())?;
            if !media_exists(&state, &b.media_id, false) {
                return Err("That background is no longer available.".into());
            }
            Some(b)
        }
        None => None,
    };
    db::set_playlist_background(&state.library.db.lock(), id, background.as_ref()).map_err(err)?;
    emit_playlists(&app);
    Ok(())
}

/// Hide or restore artwork for tracks (in the app only; music files are untouched).
#[tauri::command]
pub fn set_tracks_cover_hidden(app: AppHandle, state: State<'_, AppState>, ids: Vec<i64>, hidden: bool) -> CmdResult<()> {
    db::set_cover_hidden(&mut state.library.db.lock(), &ids, hidden).map_err(err)?;
    let _ = app.emit("library:changed", crate::library::scan::ScanSummary::default());
    emit_playlists(&app);
    Ok(())
}

// ---- backup -----------------------------------------------------------------------------------

/// Write settings, EQ presets, library folders, playlists and artwork choices to `path`.
/// `ui` holds frontend preferences to carry along.
#[tauri::command]
pub async fn export_backup(app: AppHandle, state: State<'_, AppState>, path: String, ui: serde_json::Value) -> CmdResult<crate::backup::ExportSummary> {
    let lib = state.library.clone();
    let settings = state.settings.get();
    let presets = read_presets(&app)?;
    tauri::async_runtime::spawn_blocking(move || crate::backup::export(&lib, settings, presets, ui, Path::new(&path)))
        .await
        .map_err(err)?
}

/// Restore a backup made by `export_backup`, merging it into this PC's library.
#[tauri::command]
pub async fn import_backup(app: AppHandle, state: State<'_, AppState>, path: String) -> CmdResult<crate::backup::RestoreSummary> {
    let lib = state.library.clone();
    let restored = tauri::async_runtime::spawn_blocking(move || -> CmdResult<crate::backup::Restored> {
        let b = crate::backup::read(Path::new(&path))?;
        let adder = lib.clone();
        crate::backup::restore(&lib, b, |f| adder.add_folder(f).map(|_| ()).map_err(err))
    })
    .await
    .map_err(err)??;

    // EQ presets: the backup's version wins on name clashes.
    let mut presets = read_presets(&app)?;
    for p in restored.eq_presets {
        presets.retain(|e| !e.name.eq_ignore_ascii_case(&p.name));
        presets.push(p);
    }
    presets.sort_by_key(|p| p.name.to_lowercase());
    write_presets(&app, &presets)?;

    // Settings, except the audio device and output mode (those belong to this PC's hardware).
    let mut summary = restored.summary;
    let from = summary.settings.clone();
    let s = state.settings.update(|s| {
        s.volume = from.volume.clamp(0.0, 1.0);
        s.replay_gain = from.replay_gain;
        s.replay_gain_preamp = from.replay_gain_preamp;
        s.crossfade = from.crossfade.clamp(0.0, MAX_CROSSFADE);
        s.theme = from.theme.clone();
        s.close_to_tray = from.close_to_tray;
        s.watch_folders = from.watch_folders;
        s.eq = from.eq.clone().normalized();
        s.appearance = from.appearance.clone().normalized();
    });
    state.engine.set_volume(s.volume);
    state.engine.set_eq(s.eq.clone());
    state.engine.send(Command::SetReplayGain { mode: s.replay_gain, preamp_db: s.replay_gain_preamp });
    state.engine.send(Command::SetCrossfade(s.crossfade));
    state.library.set_watching(s.watch_folders);
    let _ = app.emit("settings:changed", &s);
    let _ = app.emit("library:changed", crate::library::scan::ScanSummary::default());
    emit_playlists(&app);
    summary.settings = s;
    Ok(summary)
}

/// Give tracks custom artwork (a cover id from `stage_media`, or a GIF/video's poster with the
/// GIF/video as `motion_id`), or with `None` go back to the artwork from their files. Stored in the
/// app only; music files are untouched.
#[tauri::command]
pub fn set_tracks_cover(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<i64>,
    cover_id: Option<String>,
    motion_id: Option<String>,
) -> CmdResult<()> {
    if let Some(c) = &cover_id {
        if state.library.covers.file(c, false).is_none() {
            return Err("That image is no longer available.".into());
        }
    }
    if motion_id.as_deref().is_some_and(|m| !media_exists(&state, m, true)) {
        return Err("That GIF or video is no longer available.".into());
    }
    db::set_custom_cover(&mut state.library.db.lock(), &ids, cover_id.as_deref(), motion_id.as_deref()).map_err(err)?;
    let _ = app.emit("library:changed", crate::library::scan::ScanSummary::default());
    emit_playlists(&app);
    Ok(())
}

// ---- delete from disk -------------------------------------------------------------------------

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteFailure {
    pub title: String,
    pub reason: String,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteOutcome {
    pub deleted: usize,
    pub failed: Vec<DeleteFailure>,
}

/// If the playing song is one of `paths`, moves on to the next song that isn't (or stops) and
/// waits for the engine to let go of the file.
fn step_off(state: &AppState, paths: &HashSet<String>) {
    use crate::audio::types::PlayState;
    let (cur, replacement) = {
        let q = state.engine.queue.lock();
        let Some(cur) = q.current().filter(|i| paths.contains(&i.track.path)).map(|i| i.uid) else { return };
        let mut seen = HashSet::from([cur]);
        let mut next = q.next_after(Some(cur), false);
        while let Some(item) = next.take() {
            if !paths.contains(&item.track.path) {
                next = Some(item);
                break;
            }
            if !seen.insert(item.uid) {
                break;
            }
            next = q.next_after(Some(item.uid), false);
        }
        (cur, next.map(|i| i.uid).filter(|u| !seen.contains(u)))
    };
    let status = state.engine.status();
    if status.current_uid != Some(cur) || status.state == PlayState::Stopped {
        return;
    }
    match replacement {
        Some(uid) => state.engine.send(Command::PlayItem { uid, start: 0.0, paused: status.state != PlayState::Playing }),
        None => state.engine.send(Command::Stop),
    }
    let until = std::time::Instant::now() + std::time::Duration::from_millis(1500);
    while std::time::Instant::now() < until {
        let s = state.engine.status();
        if s.current_uid != Some(cur) || s.state == PlayState::Stopped {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Deletes library songs from disk: each file goes to the Recycle Bin (never deleted for good) and
/// is listed in Settings → Recently deleted to put back. The songs leave the library and the
/// queue; playlists keep them by path (shown as missing), so they reconnect after a restore.
#[tauri::command]
pub async fn delete_tracks_from_disk(app: AppHandle, state: State<'_, AppState>, ids: Vec<i64>) -> CmdResult<DeleteOutcome> {
    use tauri::Manager;
    let tracks = state.library.tracks_by_ids(&ids).map_err(err)?;
    let worker = app.clone();
    let (deleted, failed) = tauri::async_runtime::spawn_blocking(move || {
        let state = worker.state::<AppState>();
        #[cfg(target_os = "android")]
        {
            if tracks.is_empty() {
                return (HashSet::new(), Vec::new());
            }
            let paths: Vec<String> = tracks.iter().map(|t| t.path.clone()).collect();
            step_off(&state, &paths.iter().cloned().collect());
            return match crate::android_library::trash_audio_files(&paths) {
                Ok(true) => {
                    let del_ids: Vec<i64> = tracks.iter().map(|t| t.id).collect();
                    let mut conn = state.library.db.lock();
                    if let Err(e) = db::delete_tracks(&mut conn, &del_ids) {
                        log::error!("removing trashed tracks from db failed: {e}");
                    }
                    (paths.into_iter().collect(), Vec::new())
                }
                Ok(false) => (HashSet::new(), Vec::new()),
                Err(reason) => (HashSet::new(), vec![DeleteFailure { title: tracks[0].title.clone(), reason }]),
            };
        }
        #[cfg(not(target_os = "android"))]
        {
            let mut failed = Vec::new();
            // Only songs that can go to the Recycle Bin; the rest are reported and left alone.
            let mut ok = Vec::new();
            for t in tracks {
                let checked = std::fs::metadata(&t.path)
                    .map_err(|_| "The file can no longer be found.".to_string())
                    .and_then(|m| recycle::check_can_recycle(Path::new(&t.path), m.len()));
                match checked {
                    Ok(()) => ok.push(t),
                    Err(reason) => failed.push(DeleteFailure { title: t.title, reason }),
                }
            }
            step_off(&state, &ok.iter().map(|t| t.path.clone()).collect());
            let mut deleted = HashSet::new();
            for t in ok {
                match recycle::send_to_bin(Path::new(&t.path)) {
                    Ok(was_readonly) => {
                        let mut conn = state.library.db.lock();
                        let recorded = db::add_deleted(&conn, &t, was_readonly, db::now()).and_then(|_| db::delete_tracks(&mut conn, &[t.id]));
                        if let Err(e) = recorded {
                            log::error!("recording the deletion of {} failed: {e}", t.path);
                        }
                        deleted.insert(t.path);
                    }
                    Err(reason) => failed.push(DeleteFailure { title: t.title, reason }),
                }
            }
            (deleted, failed)
        }
    })
    .await
    .map_err(err)?;
    if !deleted.is_empty() {
        {
            let mut q = state.engine.queue.lock();
            let uids: Vec<u64> = q.snapshot().items.iter().filter(|i| deleted.contains(&i.track.path)).map(|i| i.uid).collect();
            if q.current_uid().is_some_and(|u| uids.contains(&u)) {
                q.set_current(None);
            }
            q.remove(&uids);
        }
        state.engine.send(Command::QueueChanged);
        emit_queue(&app, &state);
        let _ = app.emit("library:changed", crate::library::scan::ScanSummary::default());
        emit_playlists(&app);
        let _ = app.emit("deleted:changed", ());
    }
    Ok(DeleteOutcome { deleted: deleted.len(), failed })
}

/// Songs deleted from disk by the app, newest first, with whether each is still in the Recycle Bin.
#[tauri::command]
pub async fn get_deleted_tracks(state: State<'_, AppState>) -> CmdResult<Vec<db::DeletedTrack>> {
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut rows = db::deleted_tracks(&lib.db.lock()).map_err(err)?;
        let keys: Vec<_> = rows.iter().map(|d| (std::path::PathBuf::from(&d.path), d.deleted_at)).collect();
        for (d, present) in rows.iter_mut().zip(recycle::in_bin(&keys)) {
            d.in_bin = present;
        }
        Ok(rows)
    })
    .await
    .map_err(err)?
}

/// Puts deleted songs back where they were and rescans them. Returns how many came back; when
/// none did, the first problem is the error.
#[tauri::command]
pub async fn restore_deleted_tracks(app: AppHandle, state: State<'_, AppState>, ids: Vec<i64>) -> CmdResult<usize> {
    let lib = state.library.clone();
    let (restored, first_err) = tauri::async_runtime::spawn_blocking(move || {
        let rows = db::deleted_tracks(&lib.db.lock()).map_err(err)?;
        let folders = lib.folders().map_err(err)?;
        let (mut restored, mut first_err) = (0, None);
        for d in rows.into_iter().filter(|d| ids.contains(&d.id)) {
            let path = Path::new(&d.path);
            match recycle::restore(path, d.deleted_at, d.was_readonly) {
                Ok(()) => {
                    restored += 1;
                    let _ = db::remove_deleted(&lib.db.lock(), &[d.id]);
                    if let Some(f) = folders.iter().find(|f| path.starts_with(&f.path)) {
                        lib.request_scan(ScanRequest::Folder(f.id));
                    }
                }
                Err(e) => {
                    first_err.get_or_insert(e);
                }
            }
        }
        Ok::<_, String>((restored, first_err))
    })
    .await
    .map_err(err)??;
    let _ = app.emit("deleted:changed", ());
    emit_playlists(&app);
    match first_err {
        Some(e) if restored == 0 => Err(e),
        _ => Ok(restored),
    }
}

/// Takes songs off the Recently deleted list (they stay in the Recycle Bin until it's emptied).
#[tauri::command]
pub fn forget_deleted_tracks(app: AppHandle, state: State<'_, AppState>, ids: Vec<i64>) -> CmdResult<()> {
    db::remove_deleted(&state.library.db.lock(), &ids).map_err(err)?;
    let _ = app.emit("deleted:changed", ());
    Ok(())
}

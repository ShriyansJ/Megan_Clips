//! Everything the interface can ask for. All commands run off the main thread.
use crate::ai::{clip, model, model::ModelState};
use crate::db::{self, now_ms, Clip, Folder, Settings};
use crate::state::{lock, Core, ScanState};
use crate::{account, games, identity, library, media, queue, recorder, tray, updates};
use anyhow::{anyhow, Context};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{Emitter, State};
use tauri_plugin_opener::OpenerExt;

type Ctx<'a> = State<'a, Arc<Core>>;
type Reply<T = ()> = Result<T, Failure>;

/// Errors reach the interface as a readable sentence.
pub struct Failure(anyhow::Error);
impl<E: Into<anyhow::Error>> From<E> for Failure {
    fn from(e: E) -> Self {
        Self(e.into())
    }
}
impl Serialize for Failure {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        tracing::warn!("command failed: {:#}", self.0);
        s.serialize_str(&format!("{:#}", self.0))
    }
}

// ---------------------------------------------------------------- account

#[tauri::command(async)]
pub fn account_state(core: Ctx) -> Reply<account::AccountState> {
    Ok(account::state(&core)?)
}

/// Returns the recovery code, to show once.
#[tauri::command(async)]
pub fn create_account(core: Ctx, username: String, email: String, password: String, stay_signed_in: bool) -> Reply<String> {
    Ok(account::create(&core, &username, &email, &password, stay_signed_in)?)
}

#[tauri::command(async)]
pub fn sign_in(core: Ctx, login: String, password: String, stay_signed_in: bool) -> Reply {
    Ok(account::sign_in(&core, &login, &password, stay_signed_in)?)
}

/// Returns the new recovery code: the one you used is spent.
#[tauri::command(async)]
pub fn reset_password(core: Ctx, login: String, code: String, password: String) -> Reply<String> {
    Ok(account::reset_password(&core, &login, &code, &password)?)
}

#[tauri::command(async)]
pub fn change_password(core: Ctx, current: String, password: String) -> Reply {
    Ok(account::change_password(&core, &current, &password)?)
}

#[tauri::command(async)]
pub fn new_recovery_code(core: Ctx, password: String) -> Reply<String> {
    Ok(account::new_recovery_code(&core, &password)?)
}

#[tauri::command(async)]
pub fn set_stay_signed_in(core: Ctx, stay: bool) -> Reply {
    Ok(account::set_stay_signed_in(&core, stay)?)
}

#[tauri::command(async)]
pub fn sign_out(core: Ctx) -> Reply {
    Ok(account::sign_out(&core)?)
}

// ---------------------------------------------------------------- updates

#[tauri::command]
pub async fn check_for_update(core: Ctx<'_>) -> Reply<updates::UpdateState> {
    let core = core.inner().clone();
    updates::check(&core).await;
    Ok(updates::state(&core))
}

#[tauri::command]
pub async fn install_update(core: Ctx<'_>) -> Reply {
    let core = core.inner().clone();
    Ok(updates::install(&core).await?)
}

// ---------------------------------------------------------------- Discord

fn part(start: Option<f64>, end: Option<f64>) -> Option<(f64, f64)> {
    start.zip(end)
}

#[tauri::command(async)]
pub fn discord_plan(core: Ctx, id: i64, start: Option<f64>, end: Option<f64>, limit_mb: u32) -> Reply<crate::discord::Plan> {
    Ok(crate::discord::plan_for(&core, id, part(start, end), limit_mb)?)
}

#[tauri::command(async)]
pub fn export_for_discord(core: Ctx, id: i64, start: Option<f64>, end: Option<f64>, limit_mb: u32) -> Reply<crate::discord::Exported> {
    Ok(crate::discord::export(&core, id, part(start, end), limit_mb)?)
}

/// Only for copies MEGAN made for Discord.
fn discord_file(core: &Core, path: &Path) -> anyhow::Result<PathBuf> {
    let path = path.canonicalize().context("that copy is no longer there")?;
    if !crate::discord::folders(core).iter().filter_map(|f| f.canonicalize().ok()).any(|f| path.starts_with(f)) {
        return Err(anyhow!("that isn't a copy MEGAN made for Discord"));
    }
    Ok(path)
}

#[tauri::command(async)]
pub fn copy_discord_file(core: Ctx, path: PathBuf) -> Reply {
    Ok(crate::discord::copy_to_clipboard(&discord_file(&core, &path)?)?)
}

#[tauri::command(async)]
pub fn show_discord_file(core: Ctx, path: PathBuf) -> Reply {
    core.app.opener().reveal_item_in_dir(discord_file(&core, &path)?)?;
    Ok(())
}

// ---------------------------------------------------------------- app

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    data_dir: PathBuf,
    cache_dir: PathBuf,
    folders: Vec<Folder>,
    settings: Settings,
    ffmpeg: Option<media::Tools>,
    model: ModelState,
    model_name: &'static str,
    ocr_error: Option<String>,
    scan: ScanState,
    update: updates::UpdateState,
}

#[tauri::command(async)]
pub fn app_info(core: Ctx) -> Reply<AppInfo> {
    Ok(AppInfo {
        version: core.app.package_info().version.to_string(),
        data_dir: core.data.clone(),
        cache_dir: core.cache.clone(),
        folders: db::folders(&core.db.lock())?,
        settings: core.settings(),
        ffmpeg: core.tools(),
        model: lock(&core.model).clone(),
        model_name: model::MODEL_NAME,
        ocr_error: lock(&core.ocr_error).clone(),
        scan: lock(&core.scan).clone(),
        update: updates::state(&core),
    })
}

#[tauri::command(async)]
pub fn save_settings(core: Ctx, settings: Settings) -> Reply {
    Ok(change_settings(&core, settings)?)
}

pub fn change_settings(core: &Arc<Core>, settings: Settings) -> anyhow::Result<()> {
    let old = core.settings();
    // Pictures have their own commands, so a save that was already on its way can't undo one.
    let new = Settings { logo_image: old.logo_image.clone(), hero_image: old.hero_image.clone(), ..settings.sanitise() };
    if new == old {
        return Ok(());
    }
    if let Some(chosen) = new.clip.folder.as_deref().filter(|f| old.clip.folder.as_deref() != Some(*f)) {
        let chosen = Path::new(chosen); // checked before it's kept, so a folder Windows won't let us use is never saved
        recorder::usable(chosen).map_err(|e| anyhow!(recorder::why_not(chosen, &e)))?;
    }
    new.save(&core.db.lock())?;
    *core.settings.write().unwrap_or_else(|e| e.into_inner()) = new.clone();
    if new.app_name != old.app_name {
        identity::apply_name(core);
    }
    if new.ffmpeg_dir != old.ffmpeg_dir {
        *core.tools.write().unwrap_or_else(|e| e.into_inner()) = media::find_tools(new.ffmpeg_dir.as_deref());
    }
    if new.watch_folders != old.watch_folders {
        library::refresh_watcher(core)?;
        if new.watch_folders {
            library::scan_in_background(core); // catch up on anything added while it was off
        }
    }
    if (new.auto_threshold, new.review_threshold) != (old.auto_threshold, old.review_threshold) {
        queue::rescore_in_background(core);
    }
    if new.auto_categorise && !old.auto_categorise {
        enqueue_unanalysed(core)?;
    }
    if new.find_highlights && !old.find_highlights {
        queue::enqueue_highlights(core)?;
    } else if old.find_highlights && !new.find_highlights {
        core.db.lock().execute("DELETE FROM jobs WHERE kind='highlight' AND status='queued'", [])?;
    }
    if new.clip != old.clip {
        if new.clip.on && (!old.clip.on || new.clip.folder != old.clip.folder) {
            recorder::ensure_folder(core)?;
        }
        if new.clip.voice && !old.clip.voice && !recorder::voice_learned(core) {
            recorder::learn_voice(core);
        } else if old.clip.voice && !new.clip.voice {
            recorder::voice_off(core);
        }
        if (new.clip.on, &new.clip.binds) != (old.clip.on, &old.clip.binds) {
            recorder::apply_hotkey(core);
            tray::set_menu(core);
        }
        recorder::wake(core);
    }
    core.notify_workers();
    core.app_changed();
    core.queue_changed();
    Ok(())
}

// ---------------------------------------------------------------- clipping

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClippingInfo {
    status: recorder::Status,
    folder: PathBuf,
    starts_with_windows: bool,
    held: f64,
    /// In memory, then in MEGAN's cache.
    bytes: usize,
    disk: usize,
}

#[tauri::command(async)]
pub fn clipping_info(core: Ctx) -> Reply<ClippingInfo> {
    let (held, bytes, disk) = recorder::held(&core);
    Ok(ClippingInfo { status: recorder::status(&core), folder: recorder::folder(&core), starts_with_windows: tray::starts_with_windows(), held, bytes, disk })
}

#[tauri::command(async)]
pub fn clipping_choices(core: Ctx) -> Reply<recorder::Choices> {
    Ok(recorder::choices(&core))
}

/// The picture being recorded, as a small JPEG; empty until there is one.
#[tauri::command(async)]
pub fn clipping_preview(core: Ctx) -> tauri::ipc::Response {
    tauri::ipc::Response::new(recorder::preview(&core).unwrap_or_default())
}

/// Saves `start` to `end` seconds of a clip as a new clip, and returns where it went.
#[tauri::command(async)]
pub fn trim_clip(core: Ctx, id: i64, start: f64, end: f64) -> Reply<String> {
    Ok(crate::trim::trim(&core, id, start, end)?.to_string_lossy().into_owned())
}

#[tauri::command(async)]
pub fn save_clip(core: Ctx, seconds: Option<u32>) {
    let seconds = seconds.unwrap_or_else(|| core.settings().clip.longest());
    recorder::save_in_background(&core, seconds.clamp(1, recorder::MAX_SECONDS));
}

/// Hears you say the phrase a few times to learn your voice, again if it already knows it.
#[tauri::command(async)]
pub fn voice_learn(core: Ctx) {
    recorder::learn_voice(&core);
}

#[tauri::command(async)]
pub fn set_start_with_windows(on: bool) -> Reply {
    Ok(tray::set_starts_with_windows(on)?)
}

fn enqueue_unanalysed(core: &Core) -> anyhow::Result<()> {
    core.db.lock().execute(
        "INSERT INTO jobs(clip_id,kind,status,created_at)
         SELECT c.id,'classify','queued',?1 FROM clips c JOIN clip_metadata m ON m.clip_id=c.id
         WHERE NOT EXISTS(SELECT 1 FROM frame_embeddings e WHERE e.clip_id=c.id AND e.model=?2)
         ON CONFLICT(clip_id,kind) DO NOTHING",
        params![now_ms(), model::MODEL_ID],
    )?;
    core.library_changed();
    Ok(())
}

#[tauri::command(async)]
pub fn detect_ffmpeg(core: Ctx) -> Reply<bool> {
    let found = media::find_tools(core.settings().ffmpeg_dir.as_deref());
    let ok = found.is_some();
    *core.tools.write().unwrap_or_else(|e| e.into_inner()) = found;
    core.app_changed();
    core.notify_workers();
    Ok(ok)
}

#[tauri::command(async)]
pub fn download_model(core: Ctx) {
    core.start_model_download();
}

#[tauri::command(async)]
pub fn cancel_model_download(core: Ctx) {
    core.cancel_download.store(true, Ordering::Relaxed);
}

// ---------------------------------------------------------------- smaller copies

#[tauri::command(async)]
pub fn copies_folder(core: Ctx) -> Reply<PathBuf> {
    Ok(crate::copies::folder(&core)?)
}

#[tauri::command(async)]
pub fn make_copies(core: Ctx, ids: Vec<i64>, strength: u32) -> Reply<crate::copies::Requested> {
    Ok(crate::copies::request(&core, &ids, strength)?)
}

#[tauri::command(async)]
pub fn copies_status(core: Ctx) -> Reply<Option<crate::copies::Batch>> {
    Ok(crate::copies::status(&core)?)
}

#[tauri::command(async)]
pub fn dismiss_copies(core: Ctx, batch: i64) -> Reply {
    Ok(crate::copies::dismiss(&core, batch)?)
}

#[tauri::command(async)]
pub fn stop_copies(core: Ctx) -> Reply {
    Ok(crate::copies::stop(&core)?)
}

#[tauri::command(async)]
pub fn show_copies(core: Ctx, batch: i64) -> Reply {
    core.app.opener().reveal_item_in_dir(crate::copies::show(&core, batch)?)?;
    Ok(())
}

#[tauri::command(async)]
pub fn copy_places(core: Ctx) -> Reply<Vec<crate::copies::Place>> {
    Ok(crate::copies::places(&core)?)
}

/// Saves a picture of a recap, drawn by the page and sent as PNG bytes. With a `dest` header (the path you chose in
/// the save dialog) it goes there. Without one it goes in the cache and onto the clipboard, ready to paste into Discord.
#[tauri::command(async)]
pub fn save_picture(core: Ctx, request: tauri::ipc::Request<'_>) -> Reply<PathBuf> {
    let tauri::ipc::InvokeBody::Raw(png) = request.body() else { return Err(anyhow!("the picture didn't arrive").into()) };
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(anyhow!("that isn't a PNG picture").into());
    }
    let header = |key: &str| request.headers().get(key).and_then(|v| v.to_str().ok()).map(unescape);
    if let Some(dest) = header("dest") {
        let dest = PathBuf::from(dest);
        if !dest.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
            return Err(anyhow!("pictures are saved as .png").into());
        }
        std::fs::write(&dest, png).with_context(|| format!("couldn't save {}", dest.display()))?;
        return Ok(dest);
    }
    let name: String = header("name").unwrap_or_default().chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).take(80).collect();
    let dir = core.cache.join("share");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.png", if name.trim().is_empty() { "MEGAN recap" } else { name.trim() }));
    std::fs::write(&path, png)?;
    crate::discord::copy_to_clipboard(&path)?;
    Ok(path)
}

/// Undoes encodeURIComponent, so a header can carry any path.
fn unescape(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::with_capacity(s.len()), 0);
    while i < b.len() {
        match (b[i], b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(v)) => { out.push(v); i += 3; }
            (c, _) => { out.push(c); i += 1; }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
#[test]
fn headers_carry_any_path() {
    assert_eq!(unescape("C%3A%5CUsers%5Cshriy%5CPictures%5CMEGAN%20November%202026.png"), r"C:\Users\shriy\Pictures\MEGAN November 2026.png");
    assert_eq!(unescape("%E2%9C%A8 100%"), "✨ 100%");
}

#[tauri::command(async)]
pub fn copy_savings(core: Ctx) -> Reply<Vec<[i64; 3]>> {
    Ok(crate::copies::savings(&core)?)
}

#[tauri::command(async)]
pub fn copy_of(core: Ctx, id: i64) -> Reply<Option<PathBuf>> {
    Ok(crate::copies::copy_of(&core, id)?)
}

/// Shows a smaller copy, or the newest one in a folder of them, in File Explorer. Only paths MEGAN made copies at.
#[tauri::command(async)]
pub fn reveal_copy(core: Ctx, path: PathBuf) -> Reply {
    let known: bool = core.db.lock().query_row("SELECT EXISTS(SELECT 1 FROM copies WHERE status='done' AND path=?1)", [path.to_string_lossy()], |r| r.get(0))?;
    if !known || !path.is_file() {
        bail_reply("that smaller copy isn't there any more")?;
    }
    core.app.opener().reveal_item_in_dir(path)?;
    Ok(())
}

#[tauri::command(async)]
pub fn add_copies_to_library(core: Ctx, batch: i64) -> Reply {
    let folder = crate::copies::batch_folder(&core, batch)?;
    library::add_folders(&core, &[folder.to_string_lossy().into_owned()])?;
    Ok(())
}

// ---------------------------------------------------------------- folders

/// For someone with no clips yet: makes the folder clips are saved to and adds it to the library.
#[tauri::command(async)]
pub fn make_clips_folder(core: Ctx) -> Reply<PathBuf> {
    Ok(recorder::ensure_folder(&core)?)
}

#[tauri::command(async)]
pub fn add_folder(core: Ctx, path: String) -> Reply {
    if let Some(why) = folder_problem(&core, Path::new(&path)) {
        return Err(anyhow!("{why}").into());
    }
    library::add_folders(&core, &[path])?;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddedFolders {
    added: usize,
    /// Folders that couldn't be added, each with the reason.
    skipped: Vec<(String, String)>,
}

/// Several folders picked at once. Any that can't be used are skipped and reported; the rest are added.
#[tauri::command(async)]
pub fn add_folders(core: Ctx, paths: Vec<String>) -> Reply<AddedFolders> {
    let (mut ok, mut skipped) = (Vec::new(), Vec::new());
    for path in paths {
        match folder_problem(&core, Path::new(&path)) {
            Some(why) => skipped.push((path, why.to_owned())),
            None if !ok.contains(&path) => ok.push(path),
            None => {}
        }
    }
    if ok.is_empty() {
        let why = skipped.first().map_or("no folder was chosen".to_owned(), |(_, why)| why.clone());
        return Err(anyhow!("{why}").into());
    }
    library::add_folders(&core, &ok)?;
    Ok(AddedFolders { added: ok.len(), skipped })
}

fn bail_reply(msg: &str) -> anyhow::Result<()> {
    Err(anyhow!("{msg}"))
}

fn folder_problem(core: &Core, root: &Path) -> Option<&'static str> {
    if !root.is_dir() {
        Some("that folder does not exist or cannot be opened")
    } else if core.data.starts_with(root) && core.data != root && root.parent().is_none() {
        Some("choose a folder rather than a whole drive")
    } else {
        None
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recycled {
    pub moved: Vec<i64>,
    /// Why each of the others stayed, by file name.
    pub kept: Vec<String>,
}

/// Moves clips to the Recycle Bin. Their records stay, hidden like any clip whose file has gone, so putting one back
/// from the Recycle Bin brings back its tags, favourites and collections too.
#[tauri::command(async)]
pub fn recycle_clips(core: Ctx, ids: Vec<i64>) -> Reply<Recycled> {
    use tauri::Manager;
    let owner = core.app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map(|h| windows::Win32::Foundation::HWND(h.0 as _));
    let (mut moved, mut kept) = (Vec::new(), Vec::new());
    for id in ids {
        let path = db::clip_path(&core.db.lock(), id)?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !library::is_clip(&path) {
            kept.push(format!("{name}: it isn't a video"));
            continue;
        }
        let _scan = lock(&core.scan_lock);
        match crate::recycle::recycle(&path, owner) {
            Ok(()) => {
                core.db.lock().execute("UPDATE clips SET missing=1 WHERE id=?1", [id])?;
                tracing::info!("moved {} to the Recycle Bin", path.display());
                moved.push(id);
            }
            Err(e) => {
                tracing::warn!("{} kept: {e:#}", path.display());
                kept.push(format!("{name}: {e:#}"));
            }
        }
    }
    if !moved.is_empty() {
        *lock(&core.vectors) = None;
        core.library_changed();
        core.app_changed();
    }
    Ok(Recycled { moved, kept })
}

/// Renames a clip's file in its folder, and says the name it ended up with.
#[tauri::command(async)]
pub fn rename_clip(core: Ctx, id: i64, name: String) -> Reply<String> {
    let name = library::rename_clip(&core, id, &name)?;
    core.library_changed();
    Ok(name)
}

/// Stops tracking a folder. Records are kept (hidden), so adding it back restores tags and corrections.
#[tauri::command(async)]
pub fn remove_folder(core: Ctx, id: i64) -> Reply {
    {
        let _scan = lock(&core.scan_lock);
        let conn = core.db.lock();
        conn.execute("UPDATE clips SET missing=1,folder_id=NULL WHERE folder_id=?1", [id])?;
        conn.execute("DELETE FROM folders WHERE id=?1", [id])?;
    }
    *lock(&core.vectors) = None;
    library::refresh_watcher(&core)?;
    library::scan_in_background(&core); // clips also covered by another folder come straight back
    core.library_changed();
    core.app_changed();
    Ok(())
}

#[tauri::command(async)]
pub fn set_folder_enabled(core: Ctx, id: i64, enabled: bool) -> Reply {
    core.db.lock().execute("UPDATE folders SET enabled=?2 WHERE id=?1", params![id, enabled])?;
    library::refresh_watcher(&core)?;
    if enabled {
        library::scan_in_background(&core);
    }
    core.app_changed();
    Ok(())
}

#[tauri::command(async)]
pub fn rescan(core: Ctx) {
    library::scan_in_background(&core);
}

// ---------------------------------------------------------------- clips

#[tauri::command(async)]
pub fn list_clips(core: Ctx, ids: Option<Vec<i64>>) -> Reply<Vec<Clip>> {
    Ok(db::clips(&core.db.lock(), ids.as_deref())?)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipDetail {
    video_codec: Option<String>,
    audio_codec: Option<String>,
    audio_tracks: Option<i64>,
    bitrate: Option<i64>,
    container: Option<String>,
    strip: Option<PathBuf>,
    /// False while only the quick keyframe strip exists; the interface then asks for `refine_strip`.
    strip_exact: bool,
    strip_times: Vec<f64>,
    proxy: Option<PathBuf>,
    prediction: Option<serde_json::Value>,
    collections: Vec<i64>,
    index_error: Option<String>,
    ai_error: Option<String>,
}

fn proxy_path(core: &Core, key: &str) -> PathBuf {
    core.cache.join("proxies").join(format!("{key}.mp4"))
}

#[tauri::command(async)]
pub fn clip_detail(core: Ctx, id: i64) -> Reply<ClipDetail> {
    let conn = core.db.lock();
    let key: Option<String> =
        conn.query_row("SELECT cache_key FROM clips WHERE id=?1", [id], |r| r.get(0)).optional()?.context("that clip is no longer in the library")?;
    let mut d = ClipDetail {
        video_codec: None,
        audio_codec: None,
        audio_tracks: None,
        bitrate: None,
        container: None,
        strip: key
            .as_deref()
            .and_then(|k| [media::exact_strip_path(&core.cache, k), media::strip_path(&core.cache, k)].into_iter().find(|p| p.is_file())),
        strip_exact: key.as_deref().is_some_and(|k| media::exact_strip_path(&core.cache, k).is_file()),
        strip_times: vec![],
        proxy: key.as_deref().map(|k| proxy_path(&core, k)).filter(|p| p.is_file()),
        prediction: None,
        collections: vec![],
        index_error: None,
        ai_error: None,
    };
    conn.query_row(
        "SELECT video_codec,audio_codec,audio_tracks,bitrate,container,duration FROM clip_metadata WHERE clip_id=?1",
        [id],
        |r| {
            d.video_codec = r.get(0)?;
            d.audio_codec = r.get(1)?;
            d.audio_tracks = r.get(2)?;
            d.bitrate = r.get(3)?;
            d.container = r.get(4)?;
            d.strip_times = media::sample_times(r.get(5)?, media::STRIP_FRAMES);
            Ok(())
        },
    )
    .optional()?;
    d.prediction = conn
        .query_row(
            "SELECT game_id,confidence,evidence,created_at FROM classifications WHERE clip_id=?1 ORDER BY id DESC LIMIT 1",
            [id],
            |r| {
                Ok(serde_json::json!({
                    "gameId": r.get::<_, Option<i64>>(0)?,
                    "confidence": r.get::<_, f64>(1)?,
                    "evidence": serde_json::from_str::<serde_json::Value>(&r.get::<_, String>(2)?).unwrap_or_default(),
                    "at": r.get::<_, i64>(3)?,
                }))
            },
        )
        .optional()?;
    d.collections = conn
        .prepare("SELECT collection_id FROM collection_clips WHERE clip_id=?1")?
        .query_map([id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let error = |kind: &str| {
        conn.query_row("SELECT error FROM jobs WHERE clip_id=?1 AND kind=?2 AND status='failed'", params![id, kind], |r| r.get(0)).optional()
    };
    d.index_error = error("index")?.flatten();
    d.ai_error = error("classify")?.flatten();
    Ok(d)
}

/// Assigns clips by hand. `None` files them under Unsorted.
#[tauri::command(async)]
pub fn set_game(core: Ctx, ids: Vec<i64>, game_id: Option<i64>) -> Reply {
    assign(&core, &ids, game_id)?;
    Ok(())
}

fn assign(core: &Arc<Core>, ids: &[i64], game_id: Option<i64>) -> anyhow::Result<()> {
    {
        let mut conn = core.db.lock();
        let tx = conn.transaction()?;
        for id in ids {
            tx.execute("UPDATE clips SET game_id=?2,game_source='manual',confidence=NULL,needs_review=0 WHERE id=?1", params![id, game_id])?;
            match game_id {
                Some(g) => tx.execute(
                    "INSERT OR REPLACE INTO corrections(clip_id,predicted_game_id,game_id,created_at)
                     VALUES(?1,(SELECT game_id FROM classifications WHERE clip_id=?1 ORDER BY id DESC LIMIT 1),?2,?3)",
                    params![id, g, now_ms()],
                )?,
                None => tx.execute("DELETE FROM corrections WHERE clip_id=?1", [id])?,
            };
        }
        tx.commit()?;
    }
    ids.iter().for_each(|id| core.clip_changed(*id));
    queue::rescore_in_background(core);
    Ok(())
}

/// Accepts the AI's answer for flagged clips, which also teaches it that these examples are right.
#[tauri::command(async)]
pub fn confirm_games(core: Ctx, ids: Vec<i64>) -> Reply {
    let pairs: Vec<(i64, i64)> = {
        let conn = core.db.lock();
        let mut st = conn.prepare("SELECT game_id FROM clips WHERE id=?1 AND game_id IS NOT NULL")?;
        ids.iter().filter_map(|id| st.query_row([id], |r| r.get(0)).ok().map(|g| (*id, g))).collect()
    };
    for (id, game) in pairs {
        assign(&core, &[id], Some(game))?;
    }
    Ok(())
}

/// Hands clips back to the AI: drops any manual choice and analyses the video again.
#[tauri::command(async)]
pub fn reanalyse(core: Ctx, ids: Vec<i64>) -> Reply {
    {
        let mut conn = core.db.lock();
        let tx = conn.transaction()?;
        for id in &ids {
            tx.execute("DELETE FROM corrections WHERE clip_id=?1", [id])?;
            tx.execute("UPDATE clips SET game_id=NULL,game_source=NULL,confidence=NULL,needs_review=0 WHERE id=?1", [id])?;
            db::enqueue(&tx, *id, "classify")?;
        }
        tx.commit()?;
    }
    *lock(&core.games) = None;
    ids.iter().for_each(|id| core.clip_changed(*id));
    core.notify_workers();
    Ok(())
}

#[tauri::command(async)]
pub fn set_favourite(core: Ctx, ids: Vec<i64>, on: bool) -> Reply {
    let mut conn = core.db.lock();
    let tx = conn.transaction()?;
    for id in &ids {
        if on {
            tx.execute("INSERT OR IGNORE INTO favourites(clip_id,created_at) VALUES(?1,?2)", params![id, now_ms()])?;
        } else {
            tx.execute("DELETE FROM favourites WHERE clip_id=?1", [id])?;
        }
    }
    tx.commit()?;
    ids.iter().for_each(|id| core.clip_changed(*id));
    Ok(())
}

#[tauri::command(async)]
pub fn add_tag(core: Ctx, ids: Vec<i64>, name: String) -> Reply {
    let name: String = name.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(40).collect();
    if name.is_empty() {
        bail_reply("a tag needs a name")?;
    }
    let mut conn = core.db.lock();
    let tx = conn.transaction()?;
    tx.execute("INSERT OR IGNORE INTO tags(name) VALUES(?1)", [&name])?;
    for id in &ids {
        tx.execute("INSERT OR IGNORE INTO clip_tags(clip_id,tag_id) SELECT ?1,id FROM tags WHERE name=?2", params![id, name])?;
    }
    tx.commit()?;
    ids.iter().for_each(|id| core.clip_changed(*id));
    Ok(())
}

#[tauri::command(async)]
pub fn remove_tag(core: Ctx, ids: Vec<i64>, name: String) -> Reply {
    let mut conn = core.db.lock();
    let tx = conn.transaction()?;
    for id in &ids {
        tx.execute("DELETE FROM clip_tags WHERE clip_id=?1 AND tag_id=(SELECT id FROM tags WHERE name=?2)", params![id, name])?;
    }
    tx.execute("DELETE FROM tags WHERE id NOT IN (SELECT tag_id FROM clip_tags)", [])?;
    tx.commit()?;
    ids.iter().for_each(|id| core.clip_changed(*id));
    Ok(())
}

#[tauri::command(async)]
pub fn reveal_clip(core: Ctx, id: i64) -> Reply {
    let path = db::clip_path(&core.db.lock(), id)?;
    core.app.opener().reveal_item_in_dir(path)?;
    Ok(())
}

#[tauri::command(async)]
pub fn open_clip_externally(core: Ctx, id: i64) -> Reply {
    let path = db::clip_path(&core.db.lock(), id)?;
    core.app.opener().open_path(path.to_string_lossy(), None::<&str>)?;
    Ok(())
}

#[tauri::command(async)]
pub fn open_data_folder(core: Ctx) -> Reply {
    core.app.opener().open_path(core.data.to_string_lossy(), None::<&str>)?;
    Ok(())
}

#[tauri::command(async)]
pub fn refine_strip(core: Ctx, id: i64) -> Reply<PathBuf> {
    let (path, key, duration): (String, String, f64) = core.db.lock().query_row(
        "SELECT c.path,c.cache_key,m.duration FROM clips c JOIN clip_metadata m ON m.clip_id=c.id WHERE c.id=?1 AND c.cache_key IS NOT NULL",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    Ok(media::refine_strip(&core.tools().context("FFmpeg is not available")?, Path::new(&path), &core.cache, &key, duration)?)
}

/// Makes a playable copy in the cache for formats the built-in player cannot decode.
#[tauri::command(async)]
pub fn make_playable(core: Ctx, id: i64) -> Reply<PathBuf> {
    let (path, key, duration): (String, String, f64) = core.db.lock().query_row(
        "SELECT c.path,c.cache_key,m.duration FROM clips c JOIN clip_metadata m ON m.clip_id=c.id WHERE c.id=?1 AND c.cache_key IS NOT NULL",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    ).context("this clip has not been indexed yet")?;
    let dest = proxy_path(&core, &key);
    if !dest.is_file() {
        if !Path::new(&path).is_file() {
            return Err(anyhow::anyhow!("The file is not at {path} any more. It may have been moved, or its drive is disconnected.").into());
        }
        let tools = core.tools().context("FFmpeg is not available")?;
        media::make_proxy(&tools, Path::new(&path), &dest, duration, |p| {
            let _ = core.app.emit("proxy", (id, p));
        })?;
    }
    Ok(dest)
}

// ---------------------------------------------------------------- games

#[tauri::command(async)]
pub fn list_games(core: Ctx) -> Reply<Vec<games::Game>> {
    let mut list = games::all(&core.db.lock())?;
    let art = crate::steam::art(&core.data.join("artwork"), &list);
    let text = |p: &Option<std::path::PathBuf>| p.as_ref().map(|p| p.to_string_lossy().into_owned());
    for g in &mut list {
        if let Some(a) = art.get(&g.id) {
            g.art_path = text(&a.wide);
            g.logo_path = text(&a.logo);
        }
    }
    Ok(list)
}

#[tauri::command(async)]
pub fn create_game(core: Ctx, name: String, colour: String, aliases: Vec<String>, clip_ids: Vec<i64>) -> Reply<i64> {
    let name = name.trim().to_string();
    if name.is_empty() || name.chars().count() > 60 {
        bail_reply("a game needs a name of up to 60 characters")?;
    }
    let mut aliases: Vec<String> = aliases.into_iter().map(|a| a.trim().to_lowercase()).filter(|a| !a.is_empty()).collect();
    aliases.push(name.to_lowercase());
    aliases.sort();
    aliases.dedup();
    let id = {
        let conn = core.db.lock();
        let taken: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM games WHERE name=?1 COLLATE NOCASE)", [&name], |r| r.get(0))?;
        if taken {
            bail_reply("there is already a game with that name")?;
        }
        conn.execute(
            "INSERT INTO games(slug,name,kind,colour,aliases,prompts,created_at) VALUES(?1,?2,'custom',?3,?4,?5,?6)",
            params![
                format!("custom-{}", now_ms()), name, colour, serde_json::to_string(&aliases)?,
                serde_json::to_string(&games::default_prompts(&name))?, now_ms()
            ],
        )?;
        conn.last_insert_rowid()
    };
    if clip_ids.is_empty() {
        queue::rescore_in_background(&core);
    } else {
        assign(&core, &clip_ids, Some(id))?;
    }
    core.library_changed();
    Ok(id)
}

#[tauri::command(async)]
pub fn update_game(core: Ctx, id: i64, name: String, colour: String, enabled: bool) -> Reply {
    let name = name.trim().to_string();
    if name.is_empty() {
        bail_reply("a game needs a name")?;
    }
    core.db.lock().execute("UPDATE games SET name=?2,colour=?3,enabled=(?4 OR kind='other') WHERE id=?1", params![id, name, colour, enabled])?;
    queue::rescore_in_background(&core);
    core.library_changed();
    Ok(())
}

#[tauri::command(async)]
pub fn delete_game(core: Ctx, id: i64) -> Reply {
    {
        let mut conn = core.db.lock();
        let tx = conn.transaction()?;
        let kind: String = tx.query_row("SELECT kind FROM games WHERE id=?1", [id], |r| r.get(0))?;
        if kind != "custom" {
            bail_reply("built-in games can be switched off but not deleted")?;
        }
        tx.execute("UPDATE clips SET game_id=NULL,game_source=NULL,confidence=NULL,needs_review=0 WHERE game_id=?1", [id])?;
        tx.execute("DELETE FROM games WHERE id=?1", [id])?;
        tx.commit()?;
    }
    queue::rescore_in_background(&core);
    core.library_changed();
    Ok(())
}

/// Copies an image into MEGAN's artwork folder so the original can move or be deleted freely.
fn import_artwork(core: &Core, src: &str, name: &str) -> anyhow::Result<PathBuf> {
    let img = identity::read_image(src)?;
    let dest = core.data.join("artwork").join(format!("{name}-{}.jpg", now_ms()));
    let img = if img.width() > 2560 { img.resize(2560, 2560, image::imageops::FilterType::Triangle) } else { img };
    img.to_rgb8().save_with_format(&dest, image::ImageFormat::Jpeg)?;
    Ok(dest)
}

/// Sets a game's cover from an image file or a clip's thumbnail; neither clears it.
#[tauri::command(async)]
pub fn set_game_cover(core: Ctx, id: i64, image: Option<String>, clip_id: Option<i64>) -> Reply {
    let src = match (image, clip_id) {
        (Some(p), _) => Some(p),
        (None, Some(c)) => {
            let key: Option<String> = core.db.lock().query_row("SELECT cache_key FROM clips WHERE id=?1", [c], |r| r.get(0))?;
            Some(media::thumb_path(&core.cache, &key.context("that clip has no thumbnail yet")?).to_string_lossy().into_owned())
        }
        _ => None,
    };
    let dest = src.map(|s| import_artwork(&core, &s, &format!("game-{id}"))).transpose()?;
    let old: Option<String> = core.db.lock().query_row("SELECT cover_path FROM games WHERE id=?1", [id], |r| r.get(0))?;
    core.db.lock().execute("UPDATE games SET cover_path=?2 WHERE id=?1", params![id, dest.map(|d| d.to_string_lossy().into_owned())])?;
    if let Some(old) = old {
        let _ = std::fs::remove_file(old); // always a copy inside MEGAN's artwork folder
    }
    core.library_changed();
    Ok(())
}

#[tauri::command(async)]
pub fn set_hero_image(core: Ctx, image: Option<String>) -> Reply {
    let dest = image.map(|s| import_artwork(&core, &s, "hero")).transpose()?;
    swap_picture(&core, dest, |s| &mut s.hero_image)
}

/// For the screensaver: seconds since the last key press or mouse movement anywhere on the PC, and whether a game (or
/// anything fullscreen) is in front, in which case it never starts.
#[tauri::command]
pub fn idle(core: Ctx) -> Reply<(f64, bool)> {
    Ok((idle_seconds(), crate::recorder::in_a_game(&core)))
}

fn idle_seconds() -> f64 {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: fills in a struct we own and sized.
    if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        return 0.0;
    }
    // Both count milliseconds since Windows started and wrap together every 49 days, so the difference stays right.
    (unsafe { GetTickCount() }.wrapping_sub(info.dwTime)) as f64 / 1000.0
}

/// Copies your own picture for the opening into MEGAN's artwork folder and says where it went; no picture just deletes
/// the copy it replaces. Which photo the opening shows is kept with the window's preferences, so it's known the moment
/// the window opens, before the library has loaded.
#[tauri::command(async)]
pub fn set_intro_image(core: Ctx, image: Option<String>, old: Option<String>) -> Reply<Option<String>> {
    let dest = image.map(|s| import_artwork(&core, &s, "intro")).transpose()?;
    if let Some(old) = old.map(PathBuf::from).filter(|o| is_intro_copy(&core.data.join("artwork"), o)) {
        let _ = std::fs::remove_file(old);
    }
    Ok(dest.map(|d| d.to_string_lossy().into_owned()))
}

/// Only MEGAN's own copies of opening pictures are ever deleted, never a file somewhere else.
fn is_intro_copy(artwork: &std::path::Path, file: &std::path::Path) -> bool {
    let (Ok(dir), Ok(file)) = (std::fs::canonicalize(artwork), std::fs::canonicalize(file)) else { return false };
    file.parent() == Some(dir.as_path()) && file.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("intro-") && n.ends_with(".jpg"))
}

#[cfg(test)]
#[test]
fn only_intro_copies_are_deleted() {
    let dir = std::env::temp_dir().join(format!("megan-intro-{}", std::process::id()));
    let art = dir.join("artwork");
    std::fs::create_dir_all(&art).unwrap();
    for name in ["intro-1.jpg", "hero-1.jpg"] { std::fs::write(art.join(name), b"x").unwrap(); }
    std::fs::write(dir.join("intro-2.jpg"), b"x").unwrap();
    assert!(is_intro_copy(&art, &art.join("intro-1.jpg")));
    assert!(!is_intro_copy(&art, &art.join("hero-1.jpg")), "another picture's copy");
    assert!(!is_intro_copy(&art, &dir.join("intro-2.jpg")), "outside the artwork folder");
    assert!(!is_intro_copy(&art, &art.join("../intro-2.jpg")), "climbing out of it");
    assert!(!is_intro_copy(&art, &art.join("intro-9.jpg")), "not there at all");
    let _ = std::fs::remove_dir_all(dir);
}

/// Sets the app's own picture from part of an image; no image goes back to the built-in one.
#[tauri::command(async)]
pub fn set_logo_image(core: Ctx, image: Option<String>, crop: Option<identity::Crop>) -> Reply {
    let dest = match image {
        Some(src) => {
            let dest = core.data.join("artwork").join(format!("logo-{}.png", now_ms()));
            identity::square(identity::read_image(&src)?, crop.unwrap_or_default()).save(&dest).context("the picture could not be saved")?;
            Some(dest)
        }
        None => None,
    };
    swap_picture(&core, dest, |s| &mut s.logo_image)?;
    identity::apply_picture(&core);
    Ok(())
}

/// Points a setting at a new picture and deletes the copy it used before.
fn swap_picture(core: &Core, dest: Option<PathBuf>, field: fn(&mut Settings) -> &mut Option<String>) -> Reply {
    let mut s = core.settings();
    let old = std::mem::replace(field(&mut s), dest.map(|d| d.to_string_lossy().into_owned()));
    s.save(&core.db.lock())?;
    *core.settings.write().unwrap_or_else(|e| e.into_inner()) = s;
    if let Some(old) = old {
        let _ = std::fs::remove_file(old); // always a copy inside MEGAN's artwork folder
    }
    core.app_changed();
    Ok(())
}

// ---------------------------------------------------------------- collections

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    id: i64,
    name: String,
    created_at: i64,
    clips: Vec<i64>,
}

#[tauri::command(async)]
pub fn list_collections(core: Ctx) -> Reply<Vec<Collection>> {
    let conn = core.db.lock();
    let mut members = conn.prepare("SELECT clip_id FROM collection_clips WHERE collection_id=?1 ORDER BY added_at DESC")?;
    let mut list = conn
        .prepare("SELECT id,name,created_at FROM collections ORDER BY name COLLATE NOCASE")?
        .query_map([], |r| Ok(Collection { id: r.get(0)?, name: r.get(1)?, created_at: r.get(2)?, clips: vec![] }))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for c in &mut list {
        c.clips = members.query_map([c.id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    }
    Ok(list)
}

#[tauri::command(async)]
pub fn save_collection(core: Ctx, id: Option<i64>, name: String) -> Reply<i64> {
    let name = name.trim().to_string();
    if name.is_empty() {
        bail_reply("a collection needs a name")?;
    }
    let conn = core.db.lock();
    let taken: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM collections WHERE name=?1 AND id IS NOT ?2)",
        params![name, id],
        |r| r.get(0),
    )?;
    if taken {
        bail_reply("there is already a collection with that name")?;
    }
    Ok(match id {
        Some(id) => {
            conn.execute("UPDATE collections SET name=?2 WHERE id=?1", params![id, name])?;
            id
        }
        None => {
            conn.execute("INSERT INTO collections(name,created_at) VALUES(?1,?2)", params![name, now_ms()])?;
            conn.last_insert_rowid()
        }
    })
}

#[tauri::command(async)]
pub fn delete_collection(core: Ctx, id: i64) -> Reply {
    core.db.lock().execute("DELETE FROM collections WHERE id=?1", [id])?;
    Ok(())
}

#[tauri::command(async)]
pub fn set_in_collection(core: Ctx, id: i64, clip_ids: Vec<i64>, on: bool) -> Reply {
    let mut conn = core.db.lock();
    let tx = conn.transaction()?;
    for c in clip_ids {
        if on {
            tx.execute("INSERT OR IGNORE INTO collection_clips(collection_id,clip_id,added_at) VALUES(?1,?2,?3)", params![id, c, now_ms()])?;
        } else {
            tx.execute("DELETE FROM collection_clips WHERE collection_id=?1 AND clip_id=?2", params![id, c])?;
        }
    }
    tx.commit()?;
    Ok(())
}

// ---------------------------------------------------------------- queue

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    queued: i64,
    running: i64,
    done: i64,
    failed: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueInfo {
    discovered: i64,
    index: Counts,
    classify: Counts,
    highlight: Counts,
    categorised: i64,
    needs_review: i64,
    unsorted: i64,
    per_minute: i64,
}

#[tauri::command(async)]
pub fn queue_info(core: Ctx) -> Reply<QueueInfo> {
    let conn = core.db.lock();
    let counts = |kind: &str| -> rusqlite::Result<Counts> {
        conn.prepare_cached(
            "SELECT COALESCE(SUM(j.status='queued'),0),COALESCE(SUM(j.status='running'),0),COALESCE(SUM(j.status='done'),0),COALESCE(SUM(j.status='failed'),0)
             FROM jobs j JOIN clips c ON c.id=j.clip_id WHERE c.missing=0 AND j.kind=?1",
        )?
        .query_row([kind], |r| Ok(Counts { queued: r.get(0)?, running: r.get(1)?, done: r.get(2)?, failed: r.get(3)? }))
    };
    let (discovered, categorised, needs_review, unsorted) = conn.query_row(
        "SELECT COUNT(*),COALESCE(SUM(game_id IS NOT NULL AND needs_review=0),0),COALESCE(SUM(needs_review),0),
                COALESCE(SUM(game_id IS NULL AND game_source IS NOT NULL),0) FROM clips WHERE missing=0",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    Ok(QueueInfo {
        discovered,
        index: counts("index")?,
        classify: counts("classify")?,
        highlight: counts("highlight")?,
        categorised,
        needs_review,
        unsorted,
        per_minute: conn.query_row("SELECT COUNT(*) FROM jobs WHERE status='done' AND finished_at>?1", [now_ms() - 60_000], |r| r.get(0))?,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    id: i64,
    clip_id: i64,
    name: String,
    kind: String,
    status: String,
    attempts: i64,
    error: Option<String>,
    at: Option<i64>,
}

#[tauri::command(async)]
pub fn queue_items(core: Ctx, kind: Option<String>, status: Option<String>) -> Reply<Vec<QueueItem>> {
    let conn = core.db.lock();
    let mut st = conn.prepare_cached(
        "SELECT j.id,j.clip_id,c.name,j.kind,j.status,j.attempts,j.error,COALESCE(j.finished_at,j.started_at,j.created_at)
         FROM jobs j JOIN clips c ON c.id=j.clip_id
         WHERE c.missing=0 AND (?1 IS NULL OR j.kind=?1) AND (?2 IS NULL OR j.status=?2)
         ORDER BY CASE j.status WHEN 'running' THEN 0 WHEN 'failed' THEN 1 WHEN 'queued' THEN 2 ELSE 3 END,
                  CASE WHEN j.status='queued' THEN -c.mtime ELSE -COALESCE(j.finished_at,0) END LIMIT 200",
    )?;
    let rows = st
        .query_map(params![kind, status], |r| {
            Ok(QueueItem {
                id: r.get(0)?,
                clip_id: r.get(1)?,
                name: r.get(2)?,
                kind: r.get(3)?,
                status: r.get(4)?,
                attempts: r.get(5)?,
                error: r.get(6)?,
                at: r.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

#[tauri::command(async)]
pub fn retry_jobs(core: Ctx, ids: Option<Vec<i64>>) -> Reply {
    {
        let conn = core.db.lock();
        let sql = "UPDATE jobs SET status='queued',attempts=0,error=NULL WHERE status='failed'";
        match ids {
            None => {
                conn.execute(sql, [])?;
            }
            Some(ids) => {
                for id in ids {
                    conn.execute(&format!("{sql} AND id=?1"), [id])?;
                }
            }
        }
    }
    core.library_changed();
    core.notify_workers();
    Ok(())
}

// ---------------------------------------------------------------- AI search

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    id: i64,
    score: f32,
    /// Best-matching moment, in seconds.
    at: f64,
    on_screen: bool,
}

fn ranked(mut m: Vec<Match>, limit: usize) -> Vec<Match> {
    m.sort_by(|a, b| b.score.total_cmp(&a.score));
    m.truncate(limit);
    m
}

/// Finds clips whose frames look like the description, boosted when the words were on screen.
#[tauri::command(async)]
pub fn search_clips(core: Ctx, query: String) -> Reply<Vec<Match>> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Ok(vec![]);
    }
    let (a, b) = core.with_clip(|c| Ok((c.embed_text(&query)?, c.embed_text(&format!("a video game screenshot of {query}"))?)))?;
    let q = clip::normalise(a.iter().zip(&b).map(|(x, y)| x + y).collect());
    let vectors = queue::all_vectors(&core)?;
    let on_screen: HashSet<i64> = {
        let conn = core.db.lock();
        let escaped = query.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
        let ids = conn
            .prepare("SELECT clip_id FROM ocr_text WHERE text LIKE ?1 ESCAPE '\\'")?
            .query_map([format!("%{escaped}%")], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        ids
    };
    let matches = vectors
        .iter()
        .filter_map(|(id, frames)| {
            let (at, s) = frames.iter().map(|(t, v)| (*t, clip::dot(&q, v))).max_by(|a, b| a.1.total_cmp(&b.1))?;
            let seen = on_screen.contains(id);
            Some(Match { id: *id, score: s + if seen { 0.06 } else { 0.0 }, at, on_screen: seen })
        })
        .collect();
    Ok(ranked(matches, 60))
}

#[tauri::command(async)]
pub fn similar_clips(core: Ctx, id: i64) -> Reply<Vec<Match>> {
    let vectors = queue::all_vectors(&core)?;
    let mean = |f: &[(f64, Vec<f32>)]| {
        let only: Vec<Vec<f32>> = f.iter().map(|x| x.1.clone()).collect();
        crate::ai::classify::mean_vector(&only)
    };
    let Some((_, target)) = vectors.iter().find(|(i, _)| *i == id) else {
        return Err(anyhow!("this clip has not been analysed yet").into());
    };
    let target = mean(target);
    let matches = vectors
        .iter()
        .filter(|(i, _)| *i != id)
        .map(|(i, f)| Match { id: *i, score: clip::dot(&target, &mean(f)), at: 0.0, on_screen: false })
        .collect();
    Ok(ranked(matches, 48))
}

// ---------------------------------------------------------------- storage

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheInfo {
    thumbnails: u64,
    playback: u64,
    database: u64,
    model: u64,
    disk_free: Option<u64>,
}

fn dir_size(p: &Path) -> u64 {
    walkdir::WalkDir::new(p).into_iter().flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum()
}

#[tauri::command(async)]
pub fn cache_info(core: Ctx) -> Reply<CacheInfo> {
    let size = |n: &str| core.data.join(n).metadata().map_or(0, |m| m.len());
    let root = db::folders(&core.db.lock())?.into_iter().find(|f| f.available).map(|f| f.path);
    Ok(CacheInfo {
        thumbnails: dir_size(&core.cache.join("thumbs")) + dir_size(&core.cache.join("strips")),
        playback: dir_size(&core.cache.join("proxies")),
        database: size("megan.db") + size("megan.db-wal"),
        model: dir_size(&core.data.join("models")),
        disk_free: root.and_then(|r| free_space(&r)),
    })
}

#[cfg(windows)]
fn free_space(path: &str) -> Option<u64> {
    use windows::{core::HSTRING, Win32::Storage::FileSystem::GetDiskFreeSpaceExW};
    let mut free = 0u64;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(path), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

#[tauri::command(async)]
pub fn clear_cache(core: Ctx, what: String) -> Reply {
    match what.as_str() {
        "playback" => clear_dir(&core.cache.join("proxies"))?,
        "thumbnails" => {
            clear_dir(&core.cache.join("thumbs"))?;
            clear_dir(&core.cache.join("strips"))?;
            let n = library::repair_cache(&core)?;
            tracing::info!("rebuilding {n} thumbnails");
            core.library_changed();
            core.notify_workers();
        }
        _ => bail_reply("unknown cache")?,
    }
    Ok(())
}

fn clear_dir(dir: &Path) -> anyhow::Result<()> {
    for e in std::fs::read_dir(dir)?.flatten() {
        let _ = std::fs::remove_file(e.path()); // a file being shown right now may be locked; skip it
    }
    Ok(())
}

// ---------------------------------------------------------------- backup

#[tauri::command(async)]
pub fn backup_database(core: Ctx, dest: PathBuf) -> Reply {
    if dest.parent() == Some(core.data.as_path()) {
        bail_reply("choose somewhere outside the app's own data folder")?;
    }
    core.db.backup_to(&dest)?;
    Ok(())
}

#[tauri::command(async)]
pub fn restore_database(core: Ctx, src: PathBuf) -> Reply {
    let _scan = lock(&core.scan_lock);
    let safety = core.data.join("backups");
    std::fs::create_dir_all(&safety)?;
    core.db.backup_to(&safety.join(format!("before-restore-{}.db", now_ms())))?;
    // Your account stays as it is now, whatever the backup had.
    let account = account::read(&core.db.lock())?;
    core.db.restore_from(&src)?;
    account::put_back(&core.db.lock(), account.as_ref())?;
    queue::recover(&core.db.lock())?;
    *core.settings.write().unwrap_or_else(|e| e.into_inner()) = Settings::load(&core.db.lock());
    *lock(&core.games) = None;
    *lock(&core.vectors) = None;
    library::repair_cache(&core)?;
    queue::enqueue_highlights(&core)?;
    core.allow_assets()?;
    identity::apply_name(&core);
    identity::apply_picture(&core);
    recorder::apply_hotkey(&core);
    library::refresh_watcher(&core)?;
    drop(_scan);
    library::scan_in_background(&core);
    core.library_changed();
    core.app_changed();
    core.notify_workers();
    Ok(())
}

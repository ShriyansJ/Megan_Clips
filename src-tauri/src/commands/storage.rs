//! The cache, and backing up and restoring the library.
use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheInfo {
    thumbnails: u64,
    playback: u64,
    database: u64,
    model: u64,
    /// The one MEGAN downloaded; nothing if it uses yours.
    ffmpeg: u64,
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
        ffmpeg: dir_size(&ffmpeg::dir(&core.data)),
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
    crate::checks::recover(&core.db.lock())?;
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

/// Plays every clip that hasn't been checked through in the background, or `again` every clip, to find damaged ones.
#[tauri::command(async)]
pub fn check_clips(core: Ctx, again: bool) -> Reply<usize> {
    Ok(crate::checks::request(&core, again)?)
}

#[tauri::command(async)]
pub fn stop_checks(core: Ctx) -> Reply {
    Ok(crate::checks::stop(&core)?)
}

#[tauri::command(async)]
pub fn checks_status(core: Ctx) -> Reply<crate::checks::Status> {
    Ok(crate::checks::status(&core)?)
}

#[tauri::command(async)]
pub fn dismiss_check(core: Ctx, id: i64) -> Reply {
    Ok(crate::checks::dismiss(&core, id)?)
}

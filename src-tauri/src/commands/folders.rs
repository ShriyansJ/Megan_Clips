//! Clips folders, and moving clips to the Recycle Bin or renaming them.
use super::*;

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
        let _still = crate::checks::let_go(&core, id);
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

/// Scans now and says what it found.
#[tauri::command(async)]
pub fn rescan(core: Ctx) -> Reply<library::Scanned> {
    Ok(library::scan_now(&core)?)
}

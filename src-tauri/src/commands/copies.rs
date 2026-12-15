//! Smaller copies of clips.
use super::*;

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

//! Checking for and installing a new version.
use super::*;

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

/// The notes of every version since the one you last opened; empty when nothing's new.
#[tauri::command(async)]
pub fn whats_new(core: Ctx) -> Reply<Vec<crate::whats_new::Notes>> {
    Ok(crate::whats_new::unseen(&core))
}

/// Every version's notes, for Settings.
#[tauri::command(async)]
pub fn release_notes(core: Ctx) -> Reply<Vec<crate::whats_new::Notes>> {
    Ok(crate::whats_new::all(&core))
}

#[tauri::command(async)]
pub fn seen_whats_new(core: Ctx) -> Reply {
    Ok(crate::whats_new::mark_seen(&core)?)
}

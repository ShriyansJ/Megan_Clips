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

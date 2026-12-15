//! The recorder: its state, saving a clip, trimming, and learning your voice.
use super::*;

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

/// Starts a recording, or stops the one going on and saves it.
#[tauri::command(async)]
pub fn toggle_recording(core: Ctx) -> Reply {
    Ok(recorder::toggle_recording(&core)?)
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

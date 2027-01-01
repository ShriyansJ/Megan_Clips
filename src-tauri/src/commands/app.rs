//! What the window needs to know about MEGAN, its settings, FFmpeg and the AI model.
use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    data_dir: PathBuf,
    cache_dir: PathBuf,
    folders: Vec<Folder>,
    settings: Settings,
    ffmpeg: Option<media::Tools>,
    ffmpeg_setup: ffmpeg::Setup,
    model: ModelState,
    model_name: &'static str,
    ocr_error: Option<String>,
    scan: ScanState,
    update: updates::UpdateState,
    discord: crate::presence::PresenceState,
    /// Where clips can be posted. Their webhook links stay in the backend.
    discord_channels: Vec<crate::webhooks::Channel>,
}

#[tauri::command(async)]
pub fn app_info(core: Ctx) -> Reply<AppInfo> {
    // Each on its own line: a lock taken inside the struct below would be held to the end of it, and the database
    // lock isn't re-entrant, so reading the channels there would wait for itself forever.
    let folders = db::folders(&core.db.lock())?;
    let discord_channels = crate::webhooks::channels(&core);
    let ffmpeg_setup = lock(&core.ffmpeg_setup).clone();
    Ok(AppInfo {
        version: core.app.package_info().version.to_string(),
        data_dir: core.data.clone(),
        cache_dir: core.cache.clone(),
        folders,
        settings: core.settings(),
        ffmpeg: core.tools(),
        ffmpeg_setup,
        model: lock(&core.model).clone(),
        model_name: model::MODEL_NAME,
        ocr_error: lock(&core.ocr_error).clone(),
        scan: lock(&core.scan).clone(),
        update: updates::state(&core),
        discord: crate::presence::state(&core),
        discord_channels,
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
    if new.discord_presence != old.discord_presence {
        crate::presence::wake(core);
    }
    if (new.discord_presence, new.discord_apps) != (old.discord_presence, old.discord_apps) {
        recorder::wake(core); // it says what's being clipped
    }
    if new.app_name != old.app_name {
        identity::apply_name(core);
    }
    if new.ffmpeg_dir != old.ffmpeg_dir {
        ffmpeg::look(core);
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
pub fn set_up_ffmpeg(core: Ctx) {
    // You may have installed it yourself since MEGAN last looked.
    if !ffmpeg::look(&core) {
        ffmpeg::set_up(&core, false);
    }
}

#[tauri::command(async)]
pub fn download_model(core: Ctx) {
    core.start_model_download();
}

#[tauri::command(async)]
pub fn cancel_model_download(core: Ctx) {
    core.cancel_download.store(true, Ordering::Relaxed);
}

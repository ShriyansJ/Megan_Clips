//! MEGAN: a local, AI-organised library for video clips.
mod account;
mod ai;
mod checks;
mod commands;
mod copies;
mod discord;
mod db;
mod ffmpeg;
mod games;
mod highlights;
mod identity;
mod library;
mod media;
mod presence;
mod queue;
mod recycle;
mod recorder;
mod state;
mod steam;
mod tray;
mod trim;
mod updates;
mod webhooks;
mod whats_new;

use std::path::PathBuf;
use std::sync::Arc;
use tauri::Manager;

pub fn run() {
    let mut builder = tauri::Builder::default();
    // A test library may run beside the real one; two windows on the same library may not.
    if std::env::var_os("MEGAN_DATA_DIR").is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            tray::show_window(app);
        }));
    }
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            // MEGAN_DATA_DIR keeps test libraries away from the real one.
            let data = match std::env::var_os("MEGAN_DATA_DIR") {
                Some(d) => PathBuf::from(d),
                None => app.path().app_local_data_dir()?,
            };
            std::fs::create_dir_all(data.join("logs"))?;
            start_logging(&data);
            tracing::info!("MEGAN {} starting, data in {}", app.package_info().version, data.display());

            let core = state::Core::new(app.handle().clone(), data)?;
            account::start(&core);
            let recovered = queue::recover(&core.db.lock())?;
            let repaired = library::repair_cache(&core)?;
            if recovered + repaired > 0 {
                tracing::info!("resuming {recovered} interrupted jobs, rebuilding {repaired} thumbnails");
            }
            core.allow_assets()?;
            queue::enqueue_highlights(&core)?;
            app.manage(core.clone());
            core.start_notifier();
            queue::start(&core);
            copies::start(&core)?;
            checks::start(&core)?;
            recorder::shrink::start(&core)?;
            if let Err(e) = library::refresh_watcher(&core) {
                tracing::error!("folder monitoring unavailable: {e:#}");
            }
            library::scan_in_background(&core);
            tray::build(&core)?;
            recorder::apply_hotkey(&core);
            recorder::start(&core);
            presence::start(&core);
            updates::start(&core);
            ffmpeg::set_up(&core, true);
            whats_new::start(&core);
            let quiet = std::env::args().any(|a| a == tray::QUIET) && tray::stays(app.handle());
            if !quiet {
                tray::show_window(app.handle());
            }
            Ok(())
        })
        .invoke_handler(move |invoke: tauri::ipc::Invoke| {
            // Until you sign in, the window can only ask about signing in.
            if !account::OPEN.contains(&invoke.message.command()) {
                let open = invoke.message.webview_ref().app_handle().try_state::<Arc<state::Core>>().is_some_and(|c| account::signed_in(&c));
                if !open {
                    invoke.resolver.reject("Sign in first.");
                    return true;
                }
            }
            commands(invoke)
        })
        .build(tauri::generate_context!())
        .expect("MEGAN could not start");
    app.run(|app, event| match event {
        // The last window closed. While clipping is on, the app carries on in the notification area.
        tauri::RunEvent::ExitRequested { code: None, api, .. } if tray::stays(app) => api.prevent_exit(),
        tauri::RunEvent::Exit => {
            if let Some(core) = app.try_state::<Arc<state::Core>>() {
                recorder::quit(&core);
                let _ = core.db.lock().execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
                tracing::info!("MEGAN closed");
            }
        }
        _ => {}
    });
}

/// Every command the interface can call. Only those in `account::OPEN` work before you sign in.
fn commands(invoke: tauri::ipc::Invoke) -> bool {
    let handler: fn(tauri::ipc::Invoke) -> bool = tauri::generate_handler![
            commands::account_state,
            commands::create_account,
            commands::sign_in,
            commands::reset_password,
            commands::change_password,
            commands::new_recovery_code,
            commands::set_stay_signed_in,
            commands::sign_out,
            commands::check_for_update,
            commands::install_update,
            commands::app_info,
            commands::save_settings,
            commands::clipping_info,
            commands::clipping_choices,
            commands::clipping_preview,
            commands::save_clip,
            commands::toggle_recording,
            commands::voice_learn,
            commands::trim_clip,
            commands::discord_plan,
            commands::export_for_discord,
            commands::copy_discord_file,
            commands::show_discord_file,
            commands::add_discord_channel,
            commands::remove_discord_channel,
            commands::set_discord_channel_limit,
            commands::post_to_discord,
            commands::open_discord_message,
            commands::whats_new,
            commands::release_notes,
            commands::seen_whats_new,
            commands::set_start_with_windows,
            commands::set_up_ffmpeg,
            commands::download_model,
            commands::cancel_model_download,
            commands::add_folder,
            commands::add_folders,
            commands::make_clips_folder,
            commands::copies_folder,
            commands::make_copies,
            commands::copies_status,
            commands::dismiss_copies,
            commands::stop_copies,
            commands::show_copies,
            commands::copy_places,
            commands::copy_savings,
            commands::save_picture,
            commands::copy_of,
            commands::reveal_copy,
            commands::add_copies_to_library,
            commands::remove_folder,
            commands::set_folder_enabled,
            commands::rescan,
            commands::list_clips,
            commands::clip_detail,
            commands::watching,
            commands::set_game,
            commands::confirm_games,
            commands::reanalyse,
            commands::set_favourite,
            commands::add_tag,
            commands::remove_tag,
            commands::reveal_clip,
            commands::open_clip_externally,
            commands::open_data_folder,
            commands::make_playable,
            commands::refine_strip,
            commands::list_games,
            commands::create_game,
            commands::update_game,
            commands::delete_game,
            commands::set_game_cover,
            commands::set_hero_image,
            commands::set_intro_image,
            commands::idle,
            commands::recycle_clips,
            commands::rename_clip,
            commands::set_logo_image,
            commands::list_collections,
            commands::save_collection,
            commands::delete_collection,
            commands::set_in_collection,
            commands::showdown_picks,
            commands::add_showdown_pick,
            commands::undo_showdown_pick,
            commands::clear_showdown,
            commands::queue_info,
            commands::queue_items,
            commands::retry_jobs,
            commands::search_clips,
            commands::similar_clips,
            commands::cache_info,
            commands::check_clips,
            commands::stop_checks,
            commands::checks_status,
            commands::dismiss_check,
            commands::clear_cache,
            commands::backup_database,
            commands::restore_database,
    ];
    handler(invoke)
}

fn start_logging(data: &std::path::Path) {
    use tracing_subscriber::{fmt, prelude::*, EnvFilter};
    let Ok(file) = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("megan")
        .filename_suffix("log")
        .max_log_files(7)
        .build(data.join("logs"))
    else {
        return;
    };
    let filter = EnvFilter::try_from_env("MEGAN_LOG").unwrap_or_else(|_| EnvFilter::new("warn,megan_lib=info,ort=error"));
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_ansi(false).with_writer(file))
        .with(cfg!(debug_assertions).then(|| fmt::layer().with_writer(std::io::stderr)))
        .try_init();
}

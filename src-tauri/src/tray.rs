//! The main window, and the icon that keeps clipping within reach once that window is closed.
use crate::recorder::{self, Status};
use crate::state::Core;
use crate::{commands, identity};
use anyhow::Result;
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewWindowBuilder};

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
/// Started by Windows rather than by you, so without a window.
pub const QUIET: &str = "--tray";

/// Brings the window forward, making a new one if it was closed. A closed window is really gone, so it uses no memory while you play.
pub fn show_window(app: &AppHandle) {
    let app = app.clone();
    // Windows cannot create a window from inside its own event handlers, so this always happens elsewhere.
    std::thread::spawn(move || {
        if let Some(w) = app.get_webview_window("main") {
            let _ = (w.unminimize(), w.show(), w.set_focus());
            return;
        }
        let made = app.config().app.windows.first().map(|c| WebviewWindowBuilder::from_config(&app, c).and_then(|b| b.build()));
        match made {
            Some(Ok(_)) => {
                if let Some(core) = app.try_state::<Arc<Core>>() {
                    identity::apply(&core);
                }
            }
            Some(Err(e)) => tracing::error!("the window could not be opened: {e}"),
            None => {}
        }
    });
}

/// Whether closing the window should leave the app running.
pub fn stays(app: &AppHandle) -> bool {
    app.try_state::<Arc<Core>>().is_some_and(|c| {
        let s = c.settings().clip;
        s.on && s.keep_running
    })
}

/// One "Save the last …" for each of your clip lengths, with its hotkey beside it.
fn menu(core: &Core) -> Result<Menu<tauri::Wry>> {
    let app = &core.app;
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let mut binds = core.settings().clip.binds;
    binds.sort_by_key(|b| b.seconds);
    binds.dedup_by_key(|b| b.seconds);
    let menu = Menu::new(app)?;
    let keys = |k: &str| if k.is_empty() { String::new() } else { format!("\t{}", recorder::keys_label(k)) };
    for b in binds {
        menu.append(&item(&format!("save:{}", b.seconds), &format!("Save the last {}{}", recorder::length(b.seconds), keys(&b.keys)))?)?;
    }
    let record = if recorder::is_recording(core) { "Stop recording" } else { "Start recording" };
    menu.append_items(&[&PredefinedMenuItem::separator(app)?, &item("record", &format!("{record}{}", keys(&core.settings().clip.record_keys)))?])?;
    menu.append_items(&[&PredefinedMenuItem::separator(app)?, &item("open", "Open")?, &item("off", "Turn off clipping")?, &item("quit", "Quit")?])?;
    Ok(menu)
}

/// Called when the hotkeys or lengths change, and when a recording starts or stops.
pub fn set_menu(core: &Core) {
    if let (Some(tray), Ok(menu)) = (core.app.tray_by_id("main"), menu(core)) {
        let _ = tray.set_menu(Some(menu));
    }
}

pub fn build(core: &Arc<Core>) -> Result<()> {
    let app = &core.app;
    let tray = TrayIconBuilder::with_id("main")
        .menu(&menu(core)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let Some(core) = app.try_state::<Arc<Core>>().map(|c| c.inner().clone()) else { return };
            let id = event.id().as_ref();
            if let Some(seconds) = id.strip_prefix("save:").and_then(|s| s.parse().ok()) {
                return recorder::save_in_background(&core, seconds);
            }
            match id {
                "record" => recorder::toggle_recording_in_background(&core),
                "open" => show_window(app),
                "off" => {
                    let mut s = core.settings();
                    s.clip.on = false;
                    if let Err(e) = commands::change_settings(&core, s) {
                        tracing::error!("clipping could not be turned off: {e:#}");
                    }
                    if app.get_webview_window("main").is_none() {
                        app.exit(0); // nothing left to do, and no other way to reach the app
                    }
                }
                _ => app.exit(0),
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_window(tray.app_handle());
            }
        })
        .build(app)?;
    tray.set_visible(false)?;
    Ok(())
}

/// Shown only while clipping is on.
pub fn refresh(core: &Core, status: &Status) {
    let Some(tray) = core.app.tray_by_id("main") else { return };
    let app = core.settings().app_name;
    let text = match (status.state, &status.name) {
        ("clipping", Some(n)) if recorder::is_recording(core) => format!("{app}: recording {n}"),
        ("clipping", Some(n)) => format!("{app}: clipping {n}"),
        ("waiting", Some(n)) => format!("{app}: waiting for {n}"),
        ("waiting", None) => format!("{app}: waiting for a game"),
        ("problem", _) => format!("{app}: clipping has a problem"),
        _ => app,
    };
    let text: String = text.chars().take(120).collect(); // Windows' limit
    let _ = tray.set_icon(identity::tray_icon(core));
    let _ = tray.set_tooltip(Some(text));
    let _ = tray.set_visible(status.state != "off");
}

/// Windows' own list of programs to start is the only record of this, so it is always true.
pub fn starts_with_windows() -> bool {
    windows_registry::CURRENT_USER.open(RUN).and_then(|k| k.get_string(recorder::RECORDER)).is_ok()
}

pub fn set_starts_with_windows(on: bool) -> Result<()> {
    let key = windows_registry::CURRENT_USER.create(RUN)?;
    if on {
        key.set_string(recorder::RECORDER, format!("\"{}\" {QUIET}", std::env::current_exe()?.display()))?;
    } else if starts_with_windows() {
        key.remove_value(recorder::RECORDER)?;
    }
    Ok(())
}

//! Updates: MEGAN asks GitHub whether there's a newer release. When it opens it installs one by itself, unless you've
//! turned that off; later on it only says there's one, so it never closes while you're clipping.
//!
//! The newest release carries a `latest.json` naming its version and installer, with a signature made by
//! the key the release was built with. The installer is only run if that signature matches the public key
//! built into this app, so nobody else can hand MEGAN an "update". Nothing about you or your clips is sent.
use crate::db::now_ms;
use crate::state::{lock, Core};
use anyhow::{anyhow, Context, Result};
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use tauri_plugin_updater::{Update, Updater, UpdaterExt};

/// How long after opening MEGAN looks for an update, and then how often while it stays open.
const FIRST_LOOK: Duration = Duration::from_secs(2);
/// An update tried this recently isn't tried by itself again, so one that won't install can't close MEGAN on every opening.
const RETRY_AFTER_MS: i64 = 6 * 60 * 60 * 1000;
const LOOK_EVERY: Duration = Duration::from_secs(12 * 60 * 60);

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
    pub checking: bool,
    pub checked_at: Option<i64>,
    pub available: Option<Available>,
    /// 0 to 1 while the update downloads, when the size is known.
    pub progress: Option<f64>,
    pub downloading: bool,
    pub installing: bool,
    /// MEGAN started this itself as it opened.
    pub automatic: bool,
    pub error: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

#[derive(Default)]
pub struct Updates {
    pub state: std::sync::Mutex<UpdateState>,
    found: std::sync::Mutex<Option<Update>>,
}

pub fn state(core: &Core) -> UpdateState {
    lock(&core.updates.state).clone()
}

/// Looks soon after MEGAN opens, then twice a day, unless you've turned that off. What it finds as MEGAN opens is
/// installed straight away; what it finds later waits for you, or for the next time MEGAN opens.
pub fn start(core: &Arc<Core>) {
    let core = core.clone();
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_LOOK);
        let mut opening = true;
        loop {
            if core.settings().check_updates {
                tauri::async_runtime::block_on(async {
                    check(&core).await;
                    if opening {
                        install_by_itself(&core).await;
                    }
                });
            }
            opening = false;
            std::thread::sleep(LOOK_EVERY);
        }
    });
}

/// Installs the update just found, if you've left that on, no game is in front, and this version hasn't already been
/// tried in the last few hours.
async fn install_by_itself(core: &Arc<Core>) {
    let Some(version) = lock(&core.updates.state).available.as_ref().map(|a| a.version.clone()) else { return };
    if !core.settings().auto_update {
        return;
    }
    if crate::recorder::in_a_game(core) {
        tracing::info!("MEGAN {version} waits: a game is open");
        return;
    }
    if crate::recorder::is_recording(core) {
        tracing::info!("MEGAN {version} waits: something is being recorded");
        return;
    }
    let tried = core.data.join("update-tried.txt");
    let before = std::fs::read_to_string(&tried).unwrap_or_default();
    if let Some((v, at)) = before.trim().split_once(' ') {
        if v == version && at.parse::<i64>().is_ok_and(|at| now_ms() - at < RETRY_AFTER_MS) {
            tracing::warn!("MEGAN {version} was already tried by itself recently, so it waits to be installed from Settings");
            return;
        }
    }
    let _ = std::fs::write(&tried, format!("{version} {}", now_ms()));
    tracing::info!("installing MEGAN {version} by itself");
    lock(&core.updates.state).automatic = true;
    let _ = tauri::Emitter::emit(&core.app, "updating", &version); // shown even before you've signed in
    if let Err(e) = install(core).await {
        tracing::warn!("MEGAN {version} didn't install by itself: {e:#}");
        let _ = tauri::Emitter::emit(&core.app, "updating", ""); // MEGAN stays open, so the notice goes
    }
}

fn updater(core: &Arc<Core>) -> Result<Updater> {
    let mut builder = core.app.updater_builder();
    // For testing against a copy of latest.json served from this PC.
    if let Some(url) = std::env::var("MEGAN_UPDATE_URL").ok().filter(|u| !u.is_empty()) {
        builder = builder.endpoints(vec![url.parse().context("MEGAN_UPDATE_URL is not a web address")?])?;
    }
    let c = core.clone();
    // The installer replaces MEGAN while it's closed, and the app ends without its usual goodbye, so say it here.
    builder = builder.on_before_exit(move || {
        tracing::info!("closing to install an update");
        crate::recorder::quit(&c);
        let _ = c.db.lock().execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    });
    Ok(builder.build()?)
}

/// Asks whether there's a newer MEGAN. Quietly does nothing if it's already looking or installing.
pub async fn check(core: &Arc<Core>) {
    {
        let mut s = lock(&core.updates.state);
        if s.checking || s.downloading || s.installing {
            return;
        }
        s.checking = true;
        s.error = None;
    }
    core.app_changed();
    let found = match updater(core) {
        Ok(u) => u.check().await.map_err(|e| anyhow!(e)),
        Err(e) => Err(e),
    };
    {
        let mut s = lock(&core.updates.state);
        s.checking = false;
        s.checked_at = Some(now_ms());
        match found {
            Ok(Some(update)) => {
                tracing::info!("MEGAN {} is available", update.version);
                s.available = Some(Available { version: update.version.clone(), notes: update.body.clone(), date: update.date.map(|d| d.date().to_string()) });
                *lock(&core.updates.found) = Some(update);
            }
            Ok(None) => {
                s.available = None;
                *lock(&core.updates.found) = None;
            }
            Err(e) => {
                tracing::warn!("couldn't check for updates: {e:#}");
                s.error = Some(readable(&e));
            }
        }
    }
    core.app_changed();
}

/// Downloads the update, checks its signature, then closes MEGAN and runs the installer, which opens MEGAN again.
pub async fn install(core: &Arc<Core>) -> Result<()> {
    let update = lock(&core.updates.found).clone().ok_or_else(|| anyhow!("There's no update to install. Check again."))?;
    {
        let mut s = lock(&core.updates.state);
        if s.downloading || s.installing {
            return Ok(());
        }
        s.downloading = true;
        s.progress = None;
        s.error = None;
    }
    core.app_changed();
    tracing::info!("downloading MEGAN {}", update.version);
    let got = std::sync::Mutex::new(0u64);
    let result = update
        .download(
            |chunk, total| {
                let mut got = lock(&got);
                *got += chunk as u64;
                lock(&core.updates.state).progress = total.filter(|&t| t > 0).map(|t| (*got as f64 / t as f64).min(1.0));
                core.app_changed();
            },
            || {},
        )
        .await;
    let bytes = match result {
        Ok(bytes) => bytes,
        Err(e) => {
            let e = anyhow!(e);
            tracing::warn!("the update didn't download: {e:#}");
            let words = readable(&e);
            let mut s = lock(&core.updates.state);
            s.downloading = false;
            s.error = Some(words.clone());
            drop(s);
            core.app_changed();
            return Err(anyhow!(words));
        }
    };
    {
        let mut s = lock(&core.updates.state);
        s.downloading = false;
        s.installing = true;
        s.progress = Some(1.0);
    }
    core.app_changed();
    // Lets the window show "Installing" before MEGAN closes.
    tokio_sleep(Duration::from_millis(600)).await;
    // On success this doesn't return: MEGAN closes and the installer takes over.
    if let Err(e) = update.install(bytes) {
        let e = anyhow!(e);
        tracing::error!("the update didn't install: {e:#}");
        let words = format!("The update didn't install: {}", readable(&e));
        let mut s = lock(&core.updates.state);
        s.installing = false;
        s.error = Some(words.clone());
        drop(s);
        core.app_changed();
        return Err(anyhow!(words));
    }
    Ok(())
}

async fn tokio_sleep(d: Duration) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d)).await;
}

/// The updater's errors, in words someone can act on.
fn readable(e: &anyhow::Error) -> String {
    let text = format!("{e:#}");
    let lower = text.to_lowercase();
    if lower.contains("signature") {
        "The download wasn't signed by MEGAN's key, so it wasn't installed.".into()
    } else if lower.contains("dns") || lower.contains("connect") || lower.contains("timed out") || lower.contains("network") || lower.contains("error sending request") {
        "Couldn't reach GitHub. Check your internet connection.".into()
    } else if lower.contains("404") || lower.contains("could not fetch a valid release json") {
        "Couldn't find update details on GitHub.".into()
    } else {
        text
    }
}

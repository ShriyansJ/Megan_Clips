//! Turning what is held in memory into a file in your library.
use super::{compress, video};
use crate::media::Tools;
use crate::db;
use crate::state::{lock, Core};
use anyhow::{Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    path: Option<PathBuf>,
    name: String,
    seconds: f64,
    /// Size on disk, after compressing.
    bytes: u64,
    error: Option<String>,
}

/// Saves the last `seconds`, or as much as there is.
pub fn save_in_background(core: &Arc<Core>, seconds: u32) {
    {
        let mut last = lock(&core.recorder.pressed);
        if last.is_some_and(|t| t.elapsed() < Duration::from_millis(700)) {
            return; // a bounced or held key
        }
        *last = Some(Instant::now());
    }
    let core = core.clone();
    std::thread::spawn(move || {
        let saved = save(&core, seconds).unwrap_or_else(|e| {
            tracing::warn!("clip not saved: {e:#}");
            chime(&core, false);
            if core.settings().clip.notice {
                super::notice::show("Clip not saved", &format!("{e:#}"), false);
            }
            Saved { path: None, name: String::new(), seconds: 0.0, bytes: 0, error: Some(format!("{e:#}")) }
        });
        let _ = core.app.emit("clip-saved", &saved);
    });
}

fn save(core: &Arc<Core>, seconds: u32) -> Result<Saved> {
    static ONE_AT_A_TIME: Mutex<u64> = Mutex::new(0);
    let pressed = chrono::Local::now();
    let (buffer, name, window) = {
        let current = lock(&core.recorder.session).as_ref().map(|s| s.held());
        let last = || lock(&core.recorder.last).as_ref().filter(|(at, _)| at.elapsed() < super::LINGER).map(|(_, held)| held.clone());
        current.or_else(last).context("Nothing is being clipped right now")?
    };
    let tools = core.tools().context("FFmpeg is needed to save clips, and wasn't found")?;
    std::thread::sleep(Duration::from_millis(150)); // let the frames up to the key press finish encoding
    let mut clip = lock(&buffer).take(i64::from(seconds)).context("Clipping has only just started. Try again in a second")?;
    clip.mic_volume = core.settings().clip.mic_volume as f32 / 100.0;
    chime(core, true); // as soon as the moment is safe, not when the file is done
    if core.settings().clip.notice {
        let what = if window { format!(" of {name}") } else { String::new() };
        super::notice::show("Clip saved", &format!("The last {}{what}", super::length(clip.seconds().round() as u32)), true);
    }
    let folder = ensure_folder(core)?;
    let mut turn = lock(&ONE_AT_A_TIME);
    *turn += 1;
    let stem = format!("{} {}", file_name(&name), pressed.format("%Y-%m-%d %H-%M-%S"));
    let name_for = |i: u32| folder.join(if i == 1 { format!("{stem}.mp4") } else { format!("{stem} ({i}).mp4") });
    let dest = (1..).map(name_for).find(|p| !p.exists()).unwrap(); // never over an existing file
    let age = chrono::Duration::microseconds((video::now() - clip.began) / 10);
    let (scratch, seconds, began) = (core.cache.join("tmp").join(format!("clip-{turn}")), clip.seconds(), chrono::Utc::now() - age);
    let mbps = core.settings().clip.compress;
    if mbps == 0 {
        clip.save(&tools, &scratch, &dest, &name, window, began)?;
    } else {
        // The full-size clip stays in MEGAN's own scratch folder; only the finished one goes in your clips folder.
        let full = scratch.join("full.mp4");
        clip.save(&tools, &scratch, &full, &name, window, began)?;
        drop(clip); // frees its share of the memory while the smaller copy is made
        let result = smaller(&tools, &full, &dest, mbps);
        let _ = std::fs::remove_file(&full);
        result?;
    }
    let bytes = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    tracing::info!("saved {seconds:.1} s, {} KB, to {}", bytes / 1024, dest.display());
    crate::library::scan_in_background(core);
    Ok(Saved { path: Some(dest), name, seconds, bytes, error: None })
}

/// Puts a compressed copy of `full` at `dest`, or `full` itself if compressing fails or doesn't help.
fn smaller(tools: &Tools, full: &Path, dest: &Path, mbps: u32) -> Result<()> {
    let part = dest.with_extension("part.mp4");
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(u64::MAX);
    match compress::compress(tools, full, &part, mbps) {
        Ok(()) if size(&part) < size(full) / 20 * 19 => return std::fs::rename(&part, dest).context("the clip could not be saved in your clips folder"),
        Ok(()) => tracing::info!("compressing didn't make the clip smaller, so it's kept as recorded"),
        Err(e) => tracing::warn!("clip kept full size: {e:#}"),
    }
    let _ = std::fs::remove_file(&part); // only ever our own unfinished file
    std::fs::copy(full, &part).context("there was no room to save the clip")?;
    std::fs::rename(&part, dest).context("the clip could not be saved in your clips folder")
}

/// Window titles can hold anything; file names cannot.
pub(super) fn file_name(title: &str) -> String {
    let clean: String = title.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    let short: String = clean.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
    let short = short.trim_matches(|c: char| c == '.' || c == ' ');
    if short.is_empty() {
        "Clip".into()
    } else {
        short.into()
    }
}

pub fn folder(core: &Core) -> PathBuf {
    core.settings().clip.folder.map(PathBuf::from).unwrap_or_else(|| {
        core.app.path().video_dir().or_else(|_| core.app.path().home_dir()).unwrap_or_else(|_| core.data.clone()).join("MEGAN Clips")
    })
}

/// Makes the clips folder and puts it in the library, so new clips turn up by themselves.
pub fn ensure_folder(core: &Arc<Core>) -> Result<PathBuf> {
    let dir = folder(core);
    std::fs::create_dir_all(&dir).with_context(|| format!("the clips folder {} could not be used", dir.display()))?;
    let covered = db::folders(&core.db.lock())?.iter().any(|f| f.enabled && is_inside(&dir, Path::new(&f.path)));
    if !covered {
        crate::library::add_folders(core, &[dir.to_string_lossy().into_owned()])?;
    }
    Ok(dir)
}

pub(super) fn is_inside(dir: &Path, root: &Path) -> bool {
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    lower(dir).starts_with(lower(root))
}

/// Two soft notes: going up for a saved clip, down if it didn't work.
fn chime(core: &Core, good: bool) {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    static SOUNDS: OnceLock<[Vec<u8>; 2]> = OnceLock::new();
    if !core.settings().clip.chime {
        return;
    }
    let sounds = SOUNDS.get_or_init(|| [wav([392.0, 294.0]), wav([784.0, 1175.0])]);
    // SAFETY: the sound lives as long as the program, as playing it in the background needs.
    unsafe {
        let _ = PlaySoundW(windows::core::PCWSTR(sounds[usize::from(good)].as_ptr() as _), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

fn wav(notes: [f32; 2]) -> Vec<u8> {
    const RATE: u32 = 48_000;
    let each = RATE as usize * 11 / 100;
    let total = each * 4; // the second note rings on
    let mut out = Vec::with_capacity(44 + total * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + total as u32 * 2).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(b"\x02\0\x10\0data");
    out.extend_from_slice(&(total as u32 * 2).to_le_bytes());
    for i in 0..total {
        let note = |k: usize| {
            let t = i.checked_sub(k * each).map_or(0.0, |s| s as f32 / RATE as f32);
            (t * notes[k] * std::f32::consts::TAU).sin() * (-t * 16.0).exp() * (t * 400.0).min(1.0)
        };
        out.extend_from_slice(&(((note(0) + note(1)) * 5500.0) as i16).to_le_bytes());
    }
    out
}

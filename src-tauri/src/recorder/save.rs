//! Turning what is held in memory into a file in your library.
use super::{compress, video};
use crate::media::Tools;
use crate::db;
use crate::state::{lock, Core};
use anyhow::{Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Saved {
    path: Option<PathBuf>,
    name: String,
    seconds: f64,
    /// Size on disk for now, at full size if it's about to be made smaller.
    bytes: u64,
    shrinking: bool,
    error: Option<String>,
    /// A recording you started and stopped, rather than a clip of the last moments.
    recording: bool,
}

/// One clip made smaller at a time, so they never compete for the graphics card's encoder. Recordings take their own
/// turns, so a long one never holds up the clip you save straight after it. Neither holds up saving.
static CLIPS: Mutex<()> = Mutex::new(());
static RECORDINGS: Mutex<()> = Mutex::new(());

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
        let (saved, rest) = save(&core, seconds).inspect(|_| crate::presence::clip_saved(&core)).unwrap_or_else(|e| {
            tracing::warn!("clip not saved: {e:#}");
            chime(&core, false);
            if core.settings().clip.notice {
                let why = format!("{e:#}"); // the card has one line; the window shows all of it
                super::notice::show("Clip not saved", if why.chars().count() > 44 { "Open MEGAN to see why" } else { &why }, false);
            }
            (Saved { path: None, name: String::new(), seconds: 0.0, bytes: 0, shrinking: false, error: Some(format!("{e:#}")), recording: false }, None)
        });
        let _ = core.app.emit("clip-saved", &saved);
        if let Some(rest) = rest {
            rest.finish(&core);
        }
    });
}

fn save(core: &Arc<Core>, seconds: u32) -> Result<(Saved, Option<Rest>)> {
    let pressed = chrono::Local::now();
    let (buffer, name, window) = {
        let current = lock(&core.recorder.session).as_ref().map(|s| s.held());
        let last = || lock(&core.recorder.last).as_ref().filter(|(at, _)| at.elapsed() < super::LINGER).map(|(_, held)| held.clone());
        current.or_else(last).context("Nothing is being clipped right now")?
    };
    let tools = core.tools_to("save clips")?;
    std::thread::sleep(Duration::from_millis(150)); // let the frames up to the key press finish encoding
    let mut clip = lock(&buffer).take(i64::from(seconds)).context("Clipping has only just started. Try again in a second")?;
    clip.mic_volume = core.settings().clip.mic_volume as f32 / 100.0;
    let folder = ensure_folder(core)?; // before saying it's saved
    chime(core, true); // as soon as the moment is safe, not when the file is done
    if core.settings().clip.notice {
        let what = if window { format!(" of {name}") } else { String::new() };
        super::notice::show("Clip saved", &format!("The last {}{what}", super::length(clip.seconds().round() as u32)), true);
    }
    write(core, &tools, clip, &folder, &name, window, pressed, core.settings().clip.compress, false, Some(super::Pending::new(core)))
}

/// Saves a recording that has just been stopped: everything from where it started. `pending` is held until it's safely
/// in your clips folder. Without one, MEGAN is closing, so it's saved as recorded rather than spending minutes making
/// it smaller.
pub(super) fn save_recording(core: &Arc<Core>, rec: super::Recording, pending: Option<super::Pending>) -> Result<(Saved, Option<Rest>)> {
    let quitting = pending.is_none();
    let super::Recording { held: (buffer, name, window), from, began } = rec;
    let tools = core.tools_to("save recordings")?;
    if !quitting {
        std::thread::sleep(Duration::from_millis(150)); // let the frames up to the key press finish encoding
    }
    let clip = {
        let mut b = lock(&buffer);
        let clip = b.take_since(from);
        b.release(from); // the clip has what it needs; the buffer goes back to keeping only the last moments
        clip
    };
    let mut clip = clip.context("Nothing was recorded")?;
    clip.mic_volume = core.settings().clip.mic_volume as f32 / 100.0;
    // Kept apart from clips, in their own folder inside the clips folder, so the library is already watching it.
    let folder = ensure_folder(core)?.join(db::RECORDINGS);
    usable(&folder).map_err(|e| anyhow::anyhow!(why_not(&folder, &e)))?;
    let mbps = if quitting { 0 } else { core.settings().clip.compress };
    write(core, &tools, clip, &folder, &name, window, began, mbps, true, pending)
}

/// Says how saving a recording went: on the card in the corner, with the chime, and to the window.
/// `why` is why it stopped, if it stopped by itself. Then it's made smaller, which can take minutes.
pub(super) fn recording_saved(core: &Arc<Core>, result: Result<(Saved, Option<Rest>)>, why: Option<String>) {
    let s = core.settings().clip;
    let (saved, rest) = match result {
        Ok((saved, rest)) => {
            if s.notice {
                let what = if saved.name == "Screen" { "your screen".to_owned() } else { saved.name.clone() };
                super::notice::show(why.as_deref().unwrap_or("Recording saved"), &format!("{} of {what}", super::long_length(saved.seconds.round() as u32)), true);
            }
            (saved, rest)
        }
        Err(e) => {
            tracing::warn!("recording not saved: {e:#}");
            chime(core, false);
            if s.notice {
                let why = format!("{e:#}");
                super::notice::show("Recording not saved", if why.chars().count() > 44 { "Open MEGAN to see why" } else { &why }, false);
            }
            (Saved { path: None, name: String::new(), seconds: 0.0, bytes: 0, shrinking: false, error: Some(format!("The recording could not be saved: {e:#}")), recording: true }, None)
        }
    };
    let _ = core.app.emit("clip-saved", &saved);
    if let Some(rest) = rest {
        rest.finish(core);
    }
}

/// Puts a clip or recording in your clips folder and library at full size, named after what it's of and when it began.
/// That's quick, so it's there to watch within a second or so and safe even if MEGAN closes. Making its thumbnail, and
/// making it smaller if `mbps` isn't 0, is left to `Rest::finish`.
/// MEGAN doesn't close until `pending` is let go of, once the file is safely in the folder.
#[allow(clippy::too_many_arguments)]
fn write(core: &Arc<Core>, tools: &Tools, clip: super::buffer::Clip, folder: &Path, name: &str, window: bool, at: chrono::DateTime<chrono::Local>, mbps: u32, recording: bool, pending: Option<super::Pending>) -> Result<(Saved, Option<Rest>)> {
    static TURN: AtomicU64 = AtomicU64::new(0);
    /// Choosing a free name and taking it, one at a time.
    static NAMING: Mutex<()> = Mutex::new(());
    let turn = TURN.fetch_add(1, Ordering::Relaxed);
    let stem = format!("{} {}", file_name(name), at.format("%Y-%m-%d %H-%M-%S"));
    let name_for = |i: u32| folder.join(if i == 1 { format!("{stem}.mp4") } else { format!("{stem} ({i}).mp4") });
    let free = || (1..).map(name_for).find(|p| !p.exists()).unwrap(); // never over an existing file
    let age = chrono::Duration::microseconds((video::now() - clip.began) / 10);
    let (scratch, seconds, began) = (core.cache.join("tmp").join(format!("clip-{turn}")), clip.seconds(), chrono::Utc::now() - age);
    // A clip is made smaller from a copy in MEGAN's own scratch folder, so the one in your clips folder isn't in use and
    // can be renamed or deleted meanwhile. A recording can be tens of gigabytes, so there's only ever the one of it.
    let (dest, full) = if mbps == 0 || recording {
        let _one = (!recording).then(|| lock(&NAMING)); // a recording can take a while, and has its own folder
        let dest = free();
        crate::media::promptly(|| clip.save(tools, &scratch, &dest, name, window, began))?;
        (dest.clone(), dest)
    } else {
        let full = scratch.join("full.mp4");
        crate::media::promptly(|| clip.save(tools, &scratch, &full, name, window, began))?;
        let _one = lock(&NAMING);
        let dest = free();
        let part = dest.with_extension("part.mp4");
        let copied = std::fs::copy(&full, &part).and_then(|_| std::fs::rename(&part, &dest));
        if let Err(e) = copied {
            let _ = std::fs::remove_file(&part); // only ever our own unfinished file
            let _ = std::fs::remove_dir_all(&scratch);
            return Err(anyhow::anyhow!(why_not(folder, &e)));
        }
        (dest, full)
    };
    drop((clip, pending)); // its share of the memory and the cache can go now, and MEGAN could close safely
    let bytes = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    tracing::info!("saved {seconds:.1} s, {} KB, to {} in {} ms", bytes / 1024, dest.display(), (chrono::Local::now() - at).num_milliseconds());
    let rest = match crate::library::add_saved(core, &dest) {
        Ok(id) => Some(Rest { id, tools: tools.clone(), full, scratch, bytes, mbps, recording }),
        Err(e) => {
            tracing::warn!("{} isn't in the library yet, so it's looked for instead: {e:#}", dest.display());
            let _ = std::fs::remove_dir_all(&scratch);
            crate::library::scan_in_background(core);
            None
        }
    };
    let shrinking = rest.is_some() && mbps > 0;
    Ok((Saved { path: Some(dest), name: name.to_owned(), seconds, bytes, shrinking, error: None, recording }, rest))
}

/// What's left to do for a clip or recording that's already in your library at full size.
pub(super) struct Rest {
    id: i64,
    tools: Tools,
    /// The full-size file to read: a clip's copy in `scratch`, or a recording itself.
    full: PathBuf,
    scratch: PathBuf,
    bytes: u64,
    mbps: u32,
    recording: bool,
}

impl Rest {
    fn finish(self, core: &Arc<Core>) {
        let quitting = || core.recorder.quit.load(Ordering::Relaxed);
        if !quitting() {
            crate::queue::index_now(core, self.id); // you've just made it, so its thumbnail doesn't wait for your game
        }
        if self.mbps > 0 && !quitting() {
            if let Err(e) = self.shrink(core) {
                tracing::warn!("kept full size: {e:#}");
            }
        }
        let _ = std::fs::remove_dir_all(&self.scratch); // only ever our own copies
    }

    /// Puts a smaller copy in its place, or leaves it as it is if that can't be made or doesn't help.
    fn shrink(&self, core: &Core) -> Result<()> {
        std::fs::create_dir_all(&self.scratch)?;
        let small = self.scratch.join("small.mp4");
        {
            let _turn = lock(if self.recording { &RECORDINGS } else { &CLIPS });
            compress::compress(&self.tools, &self.full, &small, self.mbps)?;
        }
        if std::fs::metadata(&small)?.len() >= self.bytes / 20 * 19 {
            tracing::info!("compressing didn't make it smaller, so it's kept as recorded");
            return Ok(());
        }
        let probe = crate::media::probe(&self.tools, &small)?;
        crate::library::put_smaller(core, self.id, self.bytes, &small, &probe)
    }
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

/// Where clips go: the folder you chose, or else `Videos\MEGAN Clips`.
pub fn folder(core: &Core) -> PathBuf {
    core.settings().clip.folder.map(PathBuf::from).unwrap_or_else(|| default_folders(core, "MEGAN Clips")[0].clone())
}

/// Where MEGAN makes a folder of its own, best first. Windows Security's Controlled folder access often guards
/// Videos (it reports the block as "file not found"), but not your user folder, so that comes next.
pub fn default_folders(core: &Core, name: &str) -> Vec<PathBuf> {
    let path = core.app.path();
    let mut out: Vec<PathBuf> = [path.video_dir(), path.home_dir()].into_iter().flatten().map(|d| d.join(name)).collect();
    out.push(core.data.join(name)); // MEGAN's own folder is always writable
    out.dedup();
    out
}

/// The first of `folders` that MEGAN can make and write in, with why the first choice couldn't be used.
pub fn first_usable(folders: &[PathBuf]) -> Result<(PathBuf, Option<String>)> {
    let mut first_problem = None;
    for dir in folders {
        match usable(dir) {
            Ok(()) => return Ok((dir.clone(), first_problem)),
            Err(e) => {
                tracing::warn!("{} can't be used: {e}", dir.display());
                first_problem.get_or_insert_with(|| why_not(dir, &e));
            }
        }
    }
    Err(anyhow::anyhow!(first_problem.unwrap_or_else(|| "there's nowhere to save".into())))
}

/// Makes `dir` if needed and checks a file can really be written there, once per folder each run.
pub fn usable(dir: &Path) -> std::io::Result<()> {
    static CHECKED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    if lock(&CHECKED).iter().any(|d| d == dir) {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    let probe = dir.join(format!(".megan-check-{}", std::process::id()));
    std::fs::OpenOptions::new().write(true).create(true).truncate(true).open(&probe)?;
    let _ = std::fs::remove_file(&probe); // only ever our own empty file
    lock(&CHECKED).push(dir.to_owned());
    Ok(())
}

/// What to tell you when `dir` can't be written to.
pub fn why_not(dir: &Path, e: &std::io::Error) -> String {
    match e.raw_os_error() {
        // Windows Security's Controlled folder access gives "file not found" or "access denied".
        Some(2 | 3 | 5) => format!(
            "Windows won't let MEGAN save in {}. If Controlled folder access is on in Windows Security, allow MEGAN under Virus & threat protection > Ransomware protection, or choose another folder in Clip Settings",
            dir.display()
        ),
        Some(39 | 112) => format!("{} is full. Free up some space or choose another folder in Clip Settings", dir.display()),
        _ => format!("{} can't be used ({e}). Choose another folder in Clip Settings", dir.display()),
    }
}

/// Makes the clips folder and puts it in the library, so new clips turn up by themselves. If you haven't chosen a
/// folder and `Videos\MEGAN Clips` can't be written to, one in your user folder is used and remembered instead.
pub fn ensure_folder(core: &Arc<Core>) -> Result<PathBuf> {
    let dir = match core.settings().clip.folder.map(PathBuf::from) {
        Some(chosen) => {
            usable(&chosen).map_err(|e| anyhow::anyhow!(why_not(&chosen, &e)))?;
            chosen
        }
        None => {
            let (dir, problem) = first_usable(&default_folders(core, "MEGAN Clips"))?;
            if let Some(problem) = problem {
                tracing::info!("saving clips in {} instead: {problem}", dir.display());
                remember_folder(core, &dir)?;
            }
            dir
        }
    };
    let covered = db::folders(&core.db.lock())?.iter().any(|f| f.enabled && is_inside(&dir, Path::new(&f.path)));
    if !covered {
        crate::library::add_folders(core, &[dir.to_string_lossy().into_owned()])?;
    }
    Ok(dir)
}

/// Keeps the folder clips went to, so they don't move if Videos becomes writable later, and Clip Settings shows it.
fn remember_folder(core: &Core, dir: &Path) -> Result<()> {
    let mut settings = core.settings();
    settings.clip.folder = Some(dir.to_string_lossy().into_owned());
    settings.save(&core.db.lock())?;
    *core.settings.write().unwrap_or_else(|e| e.into_inner()) = settings;
    core.app_changed();
    Ok(())
}

pub fn is_inside(dir: &Path, root: &Path) -> bool {
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    lower(dir).starts_with(lower(root))
}

/// Two soft notes: going up for a saved clip, down if it didn't work.
pub(super) fn chime(core: &Core, good: bool) {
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

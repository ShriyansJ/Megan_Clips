//! Gets FFmpeg for you when this PC doesn't have it, so nobody has to open a terminal.
//!
//! One fixed build, from the same publisher winget uses, is downloaded from GitHub, checked against its SHA-256 and
//! unpacked into MEGAN's own folder. A copy you already have, or a folder you chose, always comes first.
use crate::ai::model::fetch;
use crate::media::{self, Tools};
use crate::state::{lock, Core};
use anyhow::{Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

const URL: &str = "https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip";
const SIZE: u64 = 119_467_219;
const SHA: &str = "b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd";
/// What MEGAN needs out of it. FFmpeg itself goes last: it's the one that's looked for, so finding it means both are there.
const FILES: [&str; 2] = ["ffprobe.exe", "ffmpeg.exe"];
/// When MEGAN starts with Windows the network may not be up yet, so the first try isn't the only one.
const TRY_AGAIN: [Duration; 3] = [Duration::from_secs(15), Duration::from_secs(60), Duration::from_secs(300)];

#[derive(Clone, Debug, Default, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Setup {
    #[default]
    Idle,
    Downloading { done: u64, total: u64 },
    Unpacking,
    Failed { message: String },
}

impl Setup {
    pub fn working(&self) -> bool {
        matches!(self, Self::Downloading { .. } | Self::Unpacking)
    }
}

pub fn dir(data: &Path) -> PathBuf {
    data.join("ffmpeg")
}

/// Yours if you have one, otherwise the one MEGAN downloaded.
pub fn find(data: &Path, configured: Option<&str>) -> Option<Tools> {
    media::find_tools(configured).or_else(|| media::tools_in(&dir(data)))
}

/// Looks again. A download still going on is stopped if it's no longer needed.
pub fn look(core: &Core) -> bool {
    let found = find(&core.data, core.settings().ffmpeg_dir.as_deref());
    let ok = found.is_some();
    *core.tools.write().unwrap_or_else(|e| e.into_inner()) = found;
    if ok {
        core.cancel_ffmpeg.store(true, Ordering::Relaxed);
    }
    core.app_changed();
    core.notify_workers();
    ok
}

/// Downloads FFmpeg unless it's here already. `automatic` is MEGAN starting, rather than you asking, and tries again by
/// itself if it can't get through.
pub fn set_up(core: &Arc<Core>, automatic: bool) {
    if core.tools().is_some() || !begin(core, |s| !s.working()) {
        return;
    }
    let core = core.clone();
    std::thread::spawn(move || {
        let mut waits = TRY_AGAIN.iter().filter(|_| automatic);
        loop {
            let result = install(&core);
            let cancelled = core.cancel_ffmpeg.load(Ordering::Relaxed);
            *lock(&core.ffmpeg_setup) = match result {
                Ok(()) => Setup::Idle,
                Err(_) if cancelled => Setup::Idle,
                Err(e) => {
                    tracing::warn!("FFmpeg could not be set up: {e:#}");
                    Setup::Failed { message: e.to_string() } // the log has the rest, in Windows' words
                }
            };
            core.app_changed();
            if !matches!(*lock(&core.ffmpeg_setup), Setup::Failed { .. }) {
                return;
            }
            let Some(wait) = waits.next() else { return };
            std::thread::sleep(*wait);
            // You may have clicked Try again, or installed it yourself, in the meantime.
            if core.tools().is_some() || !begin(&core, |s| matches!(s, Setup::Failed { .. })) {
                return;
            }
        }
    });
}

/// Takes the job on, if `free` says nobody else has it.
fn begin(core: &Core, free: impl Fn(&Setup) -> bool) -> bool {
    let mut setup = lock(&core.ffmpeg_setup);
    if !free(&setup) {
        return false;
    }
    *setup = Setup::Downloading { done: 0, total: SIZE };
    core.cancel_ffmpeg.store(false, Ordering::Relaxed);
    core.app_changed();
    true
}

fn install(core: &Core) -> Result<()> {
    let to = dir(&core.data);
    std::fs::create_dir_all(&to).context("couldn't make a folder for FFmpeg")?;
    let zip = to.join("download.zip");
    fetch(URL, &zip, SIZE, SHA, &core.cancel_ffmpeg, |done| {
        *lock(&core.ffmpeg_setup) = Setup::Downloading { done, total: SIZE };
        core.app_changed();
    })?;
    *lock(&core.ffmpeg_setup) = Setup::Unpacking;
    core.app_changed();
    let unpacked = unpack(&zip, &to);
    let _ = std::fs::remove_file(&zip); // a hundred megabytes nobody needs again
    unpacked?;
    anyhow::ensure!(look(core), "it was downloaded, but Windows wouldn't run it");
    tracing::info!("FFmpeg set up in {}", to.display());
    Ok(())
}

fn unpack(zip: &Path, to: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(zip)?)).context("the download couldn't be opened")?;
    for name in FILES {
        let end = format!("/bin/{name}");
        let at = (0..zip.len()).find(|i| zip.name_for_index(*i).is_some_and(|n| n.is_ok_and(|n| n.ends_with(&end)))).with_context(|| format!("{name} wasn't in the download"))?;
        let part = to.join(format!("{name}.part"));
        let mut out = std::fs::File::create(&part)?;
        std::io::copy(&mut zip.by_index(at)?, &mut out).with_context(|| format!("couldn't unpack {name}"))?;
        out.sync_all()?;
        drop(out);
        put(&part, &to.join(name)).with_context(|| format!("couldn't put {name} in place"))?;
    }
    Ok(())
}

/// Antivirus likes to hold a new program open for a moment, so this gives it a while to let go.
fn put(part: &Path, dest: &Path) -> std::io::Result<()> {
    for _ in 0..60 {
        if std::fs::rename(part, dest).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    std::fs::rename(part, dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_of(path: &Path, files: &[&str]) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for f in files {
            z.start_file(*f, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(f.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn only_the_two_programs_are_unpacked() {
        let dir = std::env::temp_dir().join(format!("megan-ffmpeg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (zip, out) = (dir.join("a.zip"), dir.join("out"));
        std::fs::create_dir_all(&out).unwrap();
        zip_of(&zip, &["x/LICENSE", "x/bin/ffmpeg.exe", "x/bin/ffplay.exe", "x/bin/ffprobe.exe"]);
        unpack(&zip, &out).unwrap();
        let mut names: Vec<_> = std::fs::read_dir(&out).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, ["ffmpeg.exe", "ffprobe.exe"]);
        assert_eq!(std::fs::read_to_string(out.join("ffprobe.exe")).unwrap(), "x/bin/ffprobe.exe");

        zip_of(&zip, &["x/bin/ffprobe.exe"]);
        assert!(unpack(&zip, &out).unwrap_err().to_string().contains("ffmpeg.exe wasn't in the download"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

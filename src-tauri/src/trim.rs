//! Saving part of a clip as a new clip. The original is only ever read; the copy goes in the clips folder.
use crate::recorder::{self, compress};
use crate::state::Core;
use crate::{db, library, media};
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The shortest part worth keeping, in seconds.
pub const SHORTEST: f64 = 0.5;

pub fn trim(core: &Arc<Core>, id: i64, start: f64, end: f64) -> Result<PathBuf> {
    let src = db::clip_path(&core.db.lock(), id)?;
    let tools = core.tools().context("FFmpeg is needed to trim clips, and wasn't found")?;
    let before = media::probe(&tools, &src)?;
    let (start, end) = (start.max(0.0), end.min(before.duration));
    if !(end - start >= SHORTEST) {
        bail!("Choose at least half a second to keep");
    }
    let folder = recorder::ensure_folder(core)?;
    let dest = free_name(&folder, &stem(&src));
    let part = dest.with_extension("part.mp4");
    // Close to the original's quality: its own bitrate, a little extra for being encoded again.
    let video = before.bitrate.unwrap_or(8_000_000) as f64 - 192_000.0 * before.audio_tracks as f64;
    let rate = (video * 1.15).clamp(1_500_000.0, 60_000_000.0) as u64;
    let result = compress::encode(&tools, &src, &before, &part, rate, Some((start, end))).and_then(|()| Ok(std::fs::rename(&part, &dest)?));
    if let Err(e) = result {
        let _ = std::fs::remove_file(&part); // only ever our own unfinished file
        return Err(e.context("The trimmed copy could not be made"));
    }
    tracing::info!("trimmed {:.2}–{:.2} s of {} to {}", start, end, src.display(), dest.display());
    library::scan_in_background(core);
    Ok(dest)
}

/// "VALORANT 2025-04-21 16-24-17 compressed.mp4" becomes "VALORANT 2025-04-21 16-24-17 trimmed".
fn stem(src: &Path) -> String {
    let file = src.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let name = file.rfind('.').map_or(file.as_str(), |dot| &file[..dot]); // ".mp4" alone has no name at all
    let name = name.trim_end_matches(" compressed").trim_end_matches(" trimmed").trim();
    format!("{} trimmed", if name.is_empty() { "Clip" } else { name })
}

/// Never over an existing file.
fn free_name(folder: &Path, stem: &str) -> PathBuf {
    (1..).map(|i| folder.join(if i == 1 { format!("{stem}.mp4") } else { format!("{stem} ({i}).mp4") })).find(|p| !p.exists()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trimmed_copies_are_named_after_the_original() {
        assert_eq!(stem(Path::new("C:/v/VALORANT 2025-04-21 16-24-17 compressed.mp4")), "VALORANT 2025-04-21 16-24-17 trimmed");
        assert_eq!(stem(Path::new("C:/v/ace trimmed.mp4")), "ace trimmed"); // trimming a trim doesn't stack up words
        assert_eq!(stem(Path::new("C:/v/.mp4")), "Clip trimmed");
    }
}

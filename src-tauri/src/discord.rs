//! Copies of clips small enough to post on Discord: 10 MB without Nitro, 50 MB with Nitro Basic, 500 MB with Nitro.
//!
//! The picture is H.264, which Discord plays inside the chat on every device (HEVC often won't play there).
//! The original is only ever read. Copies go in `Videos\MEGAN for Discord` (or your user folder, if Windows won't
//! let MEGAN write in Videos), outside your clips folders, so they don't turn up in the library twice.
use crate::media::{self, Probe, Tools};
use crate::state::Core;
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::Emitter;

pub const LIMITS_MB: [u32; 3] = [10, 50, 500];
/// Discord counts a megabyte as a million bytes. A little is kept back for the MP4's own bookkeeping.
const MB: f64 = 1_000_000.0;
const USE_OF_LIMIT: f64 = 0.95;
/// Below this the picture turns to mush, so we'd rather say "trim it" than make something unwatchable.
const LOWEST_VIDEO: f64 = 250_000.0;
/// Bits per pixel per frame that still look clean for game footage in H.264.
const CLEAN: f64 = 0.05;
const HEIGHTS: [i64; 6] = [1080, 720, 540, 480, 360, 270];

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub limit_mb: u32,
    pub seconds: f64,
    pub width: i64,
    pub height: i64,
    pub fps: f64,
    pub video_bps: u64,
    pub audio_bps: u64,
    /// Whether this length can look decent at this size.
    pub fits: bool,
    /// The longest part that would still look decent at this size.
    pub longest_seconds: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    pub path: PathBuf,
    pub bytes: u64,
    pub width: i64,
    pub height: i64,
    pub fps: f64,
    pub seconds: f64,
    /// Whether it's on the clipboard, ready to paste into Discord.
    pub copied: bool,
}

/// Picks the biggest picture, then the smoothest frame rate, that the size allows.
pub fn plan(src: &Probe, seconds: f64, limit_mb: u32) -> Plan {
    let seconds = seconds.max(0.1);
    let budget = f64::from(limit_mb) * MB * 8.0 * USE_OF_LIMIT;
    let total = budget / seconds;
    let audio = match (src.audio_tracks, total) {
        (0, _) => 0.0,
        (_, t) if t > 2_000_000.0 => 128_000.0,
        (_, t) if t > 800_000.0 => 96_000.0,
        _ => 64_000.0,
    };
    let mut video = total - audio;
    let src_fps = if src.fps > 0.0 { src.fps.min(60.0) } else { 30.0 };
    let src_h = src.height.max(2);
    let mut heights: Vec<i64> = HEIGHTS.iter().copied().filter(|&h| h < src_h).collect();
    heights.insert(0, src_h.min(if limit_mb >= 500 { 2160 } else { 1080 }));
    let mut rates = vec![src_fps];
    if src_fps > 31.0 {
        rates.push(30.0);
    }
    let width = |h: i64| (((src.width as f64 * h as f64 / src_h as f64) / 2.0).round() as i64 * 2).max(2);
    let needs = |h: i64, fps: f64| (width(h) * h) as f64 * fps * CLEAN;
    let (height, fps) = heights
        .iter()
        .flat_map(|&h| rates.iter().map(move |&f| (h, f)))
        .find(|&(h, f)| video >= needs(h, f))
        .unwrap_or((*heights.last().unwrap(), *rates.last().unwrap()));
    // More than this looks no better, and an original that already fits shouldn't come out bigger.
    let plenty = needs(height, fps) * 3.0;
    let original = src.bitrate.map_or(f64::MAX, |b| b as f64 * 1.1);
    video = video.min(plenty).min(original.max(LOWEST_VIDEO));
    let low_audio = if src.audio_tracks == 0 { 0.0 } else { 64_000.0 };
    Plan {
        limit_mb,
        seconds,
        width: width(height),
        height,
        fps,
        video_bps: video.max(0.0) as u64,
        audio_bps: audio as u64,
        fits: total - audio >= LOWEST_VIDEO,
        longest_seconds: (budget / (LOWEST_VIDEO + low_audio)).floor(),
    }
}

pub fn plan_for(core: &Core, id: i64, range: Option<(f64, f64)>, limit_mb: u32) -> Result<Plan> {
    let (_, probe, (start, end)) = source(core, id, range)?;
    Ok(plan(&probe, end - start, check_limit(limit_mb)?))
}

fn check_limit(limit_mb: u32) -> Result<u32> {
    if !LIMITS_MB.contains(&limit_mb) && !crate::webhooks::LIMITS_MB.contains(&limit_mb) {
        bail!("choose 10, 50, 100 or 500 MB");
    }
    Ok(limit_mb)
}

fn source(core: &Core, id: i64, range: Option<(f64, f64)>) -> Result<(PathBuf, Probe, (f64, f64))> {
    let src = crate::db::clip_path(&core.db.lock(), id)?;
    let tools = core.tools().context("FFmpeg is needed to make a copy for Discord, and wasn't found")?;
    let probe = media::probe(&tools, &src)?;
    let (start, end) = range.map_or((0.0, probe.duration), |(s, e)| (s.max(0.0), e.min(probe.duration)));
    if end - start < 0.5 {
        bail!("Choose at least half a second");
    }
    Ok((src, probe, (start, end)))
}

/// Every place a copy can go, best first.
pub fn folders(core: &Core) -> Vec<PathBuf> {
    crate::recorder::default_folders(core, "MEGAN for Discord")
}

/// Makes the copy, then puts it on the clipboard so Ctrl+V in Discord attaches it.
pub fn export(core: &Arc<Core>, id: i64, range: Option<(f64, f64)>, limit_mb: u32) -> Result<Exported> {
    make(core, id, range, limit_mb, true)
}

/// Makes the copy, and puts it on the clipboard if asked.
pub fn make(core: &Arc<Core>, id: i64, range: Option<(f64, f64)>, limit_mb: u32, clipboard: bool) -> Result<Exported> {
    let limit_mb = check_limit(limit_mb)?;
    let (src, probe, (start, end)) = source(core, id, range)?;
    let tools = core.tools().context("FFmpeg is needed to make a copy for Discord, and wasn't found")?;
    let mut plan = plan(&probe, end - start, limit_mb);
    if !plan.fits {
        bail!("That's too long to look good in {limit_mb} MB. Trim it to {} or less, or choose a bigger size.", crate::recorder::length(plan.longest_seconds as u32));
    }
    let (dir, _) = crate::recorder::first_usable(&folders(core))?;
    let dest = free_name(&dir, &stem(&src));
    let part = dest.with_extension("part.mp4");
    let encoder = encoder(&tools).context("this PC has no H.264 encoder FFmpeg can use")?;
    let cut = range.map(|_| (start, end));
    let limit = f64::from(limit_mb) * MB;
    let mut tries = 0;
    let made = loop {
        tries += 1;
        if let Err(e) = encode(core, &tools, encoder, &src, &probe, &part, &plan, cut, id) {
            let _ = std::fs::remove_file(&part); // only ever our own unfinished file
            return Err(e.context("The copy for Discord could not be made"));
        }
        let bytes = std::fs::metadata(&part)?.len();
        // The encoder aims for the size but can land a little over; if so, aim lower and go again.
        if (bytes as f64) <= limit * 0.99 || tries == 3 {
            break bytes;
        }
        tracing::info!("Discord copy came out at {bytes} bytes, over {limit_mb} MB; trying smaller");
        plan.video_bps = (plan.video_bps as f64 * (limit * 0.93 / bytes as f64)) as u64;
    };
    if made as f64 > limit {
        let _ = std::fs::remove_file(&part);
        bail!("The copy came out bigger than {limit_mb} MB. Try a shorter part.");
    }
    std::fs::rename(&part, &dest)?;
    tracing::info!("made a {} MB Discord copy of {} at {}x{} {} fps", made / 1_000_000, src.display(), plan.width, plan.height, plan.fps);
    let copied = clipboard && copy_to_clipboard(&dest).map_err(|e| tracing::warn!("couldn't put the copy on the clipboard: {e:#}")).is_ok();
    Ok(Exported { path: dest, bytes: made, width: plan.width, height: plan.height, fps: plan.fps, seconds: plan.seconds, copied })
}

type Encoder = (&'static str, &'static [&'static str]);
/// Best first. The graphics card's encoders are quick and leave the processor alone; the last one uses the processor.
const ENCODERS: [Encoder; 4] = [
    ("h264_nvenc", &["-preset", "p5", "-tune", "hq", "-rc", "vbr", "-multipass", "fullres", "-spatial-aq", "1", "-rc-lookahead", "32", "-bf", "3"]),
    ("h264_amf", &["-quality", "quality", "-rc", "vbr_peak"]),
    ("h264_qsv", &["-preset", "slower"]),
    ("libx264", &["-preset", "medium"]),
];

fn encoder(tools: &Tools) -> Option<Encoder> {
    static FOUND: Mutex<Option<Option<Encoder>>> = Mutex::new(None);
    let mut found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    *found.get_or_insert_with(|| {
        let works = |(name, args): &Encoder| {
            let mut c = media::command(&tools.ffmpeg);
            c.args(["-v", "error", "-nostdin", "-f", "lavfi", "-i", "color=c=gray:s=640x360:r=60:d=0.5", "-pix_fmt", "yuv420p", "-c:v", name]);
            c.args(*args).args(["-b:v", "2000000", "-f", "null", "-"]);
            media::run(c, Duration::from_secs(30)).is_ok()
        };
        let chosen = ENCODERS.into_iter().find(works);
        tracing::info!("Discord copies are made with {:?}", chosen.map(|e| e.0));
        chosen
    })
}

#[allow(clippy::too_many_arguments)]
fn encode(core: &Core, tools: &Tools, (name, args): Encoder, src: &Path, probe: &Probe, dest: &Path, plan: &Plan, cut: Option<(f64, f64)>, id: i64) -> Result<()> {
    let mut c = media::command(&tools.ffmpeg);
    c.args(["-v", "error", "-nostdin", "-nostats", "-progress", "pipe:1", "-y"]);
    if let Some((start, _)) = cut {
        c.args(["-ss", &format!("{start:.3}")]);
    }
    c.arg("-i").arg(src);
    if cut.is_some() {
        c.args(["-t", &format!("{:.3}", plan.seconds)]);
    }
    let mut graph = format!("[0:v:0]scale={}:{}:flags=lanczos", plan.width, plan.height);
    if plan.fps + 0.5 < probe.fps {
        graph += &format!(",fps={}", plan.fps);
    }
    graph += ",format=yuv420p[v]";
    // Every sound track becomes one, so a microphone recorded on its own track is still heard.
    match probe.audio.as_slice() {
        [] => {}
        [one] => graph += &format!(";[0:a:{one}]aresample=48000[a]"),
        tracks => {
            let inputs: String = tracks.iter().map(|i| format!("[0:a:{i}]")).collect();
            graph += &format!(";{inputs}amix=inputs={}:normalize=0,aresample=48000[a]", tracks.len());
        }
    }
    c.args(["-filter_complex", &graph, "-map", "[v]"]);
    if !probe.audio.is_empty() {
        c.args(["-map", "[a]", "-c:a", "aac", "-b:a", &plan.audio_bps.to_string(), "-ac", "2"]);
    }
    let rate = plan.video_bps;
    c.args(["-c:v", name]).args(args);
    c.args(["-b:v", &rate.to_string(), "-maxrate", &(rate * 3 / 2).to_string(), "-bufsize", &(rate * 2).to_string()]);
    c.args(["-profile:v", "high", "-map_metadata", "0", "-movflags", "+faststart"]).arg(dest);

    let mut child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().context("could not start FFmpeg")?;
    let mut stderr = child.stderr.take().unwrap();
    let errors = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = std::io::Read::read_to_string(&mut stderr, &mut s);
        s
    });
    let started = Instant::now();
    let allowed = Duration::from_secs_f64((plan.seconds * 6.0).max(120.0));
    let mut last = Instant::now() - Duration::from_secs(1);
    for line in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
        if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.parse::<f64>().ok()) {
            if last.elapsed() > Duration::from_millis(200) {
                last = Instant::now();
                let done = (us / 1e6 / plan.seconds).clamp(0.0, 1.0);
                let _ = core.app.emit("discord-progress", (id, done));
            }
        }
        if started.elapsed() > allowed {
            let _ = child.kill();
            bail!("FFmpeg took too long");
        }
    }
    let status = child.wait()?;
    let errors = errors.join().unwrap_or_default();
    if !status.success() {
        bail!("{name} could not encode the clip: {}", errors.lines().last().unwrap_or("no reason given"));
    }
    let after = media::probe(tools, dest)?;
    if (after.duration - plan.seconds).abs() > 0.3 + 1.0 / plan.fps {
        bail!("the copy didn't match: expected {:.2} s, got {:.2} s", plan.seconds, after.duration);
    }
    Ok(())
}

/// "VALORANT 2025-04-21 16-24-17 compressed.mp4" becomes "VALORANT 2025-04-21 16-24-17 (Discord)".
fn stem(src: &Path) -> String {
    let file = src.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let name = file.rfind('.').map_or(file.as_str(), |dot| &file[..dot]);
    let name = name.trim_end_matches(" (Discord)").trim_end_matches(" compressed").trim();
    format!("{} (Discord)", if name.is_empty() { "Clip" } else { name })
}

fn free_name(folder: &Path, stem: &str) -> PathBuf {
    (1..).map(|i| folder.join(if i == 1 { format!("{stem}.mp4") } else { format!("{stem} {i}.mp4") })).find(|p| !p.exists()).unwrap()
}

/// Puts a file on the clipboard the way File Explorer's Copy does, so pasting into Discord attaches it.
#[cfg(windows)]
pub fn copy_to_clipboard(path: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::{GlobalFree, HANDLE, POINT};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GHND};
    use windows::Win32::UI::Shell::DROPFILES;
    const CF_HDROP: u32 = 15;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let header = std::mem::size_of::<DROPFILES>();
    let size = header + wide.len() * 2;
    unsafe {
        let memory = GlobalAlloc(GHND, size)?;
        let at = GlobalLock(memory) as *mut u8;
        if at.is_null() {
            let _ = GlobalFree(Some(memory));
            bail!("no memory for the clipboard");
        }
        let drop = DROPFILES { pFiles: header as u32, pt: POINT::default(), fNC: false.into(), fWide: true.into() };
        std::ptr::write_unaligned(at as *mut DROPFILES, drop);
        std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, at.add(header), wide.len() * 2);
        let _ = GlobalUnlock(memory);
        // Another app can hold the clipboard for a moment.
        let mut opened = OpenClipboard(None);
        for _ in 0..10 {
            if opened.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
            opened = OpenClipboard(None);
        }
        if let Err(e) = opened {
            let _ = GlobalFree(Some(memory));
            return Err(e.into());
        }
        let result = EmptyClipboard().and_then(|()| SetClipboardData(CF_HDROP, Some(HANDLE(memory.0))));
        let _ = CloseClipboard();
        if let Err(e) = result {
            let _ = GlobalFree(Some(memory)); // the clipboard only owns it once it's been accepted
            return Err(e.into());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn copy_to_clipboard(_: &Path) -> Result<()> {
    bail!("copying files is only supported on Windows")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(width: i64, height: i64, fps: f64, bitrate: i64) -> Probe {
        Probe {
            duration: 60.0,
            width,
            height,
            fps,
            video_codec: "hevc".into(),
            audio_codec: Some("aac".into()),
            audio_tracks: 1,
            audio: vec![0],
            bitrate: Some(bitrate),
            container: "mp4".into(),
            source_title: None,
            recorder: None,
            recorded_at: None,
        }
    }

    #[test]
    fn short_clips_keep_their_picture_and_long_ones_get_smaller() {
        let src = clip(1920, 1080, 60.0, 20_000_000);
        let short = plan(&src, 10.0, 10);
        assert_eq!((short.height, short.fps), (1080, 60.0), "{short:?}");
        let half = plan(&src, 30.0, 10);
        assert!(half.height < 1080 && half.fits, "{half:?}");
        let long = plan(&src, 120.0, 10);
        assert!(long.height <= 480 && long.fits, "{long:?}");
        assert!(!plan(&src, 400.0, 10).fits);
        assert!(plan(&src, 400.0, 50).fits);
        assert_eq!(plan(&src, 30.0, 500).height, 1080);
    }

    #[test]
    fn the_copy_always_fits_the_limit() {
        let src = clip(2560, 1440, 144.0, 40_000_000);
        for limit in LIMITS_MB {
            for seconds in [3.0, 15.0, 45.0, 90.0, 240.0] {
                let p = plan(&src, seconds, limit);
                let bytes = (p.video_bps + p.audio_bps) as f64 * seconds / 8.0;
                assert!(bytes <= f64::from(limit) * MB * USE_OF_LIMIT + 1.0, "{p:?}");
                assert!(p.fps <= 60.0 && p.width % 2 == 0 && p.height % 2 == 0, "{p:?}");
            }
        }
    }

    #[test]
    fn a_small_original_isnt_made_bigger() {
        let src = clip(1280, 720, 30.0, 1_500_000);
        let p = plan(&src, 10.0, 500);
        assert!(p.video_bps as f64 <= 1_500_000.0 * 1.1, "{p:?}");
        assert_eq!(p.height, 720);
    }

    #[test]
    fn copies_are_named_after_the_original() {
        assert_eq!(stem(Path::new("C:/v/VALORANT 2025 compressed.mp4")), "VALORANT 2025 (Discord)");
        assert_eq!(stem(Path::new("C:/v/ace (Discord).mp4")), "ace (Discord)");
    }
}

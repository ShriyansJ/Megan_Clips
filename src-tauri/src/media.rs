//! FFmpeg: discovery, metadata, thumbnails, filmstrips, AI frames and playback copies.
//! Source clips are only ever passed as `-i` inputs; every output path is inside MEGAN's cache.
use anyhow::{bail, Context, Result};
use image::{imageops::FilterType, GenericImageView, RgbImage};
use serde::Serialize;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const STRIP_FRAMES: usize = 10;
const STRIP_W: u32 = 320;
const STRIP_H: u32 = 180;
pub const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "mov", "avi", "webm", "m4v", "wmv", "flv", "ts", "m2ts"];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub version: String,
}

thread_local! {
    /// What you asked for just now comes before library work, but after your game (BELOW_NORMAL).
    static PRIORITY: std::cell::Cell<u32> = const { std::cell::Cell::new(0x0000_4000) };
}

/// Marks this thread as doing background work: its FFmpeg runs only when nothing else wants the processor.
pub fn background_thread() {
    PRIORITY.with(|p| p.set(0x0000_0040)); // IDLE
}

/// Runs `work` with FFmpeg at normal priority, for something short you're waiting for. Any lower, and a game using the
/// whole processor can hold it up for as long as it likes.
pub fn promptly<T>(work: impl FnOnce() -> T) -> T {
    let before = PRIORITY.with(|p| p.replace(0x0000_0020)); // NORMAL
    let result = work();
    PRIORITY.with(|p| p.set(before));
    result
}

/// Asks Windows not to save power on this FFmpeg. It slows down programs without a window, even with nothing else running,
/// and a long decode takes twice as long. How readily it gives way to other programs stays the same.
pub fn full_speed(child: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::System::Threading::{
        ProcessPowerThrottling, SetProcessInformation, PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
    };
    let state = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED, StateMask: 0 };
    let handle = windows::Win32::Foundation::HANDLE(child.as_raw_handle() as _);
    // SAFETY: the handle is the child's own and open for as long as `child` is, and `state` is what this setting takes.
    if let Err(e) = unsafe { SetProcessInformation(handle, ProcessPowerThrottling, &state as *const _ as _, size_of_val(&state) as u32) } {
        tracing::debug!("full speed: {e}"); // before Windows 10 1709
    }
}

pub fn command(exe: &Path) -> Command {
    let mut c = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000 | PRIORITY.with(|p| p.get())); // CREATE_NO_WINDOW
    }
    c.stdin(Stdio::null());
    c
}

/// Looks in the configured folder, next to MEGAN, on PATH, then in WinGet's package folder.
pub fn find_tools(configured: Option<&str>) -> Option<Tools> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = configured {
        dirs.extend([PathBuf::from(d), Path::new(d).join("bin")]);
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        dirs.extend([d.join("ffmpeg"), d]);
    }
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let winget = Path::new(&local).join("Microsoft/WinGet/Packages");
        for pkg in std::fs::read_dir(winget).into_iter().flatten().flatten() {
            if pkg.file_name().to_string_lossy().contains("FFmpeg") {
                for build in std::fs::read_dir(pkg.path()).into_iter().flatten().flatten() {
                    dirs.push(build.path().join("bin"));
                }
            }
        }
    }
    dirs.iter().find_map(|d| tools_in(d))
}

/// FFmpeg and ffprobe in this folder, if they're both there and run.
pub fn tools_in(dir: &Path) -> Option<Tools> {
    let (ffmpeg, ffprobe) = (dir.join("ffmpeg.exe"), dir.join("ffprobe.exe"));
    if !ffmpeg.is_file() || !ffprobe.is_file() {
        return None;
    }
    let out = command(&ffmpeg).arg("-version").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let version = text.split_whitespace().nth(2)?.split('-').next()?.to_string();
    Some(Tools { ffmpeg, ffprobe, version })
}

/// Runs to completion with a deadline so one broken file cannot hang a worker forever.
pub fn run(cmd: Command, timeout: Duration) -> Result<Vec<u8>> {
    run_unless(cmd, timeout, &|| false)
}

/// The error when FFmpeg was stopped because `stop` said so, not because anything went wrong.
#[derive(Debug)]
pub struct Stopped;

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("it was stopped part-way")
    }
}
impl std::error::Error for Stopped {}

/// Like `run`, but ends FFmpeg with `Stopped` once `stop` says to. It's asked before starting, then a few times a second.
pub fn run_unless(mut cmd: Command, timeout: Duration, stop: &dyn Fn() -> bool) -> Result<Vec<u8>> {
    if stop() {
        bail!(Stopped);
    }
    let child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().context("could not start FFmpeg")?;
    finish(child, timeout, stop)
}

/// Like `run`, with `feed` writing what FFmpeg reads as `-i pipe:0` while it runs, so it never has to be put in a file
/// first. A feed that fails is an error even when FFmpeg finishes, because FFmpeg only saw part of it.
pub fn run_feeding(mut cmd: Command, timeout: Duration, feed: impl FnOnce(&mut dyn std::io::Write) -> std::io::Result<()> + Send) -> Result<Vec<u8>> {
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().context("could not start FFmpeg")?;
    let mut stdin = child.stdin.take().context("FFmpeg had no input")?;
    std::thread::scope(|scope| {
        // Closing the input when the feed ends, however it ends, is what tells FFmpeg there's no more.
        let fed = scope.spawn(move || feed(&mut stdin));
        let out = finish(child, timeout, &|| false);
        let fed = fed.join().unwrap_or_else(|_| Err(std::io::Error::other("it stopped unexpectedly")));
        let out = out?;
        fed.context("not all of it could be read")?;
        Ok(out)
    })
}

/// Waits for FFmpeg with a deadline, reading what it says as it goes so it never stalls on a full pipe.
fn finish(mut child: std::process::Child, timeout: Duration, stop: &dyn Fn() -> bool) -> Result<Vec<u8>> {
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let out = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = stdout.read_to_end(&mut b);
        b
    });
    let err = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = stderr.read_to_end(&mut b);
        b
    });
    let (start, mut asked) = (Instant::now(), Instant::now());
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if asked.elapsed() > Duration::from_millis(300) {
            asked = Instant::now();
            if stop() {
                let _ = child.kill();
                let _ = child.wait();
                bail!(Stopped);
            }
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            bail!("FFmpeg took longer than {} s on this file", timeout.as_secs());
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    if !status.success() {
        let text = String::from_utf8_lossy(&err);
        tracing::debug!("FFmpeg failed: {}", text.chars().take(4000).collect::<String>());
        bail!("{}", cause(&text));
    }
    Ok(out)
}

/// The line of FFmpeg's complaint that says what went wrong. Its last lines are only "Nothing was written" and the like.
fn cause(text: &str) -> String {
    const ONLY_AFTERMATH: &[&str] = &[
        "Nothing was written", "Conversion failed", "Task finished with error", "Terminating thread with error", "Error sending frames to consumers",
        "Could not open encoder before EOF", "Error while filtering", "Error marking filters as finished", "Error closing", "Exiting normally",
    ];
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let line = lines.iter().find(|l| !ONLY_AFTERMATH.iter().any(|a| l.contains(a))).or(lines.last()).copied().unwrap_or("unknown FFmpeg error");
    // "[vost#0:0/hevc_amf @ 000001a5b4bad040] [enc:hevc_amf @ …] Error…": the brackets only say where.
    let mut said = line;
    while let Some(rest) = said.strip_prefix('[').and_then(|s| s.split_once("] ")).map(|(_, r)| r) {
        said = rest;
    }
    said.to_owned()
}

// ---------------------------------------------------------------- metadata

#[derive(Debug, Default, Clone)]
pub struct Probe {
    pub duration: f64,
    pub width: i64,
    pub height: i64,
    pub fps: f64,
    pub video_codec: String,
    pub audio_codec: Option<String>,
    /// Sound tracks with something in them.
    pub audio_tracks: i64,
    /// Which sound tracks those are, counting every sound track from 0: `0:a:N` to FFmpeg.
    pub audio: Vec<usize>,
    pub bitrate: Option<i64>,
    pub container: String,
    pub source_title: Option<String>,
    pub recorder: Option<String>,
    pub recorded_at: Option<i64>,
}

pub fn probe(tools: &Tools, path: &Path) -> Result<Probe> {
    let mut c = command(&tools.ffprobe);
    c.args(["-v", "error", "-show_streams", "-show_format", "-of", "json"]).arg(path);
    let v: serde_json::Value = serde_json::from_slice(&run(c, Duration::from_secs(60)).map_err(|e| {
        tracing::warn!("{}: {e:#}", path.display());
        anyhow::anyhow!("This file could not be opened as a video. It may be damaged, incomplete or still recording.")
    })?)?;
    let streams = v["streams"].as_array().cloned().unwrap_or_default();
    let video = streams
        .iter()
        .find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1)
        .context("This file contains no video, only other streams.")?;
    let all_audio: Vec<_> = streams.iter().filter(|s| s["codec_type"] == "audio").collect();
    // Some recorders keep a sound track with nothing in it (AMD ReLive's microphone track, for one). FFmpeg can't copy
    // one of those, and nothing would be heard from it anyway.
    // MP4 counts the frames in every track that has any, so a missing count there means an empty track.
    let counted = video["nb_frames"].as_str().is_some_and(|n| n != "0");
    let heard: Vec<usize> = (0..all_audio.len())
        .filter(|&i| match all_audio[i]["nb_frames"].as_str() {
            Some(n) => n != "0",
            None => !counted,
        })
        .collect();
    let audio: Vec<_> = heard.iter().map(|&i| all_audio[i]).collect();
    let num = |v: &serde_json::Value| v.as_str().and_then(|s| s.parse::<f64>().ok());
    let ratio = |v: &serde_json::Value| {
        let (a, b) = v.as_str()?.split_once('/')?;
        let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
        (b > 0.0 && a > 0.0).then(|| a / b)
    };
    let duration = num(&v["format"]["duration"]).or_else(|| num(&video["duration"])).unwrap_or(0.0);
    if duration <= 0.0 {
        bail!("This video has no readable length. It may still be recording, or the recording was cut off.");
    }
    let rotated = video["side_data_list"]
        .as_array()
        .and_then(|l| l.iter().find_map(|s| s["rotation"].as_f64()))
        .is_some_and(|r| (r.abs() as i64) % 180 == 90);
    let (mut width, mut height) = (video["width"].as_i64().unwrap_or(0), video["height"].as_i64().unwrap_or(0));
    if rotated {
        std::mem::swap(&mut width, &mut height);
    }
    let tag = |name: &str| {
        let t = v["format"]["tags"].as_object()?;
        let (_, val) = t.iter().find(|(k, _)| k.eq_ignore_ascii_case(name))?;
        let s = val.as_str()?.trim();
        (!s.is_empty()).then(|| s.to_string())
    };
    Ok(Probe {
        duration,
        width,
        height,
        fps: ratio(&video["avg_frame_rate"]).or_else(|| ratio(&video["r_frame_rate"])).unwrap_or(0.0),
        video_codec: video["codec_name"].as_str().unwrap_or("unknown").into(),
        audio_codec: audio.first().and_then(|a| a["codec_name"].as_str()).map(Into::into),
        audio_tracks: audio.len() as i64,
        audio: heard,
        bitrate: num(&v["format"]["bit_rate"]).map(|b| b as i64),
        container: v["format"]["format_long_name"].as_str().unwrap_or("").into(),
        source_title: tag("title"),
        recorder: tag("artist").filter(|a| a.contains("DVR") || a == crate::recorder::RECORDER),
        recorded_at: tag("creation_time")
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(&t).ok())
            .map(|t| t.timestamp_millis())
            .filter(|t| *t > 946_684_800_000), // encoders that write a zero date report 1904 or 1970
    })
}

// ---------------------------------------------------------------- frames

static SCRATCH: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);
impl Scratch {
    fn new(cache: &Path) -> Result<Self> {
        let dir = cache.join("tmp").join(format!("{}", SCRATCH.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn sample_times(duration: f64, n: usize) -> Vec<f64> {
    (0..n).map(|k| duration * (k as f64 + 0.5) / n as f64).collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Seek {
    /// The keyframe before each timestamp: about ten times faster, up to a few seconds early.
    Keyframe,
    /// The frame at the timestamp, which means decoding everything since the previous keyframe.
    Exact,
}

/// Decodes one real frame per (index, timestamp) to `<index>.jpg`. Some may be missing afterwards.
fn decode(tools: &Tools, src: &Path, dir: &Path, wanted: &[(usize, f64)], scale: &str, seek: Seek) -> Result<()> {
    let mut c = command(&tools.ffmpeg);
    c.args(["-v", "error", "-nostdin", "-y", "-filter_threads", "1"]);
    for (_, t) in wanted {
        match seek {
            Seek::Keyframe => c.args(["-threads", "1", "-skip_frame", "nokey", "-noaccurate_seek"]),
            Seek::Exact => c.args(["-threads", "2", "-skip_frame", "noref"]),
        };
        c.args(["-ss", &format!("{t:.3}"), "-i"]).arg(src);
    }
    for (n, (i, _)) in wanted.iter().enumerate() {
        // Full-range colour, as JPEG wants: otherwise the encoder often refuses the picture, and every clip falls back to
        // the slow exact pass. One thread each, rather than one per processor for each of the ten.
        c.args(["-map", &format!("{n}:v:0"), "-frames:v", "1", "-vf", scale, "-pix_fmt", "yuvj420p", "-q:v", "2", "-threads", "1"]).arg(dir.join(format!("{i}.jpg")));
    }
    run(c, Duration::from_secs(120)).map(drop)
}

fn extract(tools: &Tools, src: &Path, cache: &Path, times: &[f64], scale: &str, seek: Seek) -> Result<Vec<(f64, image::DynamicImage)>> {
    let dir = Scratch::new(cache)?;
    let file = |i: usize| dir.0.join(format!("{i}.jpg"));
    let all: Vec<(usize, f64)> = times.iter().copied().enumerate().collect();
    let result = decode(tools, src, &dir.0, &all, scale, seek);
    let frames: Vec<_> = times.iter().enumerate().filter_map(|(i, t)| image::open(file(i)).ok().map(|f| (*t, f))).collect();
    // A damaged tail can fail one seek while the rest decode fine; only give up when nothing came out.
    if frames.is_empty() {
        if let Err(e) = result {
            tracing::warn!("{}: {e:#}", src.display()); // FFmpeg's own words, for the log
        }
        bail!("No picture could be read from this video. The file is probably damaged or incomplete.");
    }
    Ok(frames)
}

pub fn ai_frames(tools: &Tools, src: &Path, cache: &Path, duration: f64, n: usize) -> Result<Vec<(f64, image::DynamicImage)>> {
    // Exact, so AI Search can jump to the moment that matched.
    extract(tools, src, cache, &sample_times(duration, n), "scale=-2:'min(1080,ih)'", Seek::Exact)
}

/// Contrast of a frame, with dark and blown-out frames marked down. Keeps loading screens off covers.
fn interest(img: &image::DynamicImage) -> f32 {
    let small = img.thumbnail(96, 54).to_luma8();
    let n = small.len().max(1) as f32;
    let mean = small.iter().map(|p| *p as f32).sum::<f32>() / n;
    let dev = (small.iter().map(|p| (*p as f32 - mean).powi(2)).sum::<f32>() / n).sqrt();
    dev * if (45.0..210.0).contains(&mean) { 1.0 } else { 0.4 }
}

fn save_jpeg(img: &RgbImage, path: &Path, quality: u8) -> Result<()> {
    let part = path.with_extension("part");
    let mut f = std::io::BufWriter::new(std::fs::File::create(&part)?);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, quality).encode_image(img)?;
    drop(f);
    std::fs::rename(&part, path)?; // atomic, so an interrupted write never leaves half a thumbnail
    Ok(())
}

pub fn thumb_path(cache: &Path, key: &str) -> PathBuf {
    cache.join("thumbs").join(format!("{key}.jpg"))
}
pub fn strip_path(cache: &Path, key: &str) -> PathBuf {
    cache.join("strips").join(format!("{key}.jpg"))
}

/// Writes the thumbnail and a quick filmstrip from keyframes, which keeps large imports fast.
/// Neighbouring tiles can repeat where keyframes are sparse; `refine_strip` fixes that when a clip is opened.
pub fn make_thumbs(tools: &Tools, src: &Path, cache: &Path, key: &str, duration: f64, width: u32) -> Result<()> {
    let (times, scale) = (sample_times(duration, STRIP_FRAMES), format!("scale='min({width},iw)':-2"));
    let frames = match extract(tools, src, cache, &times, &scale, Seek::Keyframe) {
        Ok(f) if f.len() * 2 >= STRIP_FRAMES => f,
        _ => extract(tools, src, cache, &times, &scale, Seek::Exact)?, // few or no usable keyframes
    };
    let best = frames.iter().max_by(|a, b| interest(&a.1).total_cmp(&interest(&b.1))).unwrap();
    save_jpeg(&best.1.to_rgb8(), &thumb_path(cache, key), 84)?;
    save_strip(&frames, duration, &strip_path(cache, key))
}

pub fn exact_strip_path(cache: &Path, key: &str) -> PathBuf {
    strip_path(cache, &format!("{key}-exact"))
}

pub fn refine_strip(tools: &Tools, src: &Path, cache: &Path, key: &str, duration: f64) -> Result<PathBuf> {
    let dest = exact_strip_path(cache, key);
    if !dest.is_file() {
        let frames = extract(tools, src, cache, &sample_times(duration, STRIP_FRAMES), &format!("scale={STRIP_W}:-2"), Seek::Exact)?;
        save_strip(&frames, duration, &dest)?;
    }
    Ok(dest)
}

fn save_strip(frames: &[(f64, image::DynamicImage)], duration: f64, dest: &Path) -> Result<()> {
    let mut strip = RgbImage::new(STRIP_W * STRIP_FRAMES as u32, STRIP_H);
    for (i, t) in sample_times(duration, STRIP_FRAMES).into_iter().enumerate() {
        // If one seek failed, show the nearest frame that did decode.
        let (_, f) = frames.iter().min_by(|a, b| (a.0 - t).abs().total_cmp(&(b.0 - t).abs())).unwrap();
        let tile = f.resize(STRIP_W, STRIP_H, FilterType::Triangle);
        let (w, h) = tile.dimensions();
        let x = i as u32 * STRIP_W + (STRIP_W - w) / 2;
        image::imageops::overlay(&mut strip, &tile.to_rgb8(), x as i64, ((STRIP_H - h) / 2) as i64);
    }
    save_jpeg(&strip, dest, 80)
}

/// Streams decoded RGB frames to `each` without keeping more than one in memory.
pub fn raw_frames(tools: &Tools, src: &Path, filter: &str, frame_bytes: usize, duration: f64, mut each: impl FnMut(usize, &[u8])) -> Result<()> {
    let mut c = command(&tools.ffmpeg);
    c.args(["-v", "error", "-nostdin", "-filter_threads", "2", "-threads", "2", "-hwaccel", "auto", "-i"]).arg(src);
    c.args(["-map", "0:v:0", "-vf", filter, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]);
    let mut child = c.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().context("could not start FFmpeg")?;
    let mut out = child.stdout.take().unwrap();
    // Closing FFmpeg is what unblocks a read that will never finish.
    let child = Arc::new(Mutex::new(child));
    let finished = Arc::new(AtomicBool::new(false));
    let guard = {
        let (child, finished) = (child.clone(), finished.clone());
        let limit = Duration::from_secs_f64(60.0 + duration * 2.0);
        std::thread::spawn(move || {
            let start = Instant::now();
            while !finished.load(Ordering::Relaxed) {
                if start.elapsed() > limit {
                    let _ = child.lock().unwrap_or_else(|e| e.into_inner()).kill();
                    return true;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            false
        })
    };
    let (mut buf, mut n) = (vec![0u8; frame_bytes], 0);
    while out.read_exact(&mut buf).is_ok() {
        each(n, &buf);
        n += 1;
    }
    drop(out);
    finished.store(true, Ordering::Relaxed);
    let timed_out = guard.join().unwrap_or(false);
    let _ = child.lock().unwrap_or_else(|e| e.into_inner()).wait();
    if timed_out {
        bail!("Looking through this video took too long.");
    }
    if n == 0 {
        bail!("No picture could be read from this video. The file is probably damaged or incomplete.");
    }
    Ok(())
}

// ---------------------------------------------------------------- playback copies

/// For formats the built-in player cannot decode (AVI, some MKV): makes an H.264 copy in the cache.
pub fn make_proxy(tools: &Tools, src: &Path, dest: &Path, duration: f64, progress: impl Fn(f64)) -> Result<()> {
    let part = dest.with_extension("part.mp4");
    for encoder in [&["h264_nvenc", "-preset", "p4", "-cq", "23"][..], &["libx264", "-preset", "veryfast", "-crf", "21"][..]] {
        let mut c = command(&tools.ffmpeg);
        c.args(["-v", "error", "-nostdin", "-y", "-progress", "pipe:1", "-i"]).arg(src);
        c.args(["-map", "0:v:0", "-map", "0:a:0?", "-pix_fmt", "yuv420p", "-c:v"]).args(encoder);
        c.args(["-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart"]).arg(&part);
        let mut child = c.stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        for line in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
            if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.parse::<f64>().ok()) {
                progress((us / 1e6 / duration.max(0.1)).clamp(0.0, 1.0));
            }
        }
        let status = child.wait()?;
        if status.success() {
            std::fs::rename(&part, dest)?;
            return Ok(());
        }
        tracing::warn!("{}: {} could not convert it ({status})", src.display(), encoder[0]);
    }
    let _ = std::fs::remove_file(&part);
    bail!("This clip could not be converted for playback. The file may be damaged.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn samples_stay_inside_the_clip() {
        let t = sample_times(30.0, 6);
        assert_eq!(t.len(), 6);
        assert!(t[0] > 0.0 && t[5] < 30.0);
    }

    #[test]
    #[ignore = "needs clips: MEGAN_CLIPS=a.mp4|b.mp4 MEGAN_OUT=folder"]
    fn real_thumbnails_take_the_quick_path() {
        let tools = find_tools(None).expect("ffmpeg");
        let out = PathBuf::from(std::env::var("MEGAN_OUT").unwrap());
        for (n, clip) in std::env::var("MEGAN_CLIPS").unwrap().split('|').enumerate() {
            let src = Path::new(clip);
            let duration = probe(&tools, src).unwrap().duration;
            let quick = extract(&tools, src, &out, &sample_times(duration, STRIP_FRAMES), "scale='min(480,iw)':-2", Seek::Keyframe).unwrap();
            assert!(quick.len() * 2 >= STRIP_FRAMES, "{clip}: only {} of {STRIP_FRAMES} quick pictures", quick.len());
            make_thumbs(&tools, src, &out, &format!("t{n}"), duration, 480).unwrap();
            let thumb = image::open(thumb_path(&out, &format!("t{n}"))).unwrap().to_luma8();
            let (lo, hi) = thumb.pixels().fold((255, 0), |(lo, hi), p| (lo.min(p.0[0]), hi.max(p.0[0])));
            println!("{clip}: {} quick pictures, brightness {lo} to {hi}", quick.len());
        }
    }

    #[test]
    fn the_real_reason_is_shown_not_the_aftermath() {
        let said = "[vost#0:0/hevc_amf @ 000001a5b4bad040] [enc:hevc_amf @ 000001a5b4bae000] Error while opening encoder - maybe incorrect parameters such as bit_rate, rate, width or height.
[vf#0:0 @ 000001a5b4bad1c0] Error sending frames to consumers: Invalid argument
[vf#0:0 @ 000001a5b4bad1c0] Task finished with error: Invalid argument
[out#0/mp4 @ 000001a5b4bad040] Nothing was written into output file, because at least one of its streams received no packets.
";
        assert_eq!(cause(said), "Error while opening encoder - maybe incorrect parameters such as bit_rate, rate, width or height.");
        assert_eq!(cause("[out#0/mp4 @ 0] Nothing was written into output file\n"), "Nothing was written into output file"); // all there is
        assert_eq!(cause(""), "unknown FFmpeg error");
    }
}

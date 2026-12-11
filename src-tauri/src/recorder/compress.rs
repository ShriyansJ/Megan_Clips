//! Making saved clips smaller, the way your library's clips were: HEVC on the graphics card at a steady bitrate.
//! Only ever reads the full-size clip in MEGAN's own scratch folder, and writes a new file.
use crate::media::{self, Probe, Tools};
use anyhow::{bail, Context, Result};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

/// Encoders to try, best first, with how to decode for each. The graphics card's own encoders barely touch a game;
/// the last uses the processor. NVIDIA's p4 is over twice as fast as p6 for the same size, and looks the same
/// (SSIM 0.988 against 0.989 on VALORANT footage).
const ENCODERS: [Encoder; 5] = [
    ("hevc_nvenc", NVIDIA_DECODE, &["-preset", "p4", "-tune", "hq", "-rc", "vbr", "-spatial-aq", "1", "-temporal-aq", "1", "-rc-lookahead", "32", "-bf", "3", "-b_ref_mode", "middle"]),
    // Cards older than 2018 can't use B-frames with HEVC.
    ("hevc_nvenc", NVIDIA_DECODE, &["-preset", "p4", "-tune", "hq", "-rc", "vbr", "-spatial-aq", "1", "-rc-lookahead", "32"]),
    ("hevc_amf", &[], &["-quality", "quality", "-rc", "vbr_peak"]),
    ("hevc_qsv", &[], &["-preset", "slower"]),
    ("libx265", &[], &["-preset", "faster", "-x265-params", "log-level=error"]),
];
/// Decoding on the graphics card too keeps the processor free for the game.
const NVIDIA_DECODE: &[&str] = &["-hwaccel", "cuda", "-hwaccel_output_format", "cuda"];

/// Name, decoding options, encoding options.
type Encoder = (&'static str, &'static [&'static str], &'static [&'static str]);

/// The first encoder that works on this PC, found once with a fraction of a second of test picture.
fn encoder(tools: &Tools) -> Option<Encoder> {
    static FOUND: Mutex<Option<Option<Encoder>>> = Mutex::new(None);
    let mut found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    *found.get_or_insert_with(|| {
        let works = |(name, _, args): &Encoder| {
            let mut c = media::command(&tools.ffmpeg);
            c.args(["-v", "error", "-nostdin", "-f", "lavfi", "-i", "color=c=gray:s=640x360:r=60:d=0.5", "-pix_fmt", "yuv420p", "-c:v", name]);
            c.args(*args).args(["-b:v", "2000000", "-f", "null", "-"]);
            media::run(c, Duration::from_secs(30)).is_ok()
        };
        let chosen = ENCODERS.into_iter().find(works);
        tracing::info!("clips are compressed with {:?}", chosen.map(|e| e.0));
        chosen
    })
}

/// `mbps` is for 1080p at 60 frames; bigger or faster pictures get proportionally more, as the recorder does.
pub fn bitrate(mbps: u32, width: i64, height: i64, fps: f64) -> u64 {
    let scale = ((width * height) as f64 * fps / (1920.0 * 1080.0 * 60.0)).max(0.05).powf(0.75);
    ((f64::from(mbps) * 1e6 * scale) as u64).max(500_000)
}

/// Writes a smaller copy of `src` to `dest` and checks it plays for just as long, with the same sound.
pub fn compress(tools: &Tools, src: &Path, dest: &Path, mbps: u32) -> Result<()> {
    let before = media::probe(tools, src)?;
    encode(tools, src, &before, dest, bitrate(mbps, before.width, before.height, before.fps), None)
}

/// Re-encodes `src` as HEVC at `rate` bits a second, optionally only from `start` to `end` seconds, frame-accurately.
/// `src` is only ever read. The result is checked for length, sound tracks and size before this returns.
pub fn encode(tools: &Tools, src: &Path, before: &Probe, dest: &Path, rate: u64, range: Option<(f64, f64)>) -> Result<()> {
    let found = encoder(tools).context("this PC has no HEVC encoder FFmpeg can use")?;
    // Some videos can't be decoded on the graphics card; those are read by the processor instead.
    encode_with(tools, found, true, src, before, dest, rate, range).or_else(|e| {
        if found.1.is_empty() {
            return Err(e);
        }
        tracing::info!("decoding on the processor instead: {e:#}");
        encode_with(tools, found, false, src, before, dest, rate, range)
    })
}

#[allow(clippy::too_many_arguments)]
fn encode_with(tools: &Tools, (name, decode, args): Encoder, gpu_decode: bool, src: &Path, before: &Probe, dest: &Path, rate: u64, range: Option<(f64, f64)>) -> Result<()> {
    let mut c = media::command(&tools.ffmpeg);
    c.args(["-v", "error", "-nostdin", "-y"]);
    if gpu_decode {
        c.args(decode);
    }
    if let Some((start, _)) = range {
        c.args(["-ss", &format!("{start:.3}")]); // with re-encoding, this lands on the exact frame
    }
    c.arg("-i").arg(src);
    if let Some((start, end)) = range {
        c.args(["-t", &format!("{:.3}", end - start)]);
    }
    c.args(["-map", "0:v:0", "-map", "0:a?", "-map_metadata", "0", "-c:v", name]).args(args);
    c.args(["-b:v", &rate.to_string(), "-maxrate", &(rate * 8 / 5).to_string(), "-bufsize", &(rate * 2).to_string()]);
    // Say which colours these are, as the recorder does, so every player shows them as they were on screen.
    c.args(["-bsf:v", "hevc_metadata=video_full_range_flag=0:colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1"]);
    // Sound can only be copied whole; a cut part is encoded again so it starts exactly with the picture.
    if range.is_some() {
        c.args(["-c:a", "aac", "-b:a", "192k"]);
    } else {
        c.args(["-c:a", "copy"]);
    }
    c.args(["-fps_mode", "passthrough", "-tag:v", "hvc1", "-movflags", "+faststart"]).arg(dest);
    let wanted = range.map_or(before.duration, |(start, end)| end - start);
    let allowed = Duration::from_secs_f64((wanted * 4.0).max(120.0));
    media::run(c, allowed).with_context(|| format!("{name} could not encode the clip"))?;
    let after = media::probe(tools, dest)?;
    let frame = 1.0 / before.fps.max(1.0);
    if (after.duration - wanted).abs() > 0.25 + frame || after.audio_tracks != before.audio_tracks || (after.width, after.height) != (before.width, before.height) {
        bail!("the new copy didn't match: expected {wanted:.2} s, got {:.2} s", after.duration);
    }
    Ok(())
}

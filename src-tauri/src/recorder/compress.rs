//! Making saved clips smaller, the way your library's clips were: HEVC on the graphics card at a steady bitrate.
//! Only ever reads the full-size clip in MEGAN's own scratch folder, and writes a new file.
use crate::media::{self, Probe, Tools};
use anyhow::{bail, Context, Result};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

/// Encoders to try, best first. The graphics card's own encoders barely touch a game; the last uses the processor.
const ENCODERS: [(&str, &[&str]); 5] = [
    ("hevc_nvenc", &["-preset", "p6", "-tune", "hq", "-rc", "vbr", "-spatial-aq", "1", "-temporal-aq", "1", "-rc-lookahead", "32", "-bf", "3", "-b_ref_mode", "middle"]),
    // Cards older than 2018 can't use B-frames with HEVC.
    ("hevc_nvenc", &["-preset", "p6", "-tune", "hq", "-rc", "vbr", "-spatial-aq", "1", "-rc-lookahead", "32"]),
    ("hevc_amf", &["-quality", "quality", "-rc", "vbr_peak"]),
    ("hevc_qsv", &["-preset", "slower"]),
    ("libx265", &["-preset", "faster", "-x265-params", "log-level=error"]),
];

type Encoder = (&'static str, &'static [&'static str]);

/// The first encoder that works on this PC, found once with a fraction of a second of test picture.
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
    let (name, args) = encoder(tools).context("this PC has no HEVC encoder FFmpeg can use")?;
    let before: Probe = media::probe(tools, src)?;
    let rate = bitrate(mbps, before.width, before.height, before.fps);
    let mut c = media::command(&tools.ffmpeg);
    c.args(["-v", "error", "-nostdin", "-y", "-i"]).arg(src);
    c.args(["-map", "0:v:0", "-map", "0:a?", "-map_metadata", "0", "-c:v", name]).args(args);
    c.args(["-b:v", &rate.to_string(), "-maxrate", &(rate * 8 / 5).to_string(), "-bufsize", &(rate * 2).to_string()]);
    // Say which colours these are, as the recorder does, so every player shows them as they were on screen.
    c.args(["-bsf:v", "hevc_metadata=video_full_range_flag=0:colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1"]);
    c.args(["-fps_mode", "passthrough", "-tag:v", "hvc1", "-c:a", "copy", "-movflags", "+faststart"]).arg(dest);
    let allowed = Duration::from_secs_f64((before.duration * 4.0).max(120.0));
    media::run(c, allowed).with_context(|| format!("{name} could not compress the clip"))?;
    let after = media::probe(tools, dest)?;
    if (after.duration - before.duration).abs() > 0.25 || after.audio_tracks != before.audio_tracks || (after.width, after.height) != (before.width, before.height) {
        bail!("the smaller copy didn't match: {:.2} s became {:.2} s", before.duration, after.duration);
    }
    Ok(())
}

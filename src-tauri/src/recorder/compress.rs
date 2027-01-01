//! Making saved clips smaller, the way your library's clips were: HEVC on the graphics card at a steady bitrate.
//! Only ever reads the full-size clip, and writes a new file.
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

/// Whether this PC can use `encoder` at all, from a fraction of a second of test picture.
fn works(tools: &Tools, (name, _, args): &Encoder) -> bool {
    let mut c = media::command(&tools.ffmpeg);
    c.args(["-v", "error", "-nostdin", "-f", "lavfi", "-i", "color=c=gray:s=640x360:r=60:d=0.5", "-pix_fmt", "yuv420p", "-c:v", name]);
    c.args(*args).args(["-b:v", "2000000", "-f", "null", "-"]);
    media::run(c, Duration::from_secs(30)).is_ok()
}

/// Every encoder that works on this PC, best first, found once.
fn encoders(tools: &Tools) -> Vec<Encoder> {
    static FOUND: Mutex<Option<Vec<Encoder>>> = Mutex::new(None);
    let mut found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    found
        .get_or_insert_with(|| {
            let usable: Vec<Encoder> = ENCODERS.into_iter().filter(|e| works(tools, e)).collect();
            tracing::info!("clips are compressed with {:?}", usable.iter().map(|e| e.0).collect::<Vec<_>>());
            usable
        })
        .clone()
}

/// `mbps` is for 1080p at 60 frames; bigger or faster pictures get proportionally more, as the recorder does.
pub fn bitrate(mbps: u32, width: i64, height: i64, fps: f64) -> u64 {
    let scale = ((width * height) as f64 * fps / (1920.0 * 1080.0 * 60.0)).max(0.05).powf(0.75);
    ((f64::from(mbps) * 1e6 * scale) as u64).max(500_000)
}

/// Writes a smaller copy of `src` to `dest` and checks it plays for just as long, with the same sound. Gives up with
/// `media::Stopped` once `stop` says to.
pub fn compress(tools: &Tools, src: &Path, dest: &Path, mbps: u32, stop: &dyn Fn() -> bool) -> Result<()> {
    let before = media::probe(tools, src)?;
    encode(tools, src, &before, dest, bitrate(mbps, before.width, before.height, before.fps), None, stop)
}

/// Re-encodes `src` as HEVC at `rate` bits a second, optionally only from `start` to `end` seconds, frame-accurately.
/// `src` is only ever read. The result is checked for length, sound tracks and size before this returns.
#[allow(clippy::too_many_arguments)]
pub fn encode(tools: &Tools, src: &Path, before: &Probe, dest: &Path, rate: u64, range: Option<(f64, f64)>, stop: &dyn Fn() -> bool) -> Result<()> {
    let mut usable = encoders(tools);
    if usable.is_empty() {
        bail!("this PC has no HEVC encoder FFmpeg can use");
    }
    // One that refused a recording this session goes to the back, so it isn't tried first on every clip.
    let refused = REFUSED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    usable.sort_by_key(|e| refused.contains(&e.0));
    encode_any(tools, &usable, src, before, dest, rate, range, stop)
}

/// Encoders that passed the quick test but then refused a real recording.
static REFUSED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// Tries each encoder in turn until one makes a good copy: a graphics card's encoder can pass the quick test and still
/// refuse a real recording, and the processor's encoder at the end of the list takes anything.
#[allow(clippy::too_many_arguments)]
fn encode_any(tools: &Tools, usable: &[Encoder], src: &Path, before: &Probe, dest: &Path, rate: u64, range: Option<(f64, f64)>, stop: &dyn Fn() -> bool) -> Result<()> {
    let mut first_problem = None;
    for (i, &encoder) in usable.iter().enumerate() {
        // Some videos can't be decoded on the graphics card; those are read by the processor instead.
        let decodes = if encoder.1.is_empty() { &[false][..] } else { &[true, false][..] };
        for &gpu_decode in decodes {
            match encode_with(tools, encoder, gpu_decode, src, before, dest, rate, range, stop) {
                Ok(()) => {
                    if i > 0 {
                        tracing::info!("{} was made with {} instead", src.display(), encoder.0);
                    }
                    REFUSED.lock().unwrap_or_else(|e| e.into_inner()).retain(|n| *n != encoder.0);
                    return Ok(());
                }
                Err(e) if e.is::<media::Stopped>() => {
                    let _ = std::fs::remove_file(dest); // only ever our own unfinished file
                    return Err(e); // the encoder did nothing wrong
                }
                Err(e) => {
                    tracing::warn!("{} with {} ({}): {e:#}", src.display(), encoder.0, if gpu_decode { "graphics card decoding" } else { "processor decoding" });
                    first_problem.get_or_insert(e);
                }
            }
        }
        let mut refused = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
        if !refused.contains(&encoder.0) {
            refused.push(encoder.0);
        }
    }
    let _ = std::fs::remove_file(dest); // only ever our own unfinished file
    Err(first_problem.unwrap())
}

#[allow(clippy::too_many_arguments)]
fn encode_with(tools: &Tools, (name, decode, args): Encoder, gpu_decode: bool, src: &Path, before: &Probe, dest: &Path, rate: u64, range: Option<(f64, f64)>, stop: &dyn Fn() -> bool) -> Result<()> {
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
    c.args(["-map", "0:v:0"]);
    for track in &before.audio {
        c.args(["-map", &format!("0:a:{track}")]); // only tracks with sound in them: an empty one can't be copied
    }
    c.args(["-map_metadata", "0", "-c:v", name]).args(args);
    if !(gpu_decode && !decode.is_empty()) {
        c.args(["-pix_fmt", "yuv420p"]); // 8-bit, as each encoder was tested with; some refuse what a recording has
    }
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
    media::run_unless(c, allowed, stop).with_context(|| format!("{name} could not encode the clip"))?;
    let after = media::probe(tools, dest)?;
    let frame = 1.0 / before.fps.max(1.0);
    if (after.duration - wanted).abs() > 0.25 + frame || after.audio_tracks != before.audio_tracks || (after.width, after.height) != (before.width, before.height) {
        bail!("the new copy didn't match: expected {wanted:.2} s, got {:.2} s", after.duration);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs a clip: MEGAN_IN=clip.mp4 MEGAN_OUT=folder"]
    fn another_encoder_takes_over_when_one_refuses_a_recording() {
        let tools = media::find_tools(None).unwrap();
        let (src, out) = (std::env::var("MEGAN_IN").unwrap(), std::path::PathBuf::from(std::env::var("MEGAN_OUT").unwrap()));
        let before = media::probe(&tools, Path::new(&src)).unwrap();
        println!("sound tracks with sound: {:?}", before.audio);
        // Whichever this PC can't use goes first, as AMD's did on a friend's PC; the rest must still make the copy.
        let unusable: Vec<Encoder> = ENCODERS.into_iter().filter(|e| !works(&tools, e)).take(1).collect();
        let order: Vec<Encoder> = unusable.iter().copied().chain(encoders(&tools)).collect();
        println!("trying {:?}", order.iter().map(|e| e.0).collect::<Vec<_>>());
        let dest = out.join("fallback.mp4");
        encode_any(&tools, &order, Path::new(&src), &before, &dest, bitrate(6, before.width, before.height, before.fps), None, &|| false).unwrap();
        let after = media::probe(&tools, &dest).unwrap();
        assert_eq!(after.audio_tracks as usize, before.audio.len());
        println!("made {} bytes, {} s, {} sound tracks", std::fs::metadata(&dest).unwrap().len(), after.duration, after.audio_tracks);
    }
}

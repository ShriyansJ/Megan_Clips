//! Records what is playing, or your microphone, straight from Windows.
use super::buffer::{Buffer, RATE};
use super::video::now;
use crate::state::lock;
use anyhow::{anyhow, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use wasapi::{AudioClient, Direction, SampleType, StreamMode, WaveFormat};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Source {
    /// Everything except MEGAN itself, so its own sounds and clips you are watching stay out of new clips.
    Everything,
    /// One app and the processes it started.
    App(u32),
    Microphone,
}

/// Records until told to stop, starting over if a headset is unplugged or the default device changes.
pub fn run(source: Source, track: usize, buffer: &Mutex<Buffer>, trouble: &Mutex<Option<String>>, stop: &AtomicBool) {
    let _ = wasapi::initialize_mta();
    while !stop.load(Ordering::Relaxed) {
        match record(source, track, buffer, trouble, stop) {
            Ok(()) => return,
            Err(e) => {
                let text = match source {
                    Source::Microphone => "No microphone could be used",
                    _ => "The sound could not be recorded",
                };
                if lock(trouble).replace(text.into()).is_none() {
                    tracing::warn!("{source:?}: {e:#}");
                }
            }
        }
        for _ in 0..20 {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn client(source: Source) -> Result<AudioClient> {
    let fail = |e: wasapi::WasapiError| anyhow!("{e}");
    match source {
        Source::Microphone => AudioClient::new_default_device_client(Direction::Capture).map_err(fail),
        Source::App(pid) => AudioClient::new_application_loopback_client(pid, true).map_err(fail),
        // Leaving one app out needs Windows 10 2004; older versions record all of it.
        Source::Everything => AudioClient::new_application_loopback_client(std::process::id(), false)
            .or_else(|_| AudioClient::new_default_device_client(Direction::Render))
            .map_err(fail),
    }
}

fn record(source: Source, track: usize, buffer: &Mutex<Buffer>, trouble: &Mutex<Option<String>>, stop: &AtomicBool) -> Result<()> {
    let fail = |e: wasapi::WasapiError| anyhow!("{e}");
    let format = WaveFormat::new(16, 16, SampleType::Int, RATE as usize, 2, None);
    let mut client = client(source)?;
    client.initialize_client(&format, Direction::Capture, StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 2_000_000 }, None).map_err(fail)?;
    let event = client.set_get_eventhandle().map_err(fail)?;
    let capture = client.get_audiocaptureclient().map_err(fail)?;
    client.start_stream().map_err(fail)?;
    *lock(trouble) = None;
    let mut bytes = std::collections::VecDeque::new();
    while !stop.load(Ordering::Relaxed) {
        let _ = event.wait_for_event(200); // nothing arrives while nothing plays
        while capture.get_next_packet_size().map_err(fail)?.unwrap_or(0) > 0 {
            bytes.clear();
            let info = capture.read_from_device_to_deque(&mut bytes).map_err(fail)?;
            if info.flags.silent {
                continue;
            }
            let samples: Vec<i16> = bytes.make_contiguous().chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
            let heard = now();
            // Some drivers leave the time out, or give one that makes no sense.
            let time = info.timestamp as i64;
            let time = if (heard - time).abs() < 10_000_000 { time } else { heard - samples.len() as i64 / 2 * 10_000_000 / RATE };
            lock(buffer).push_sound(track, time, samples);
        }
    }
    let _ = client.stop_stream();
    Ok(())
}

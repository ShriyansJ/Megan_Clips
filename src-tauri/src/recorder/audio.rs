//! Records what is playing, or your microphone, straight from Windows.
use super::buffer::{Buffer, RATE};
use super::video::now;
use crate::state::lock;
use anyhow::{anyhow, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use wasapi::{AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};

#[derive(Clone, PartialEq, Debug)]
pub enum Source {
    /// Everything except MEGAN itself, so its own sounds and clips you are watching stay out of new clips.
    Everything,
    /// One app and the processes it started.
    App(u32),
    /// The microphone with this Windows id, or Windows' default one.
    Microphone(Option<String>),
}

/// A microphone you can choose.
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mic {
    pub id: String,
    pub name: String,
    /// Windows' default microphone right now.
    pub default: bool,
}

/// Every microphone that is plugged in and turned on.
pub fn mics() -> Vec<Mic> {
    let _ = wasapi::initialize_mta();
    let list = || -> Result<Vec<Mic>, wasapi::WasapiError> {
        let all = DeviceEnumerator::new()?;
        let default = all.get_default_device(Direction::Capture).and_then(|d| d.get_id()).ok();
        let found = all.get_device_collection(Direction::Capture)?;
        let mut mics = Vec::new();
        for i in 0..found.get_nbr_devices()? {
            let device = found.get_device_at_index(i)?;
            let (id, name) = (device.get_id()?, device.get_friendlyname().unwrap_or_else(|_| "Microphone".into()));
            mics.push(Mic { default: Some(&id) == default.as_ref(), id, name });
        }
        Ok(mics)
    };
    list().unwrap_or_else(|e| {
        tracing::warn!("microphones: {e}");
        Vec::new()
    })
}

/// Records until told to stop, starting over if a headset is unplugged or the default device changes.
pub fn run(source: Source, track: usize, buffer: &Mutex<Buffer>, trouble: &Mutex<Option<String>>, stop: &AtomicBool) {
    let _ = wasapi::initialize_mta();
    while !stop.load(Ordering::Relaxed) {
        match record(&source, track, buffer, trouble, stop) {
            Ok(()) => return,
            Err(e) => {
                let text = match source {
                    Source::Microphone(_) => "No microphone could be used",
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

/// The client to record from, and a note to show if it isn't quite what was asked for.
pub(super) fn client(source: &Source) -> Result<(AudioClient, Option<String>)> {
    let fail = |e: wasapi::WasapiError| anyhow!("{e}");
    let default_mic = || AudioClient::new_default_device_client(Direction::Capture).map_err(fail);
    match source {
        Source::Microphone(None) => Ok((default_mic()?, None)),
        Source::Microphone(Some(id)) => {
            let chosen = || -> Result<Option<AudioClient>, wasapi::WasapiError> {
                let found = DeviceEnumerator::new()?.get_device_collection(Direction::Capture)?;
                for i in 0..found.get_nbr_devices()? {
                    let device = found.get_device_at_index(i)?;
                    if device.get_id().is_ok_and(|d| &d == id) {
                        return device.get_iaudioclient().map(Some);
                    }
                }
                Ok(None)
            };
            match chosen() {
                Ok(Some(client)) => Ok((client, None)),
                // Unplugged: your voice still gets recorded, from whichever microphone Windows uses now.
                _ => Ok((default_mic()?, Some("Your chosen microphone isn't connected, so Windows' default one is being used".into()))),
            }
        }
        Source::App(pid) => AudioClient::new_application_loopback_client(*pid, true).map(|c| (c, None)).map_err(fail),
        // Leaving one app out needs Windows 10 2004; older versions record all of it.
        Source::Everything => AudioClient::new_application_loopback_client(std::process::id(), false)
            .or_else(|_| AudioClient::new_default_device_client(Direction::Render))
            .map(|c| (c, None))
            .map_err(fail),
    }
}

fn record(source: &Source, track: usize, buffer: &Mutex<Buffer>, trouble: &Mutex<Option<String>>, stop: &AtomicBool) -> Result<()> {
    let fail = |e: wasapi::WasapiError| anyhow!("{e}");
    let format = WaveFormat::new(16, 16, SampleType::Int, RATE as usize, 2, None);
    let (mut client, note) = client(source)?;
    client.initialize_client(&format, Direction::Capture, StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 2_000_000 }, None).map_err(fail)?;
    let event = client.set_get_eventhandle().map_err(fail)?;
    let capture = client.get_audiocaptureclient().map_err(fail)?;
    client.start_stream().map_err(fail)?;
    *lock(trouble) = note;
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

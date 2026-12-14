//! Clipping by voice: say "Megan, clip that" and the 30 seconds up to then are saved, the words included.
//! Only the voice it learned can do it: it hears you say the phrase a few times first, and after that each time the
//! phrase is heard it's checked against how you sounded. Everything happens on this PC.
mod fbank;
mod listen;
mod speaker;

use super::{save_in_background, wake, ClipSettings};
use crate::state::{lock, Core};
use anyhow::Result;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What Windows' speech recognition listens for. The comma isn't heard; it's written without one so it matches.
pub const PHRASE: &str = "Megan clip that";
/// How far back a clip saved by voice goes.
pub const SECONDS: u32 = 30;
/// Times you say the phrase while it learns your voice.
const TIMES: usize = 3;

/// What the interface shows.
#[derive(Clone, Debug, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct VoiceStatus {
    /// "off", "downloading", "learning", "unlearned", "listening", "waiting" (for something to clip) or "problem"
    pub state: &'static str,
    done: u64,
    total: u64,
    /// While learning: how many times you've been heard, of how many.
    heard: usize,
    of: usize,
    message: Option<String>,
}

enum Phase {
    Idle,
    Downloading(u64),
    /// How you sounded each time so far.
    Learning(Vec<Vec<f32>>),
    Problem(String),
}

struct Listener {
    stop: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<()>,
    trouble: Arc<Mutex<Option<String>>>,
}

pub struct Voice {
    phase: Mutex<Phase>,
    listener: Mutex<Option<Listener>>,
    cancel: Arc<AtomicBool>,
}

impl Default for Voice {
    fn default() -> Self {
        Self { phase: Mutex::new(Phase::Idle), listener: Mutex::new(None), cancel: Arc::default() }
    }
}

fn voiceprint_path(data: &Path) -> PathBuf {
    data.join("voiceprint.json")
}

fn voiceprint(data: &Path) -> Option<Vec<f32>> {
    let v: Vec<f32> = serde_json::from_slice(&std::fs::read(voiceprint_path(data)).ok()?).ok()?;
    (!v.is_empty()).then_some(v)
}

/// Whether it knows your voice.
pub fn learned(core: &Core) -> bool {
    voiceprint(&core.data).is_some()
}

/// Starts learning your voice, fetching the model that tells voices apart first if it isn't here yet.
pub fn learn(core: &Arc<Core>) {
    let voice = &core.recorder.voice;
    {
        let mut phase = lock(&voice.phase);
        if matches!(*phase, Phase::Downloading(_)) {
            return;
        }
        if speaker::installed(&core.data) {
            *phase = Phase::Learning(Vec::new());
            drop(phase);
            wake(core);
            return;
        }
        *phase = Phase::Downloading(0);
    }
    voice.cancel.store(false, Ordering::Relaxed);
    wake(core);
    let core = core.clone();
    std::thread::spawn(move || {
        let voice = &core.recorder.voice;
        let mut shown = 0;
        let result = speaker::download(&core.data, &voice.cancel, |done| {
            if let Phase::Downloading(d) = &mut *lock(&voice.phase) {
                *d = done;
            }
            // A wake-up for every hundredth is plenty for the progress bar.
            if done * 100 / speaker::SIZE != shown {
                shown = done * 100 / speaker::SIZE;
                wake(&core);
            }
        });
        let mut phase = lock(&voice.phase);
        if matches!(*phase, Phase::Downloading(_)) {
            *phase = match result {
                Ok(()) => Phase::Learning(Vec::new()),
                Err(e) => {
                    tracing::warn!("voice model download failed: {e:#}");
                    Phase::Problem(format!("The voice model couldn't be downloaded: {e:#}"))
                }
            };
        }
        drop(phase);
        wake(&core);
    });
}

/// Voice clipping was turned off: stops learning or downloading. What it learned is kept for next time.
pub fn turned_off(core: &Core) {
    let voice = &core.recorder.voice;
    voice.cancel.store(true, Ordering::Relaxed);
    *lock(&voice.phase) = Phase::Idle;
}

/// Starts or stops listening to match the settings and whether something is being clipped, and says how it's going.
/// The microphone is only listened to while it's needed: while learning, and while a game or app is being clipped.
pub fn keep(core: &Arc<Core>, s: &ClipSettings, clipping: bool) -> VoiceStatus {
    let voice = &core.recorder.voice;
    let learned = voiceprint(&core.data).is_some();
    let mut status = VoiceStatus { of: TIMES, ..Default::default() };
    let want = {
        let phase = lock(&voice.phase);
        status.state = match &*phase {
            _ if !s.voice => "off",
            Phase::Downloading(done) => {
                (status.done, status.total) = (*done, speaker::SIZE);
                "downloading"
            }
            Phase::Learning(heard) => {
                status.heard = heard.len();
                "learning"
            }
            Phase::Problem(message) => {
                status.message = Some(message.clone());
                "problem"
            }
            Phase::Idle if !learned => "unlearned",
            Phase::Idle if s.on && clipping => "listening",
            Phase::Idle => "waiting",
        };
        matches!(status.state, "learning" | "listening")
    };

    let mut slot = lock(&voice.listener);
    if slot.as_ref().is_some_and(|l| !want || l.thread.is_finished()) {
        let l = slot.take().unwrap();
        l.stop.store(true, Ordering::Relaxed);
        drop(slot);
        let _ = l.thread.join();
        slot = lock(&voice.listener);
    }
    if want && slot.is_none() {
        *slot = Some(start(core));
    }
    if let Some(trouble) = slot.as_ref().and_then(|l| lock(&l.trouble).clone()) {
        if status.state != "problem" {
            status.message = Some(trouble);
        }
    }
    status
}

/// MEGAN is closing.
pub fn shut_down(core: &Core) {
    turned_off(core);
    if let Some(l) = lock(&core.recorder.voice.listener).take() {
        l.stop.store(true, Ordering::Relaxed);
        let _ = l.thread.join();
    }
}

fn start(core: &Arc<Core>) -> Listener {
    let (stop, trouble) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)));
    let (core, halt, problem) = (core.clone(), stop.clone(), trouble.clone());
    let thread = std::thread::Builder::new()
        .name("voice".into())
        .spawn(move || {
            let mut model = None;
            while !halt.load(Ordering::Relaxed) {
                let mut run = || -> Result<()> {
                    if model.is_none() {
                        model = Some(speaker::Model::load(&core.data)?);
                    }
                    let model = model.as_mut().unwrap();
                    listen::run(&halt, || *lock(&problem) = None, |phrase| heard(&core, model, &phrase))
                };
                match run() {
                    Ok(()) => return,
                    Err(e) => {
                        let message = format!("{e:#}");
                        if lock(&problem).replace(message.clone()).as_ref() != Some(&message) {
                            tracing::warn!("voice clipping: {message}");
                            wake(&core);
                        }
                    }
                }
                for _ in 0..30 {
                    if halt.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        })
        .expect("spawn voice listener");
    Listener { stop, thread, trouble }
}

/// The phrase was heard. While learning, it's one more example of your voice; after that, it saves a clip if it's you.
fn heard(core: &Arc<Core>, model: &mut speaker::Model, phrase: &[f32]) {
    if !listen::audible(phrase) {
        return;
    }
    let me = match model.embed(phrase) {
        Ok(v) => v,
        Err(e) => return tracing::warn!("voice: {e:#}"),
    };
    let mut phase = lock(&core.recorder.voice.phase);
    if let Phase::Learning(heard) = &mut *phase {
        heard.push(me);
        if heard.len() >= TIMES {
            let print = speaker::unit((0..heard[0].len()).map(|i| heard.iter().map(|h| h[i]).sum()).collect());
            let saved = serde_json::to_vec(&print).map_err(anyhow::Error::from).and_then(|j| Ok(std::fs::write(voiceprint_path(&core.data), j)?));
            *phase = match saved {
                Ok(()) => Phase::Idle,
                Err(e) => Phase::Problem(format!("Your voice couldn't be saved: {e:#}")),
            };
        }
        drop(phase);
        wake(core);
        return;
    }
    drop(phase);
    let Some(print) = voiceprint(&core.data) else { return };
    let score = speaker::similarity(&print, &me);
    tracing::info!("voice: phrase heard, {score:.2} like you");
    if score >= speaker::MATCH {
        save_in_background(core, SECONDS);
    } else if core.settings().clip.notice {
        super::notice("Not saved", "That didn't sound like you", false);
    }
}

//! Clipping: keeps the last moments of a game, app or screen in memory, and saves them when you press one of your hotkeys.
mod apps;
mod audio;
mod buffer;
pub(crate) mod compress;
mod notice;
mod encoder;
mod save;
mod video;
mod voice;

use crate::state::{lock, Core};
use anyhow::{anyhow, Result};
use buffer::Buffer;
pub use buffer::RECORDER;
pub use voice::{learn as learn_voice, learned as voice_learned, turned_off as voice_off};

/// The small corner card, for news from the rest of MEGAN while its window may be hidden.
pub fn notice(title: &str, detail: &str, good: bool) {
    notice::show(title, detail, good);
}
pub use save::{default_folders, ensure_folder, first_usable, folder, is_inside, save_in_background, usable, why_not};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tauri::Emitter;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use video::{End, Output, Params};

// ---------------------------------------------------------------- settings

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Game,
    App,
    Screen,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Sound {
    Everything,
    App,
    None,
}

/// The shape of saved clips.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Aspect {
    /// The shape the game runs in.
    #[default]
    Game,
    /// 16:9, the whole picture squashed or stretched to fill it.
    Stretch,
    /// 16:9, the whole picture with black bars where it doesn't fill it.
    Fit,
    /// 16:9, filled by the middle of the picture, losing what sticks out.
    Crop,
}

/// A hotkey and how far back the clip it saves goes. Keys are empty when the hotkey isn't set.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Bind {
    pub keys: String,
    pub seconds: u32,
}

impl Bind {
    fn new(keys: &str, seconds: u32) -> Self {
        Self { keys: keys.into(), seconds }
    }
}

pub const BINDS: usize = 4;
/// Any length in between can be typed in.
pub const MIN_SECONDS: u32 = 5;
pub const MAX_SECONDS: u32 = 600;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ClipSettings {
    pub on: bool,
    pub mode: Mode,
    /// The chosen app, remembered by its program so it is found again next time it opens.
    pub app: Option<String>,
    pub app_title: Option<String>,
    /// Windows' name for the screen; empty means the main one.
    pub screen: Option<String>,
    /// Always four. The longest decides how much is kept in memory.
    pub binds: Vec<Bind>,
    /// From before there were four hotkeys; read once and moved into `binds`.
    #[serde(skip_serializing, rename = "hotkey")]
    pub old_hotkey: Option<String>,
    #[serde(skip_serializing, rename = "seconds")]
    pub old_seconds: Option<u32>,
    pub fps: u32,
    /// Tallest picture to record; 0 keeps the original size.
    pub height: u32,
    pub aspect: Aspect,
    /// Megabits a second for 1080p at 60 frames.
    pub quality: u32,
    /// Saved clips are made smaller with HEVC at this many megabits a second for 1080p at 60 frames; 0 keeps them as recorded.
    pub compress: u32,
    pub sound: Sound,
    pub mic: bool,
    /// Windows' id for the microphone to record; empty for whichever Windows uses.
    pub mic_device: Option<String>,
    /// How loud your microphone is in clips, in percent.
    pub mic_volume: u32,
    pub chime: bool,
    /// A small card in the corner of the screen when a clip is saved.
    pub notice: bool,
    /// Saying "Megan, clip that" saves the last 30 seconds, if it's your voice.
    pub voice: bool,
    /// Closing the window leaves clipping on, in the notification area.
    pub keep_running: bool,
    pub folder: Option<String>,
    pub always: Vec<String>,
    pub never: Vec<String>,
}

impl Default for ClipSettings {
    fn default() -> Self {
        Self {
            on: false,
            mode: Mode::Game,
            app: None,
            app_title: None,
            screen: None,
            binds: default_binds(),
            old_hotkey: None,
            old_seconds: None,
            fps: 60,
            height: 0,
            aspect: Aspect::Game,
            quality: 20,
            compress: 6,
            sound: Sound::Everything,
            mic: false,
            mic_device: None,
            mic_volume: 100,
            chime: true,
            notice: true,
            voice: true,
            keep_running: true,
            folder: None,
            always: vec![],
            never: vec![],
        }
    }
}

/// Alt+F10 is left alone because NVIDIA's overlay uses it.
fn default_binds() -> Vec<Bind> {
    vec![Bind::new("Alt+F8", 15), Bind::new("Alt+F9", 30), Bind::new("Alt+F11", 60), Bind::new("Alt+F12", 120)]
}

impl ClipSettings {
    /// How far back the longest hotkey, or your voice, reaches, which is how much is kept.
    pub fn longest(&self) -> u32 {
        let keys = self.binds.iter().map(|b| b.seconds).max().unwrap_or(30);
        if self.voice { keys.max(voice::SECONDS) } else { keys }
    }

    pub fn sanitise(mut self) -> Self {
        let defaults = default_binds();
        self.binds.truncate(BINDS);
        self.binds.extend(defaults[self.binds.len()..].iter().cloned());
        let (old_keys, old_seconds) = (self.old_hotkey.take(), self.old_seconds.take());
        if old_keys.is_some() || old_seconds.is_some() {
            // The single hotkey you had becomes the second of the four, the one it already matched.
            self.binds[1] = Bind::new(old_keys.as_deref().unwrap_or("Alt+F9"), old_seconds.unwrap_or(30));
        }
        let mut seen = std::collections::HashSet::new();
        for b in &mut self.binds {
            b.seconds = b.seconds.clamp(MIN_SECONDS, MAX_SECONDS);
            // A shortcut Windows can't take, or one already given to another length, is left unset.
            match b.keys.parse::<Shortcut>() {
                Ok(k) if seen.insert(k.id()) => {}
                _ => b.keys.clear(),
            }
        }
        self.fps = if [30, 60, 120].contains(&self.fps) { self.fps } else { 60 };
        self.height = if self.height == 0 { 0 } else { self.height.clamp(480, 4320) };
        self.quality = self.quality.clamp(4, 80);
        self.mic_volume = self.mic_volume.min(400);
        self.compress = if self.compress == 0 { 0 } else { self.compress.clamp(2, 30) };
        self
    }
}

// ---------------------------------------------------------------- state

/// What the interface shows.
#[derive(Clone, Debug, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// "off", "waiting", "starting", "clipping" or "problem"
    pub state: &'static str,
    /// The game, app or screen; or what is being waited for.
    pub name: Option<String>,
    exe: Option<String>,
    message: Option<String>,
    width: u32,
    height: u32,
    encoder: Option<String>,
    sound_trouble: Option<String>,
    mic_trouble: Option<String>,
    /// The picture has been completely black for a while, which usually means exclusive fullscreen.
    black: bool,
    /// One for each hotkey.
    hotkey_trouble: Vec<Option<String>>,
    voice: voice::VoiceStatus,
}

#[derive(Clone, PartialEq)]
struct Plan {
    params: Params,
    sound: Option<audio::Source>,
    mic: Option<audio::Source>,
    name: String,
    exe: Option<String>,
}

type Ended = Arc<Mutex<Option<Result<End>>>>;
type Trouble = Arc<Mutex<Option<String>>>;

struct Session {
    plan: Plan,
    buffer: Arc<Mutex<Buffer>>,
    output: Arc<Output>,
    stop: Arc<AtomicBool>,
    ended: Ended,
    trouble: [Trouble; 2],
    threads: Vec<std::thread::JoinHandle<()>>,
}

#[derive(Default)]
pub struct Recorder {
    session: Mutex<Option<Session>>,
    /// What a game left behind when it closed, so a crash doesn't take the moment with it.
    last: Mutex<Option<(Instant, Held)>>,
    status: Mutex<Status>,
    hotkey_trouble: Mutex<Vec<Option<String>>>,
    wake: (Mutex<bool>, Condvar),
    quit: AtomicBool,
    pressed: Mutex<Option<Instant>>,
    voice: voice::Voice,
}

/// A recording that can be saved: its buffer, its name, and whether that name is a window's.
type Held = (Arc<Mutex<Buffer>>, String, bool);
const LINGER: Duration = Duration::from_secs(60);

impl Session {
    fn held(&self) -> Held {
        (self.buffer.clone(), self.plan.name.clone(), self.plan.exe.is_some())
    }

    /// `dir` is where the recording is kept while it waits to be clipped.
    fn start(plan: Plan, seconds: u32, dir: &std::path::Path) -> Self {
        let buffer = Arc::new(Mutex::new(Buffer::new(video::now(), i64::from(plan.params.fps), i64::from(seconds)).on_disk(dir)));
        let (output, stop, ended) = (Arc::<Output>::default(), Arc::<AtomicBool>::default(), Ended::default());
        let trouble: [Trouble; 2] = Default::default();
        let mut threads = vec![{
            let (params, buffer, output, stop, ended) = (plan.params.clone(), buffer.clone(), output.clone(), stop.clone(), ended.clone());
            std::thread::spawn(move || {
                let run = std::panic::AssertUnwindSafe(|| video::run(&params, &buffer, &output, &stop));
                let end = std::panic::catch_unwind(run).unwrap_or_else(|_| Err(anyhow!("the recorder stopped unexpectedly")));
                *lock(&ended) = Some(end);
            })
        }];
        for (track, source) in [(0, plan.sound.clone()), (1, plan.mic.clone())] {
            if let Some(source) = source {
                let (buffer, trouble, stop) = (buffer.clone(), trouble[track].clone(), stop.clone());
                threads.push(std::thread::spawn(move || audio::run(source, track, &buffer, &trouble, &stop)));
            }
        }
        Self { plan, buffer, output, stop, ended, trouble, threads }
    }

    fn finish(self) {
        self.stop.store(true, Ordering::Relaxed);
        for t in self.threads {
            let _ = t.join();
        }
    }
}

// ---------------------------------------------------------------- choosing what to record

enum Want {
    Off,
    Waiting(Option<String>),
    Record(Plan),
}

fn decide(s: &ClipSettings, current: Option<&Plan>) -> Want {
    if !s.on {
        return Want::Off;
    }
    let plan = |source: video::Source, pid: Option<u32>, name: String, exe: Option<String>| {
        let sound = match s.sound {
            Sound::None => None,
            Sound::App => Some(pid.map_or(audio::Source::Everything, audio::Source::App)),
            Sound::Everything => Some(audio::Source::Everything),
        };
        Want::Record(Plan { params: Params { source, fps: s.fps, height: s.height, aspect: s.aspect, quality: s.quality * 1_000_000 }, sound, mic: s.mic.then(|| audio::Source::Microphone(s.mic_device.clone())), name, exe })
    };
    if s.mode == Mode::Screen {
        let screens = apps::screens();
        let chosen = screens.iter().find(|m| Some(&m.id) == s.screen.as_ref()).or_else(|| screens.iter().find(|m| m.primary)).or(screens.first());
        return chosen.map_or(Want::Waiting(None), |m| plan(video::Source::Screen(m.handle), None, "Screen".into(), None));
    }
    let open: Vec<apps::App> = apps::windows(&s.always, &s.never)
        .into_iter()
        .filter(|a| match s.mode {
            Mode::App => s.app.as_ref().is_some_and(|e| e.eq_ignore_ascii_case(&a.exe)),
            _ => a.game,
        })
        .collect();
    let front = apps::foreground();
    let already = |a: &&apps::App| current.is_some_and(|p| p.params.source == video::Source::Window(a.hwnd));
    // The one you are looking at, then whatever is already being recorded, then anything that is open.
    let pick = open.iter().find(|a| a.hwnd == front && !a.minimised).or_else(|| open.iter().find(already)).or_else(|| open.iter().find(|a| !a.minimised));
    match pick {
        Some(a) => {
            // A recording keeps the name it started with: titles change while you play.
            let name = current.filter(|_| already(&a)).map_or(&a.title, |p| &p.name);
            plan(video::Source::Window(a.hwnd), Some(a.pid), name.clone(), Some(a.exe.clone()))
        }
        None => Want::Waiting(s.app_title.clone().filter(|_| s.mode == Mode::App)),
    }
}

/// Follows the settings and the windows that are open, starting and stopping recordings to match.
pub fn start(core: &Arc<Core>) {
    let core = core.clone();
    std::thread::Builder::new().name("recorder".into()).spawn(move || supervise(&core)).expect("spawn recorder");
}

fn supervise(core: &Arc<Core>) {
    let r = &core.recorder;
    let (mut problem, mut retry) = (None::<String>, Instant::now());
    while !r.quit.load(Ordering::Relaxed) {
        let s = core.settings().clip;
        let current = lock(&r.session).as_ref().map(|x| x.plan.clone());
        let want = decide(&s, current.as_ref());

        // Recordings are stopped outside the lock, so the interface and the hotkey never wait for one to wind down.
        let mut slot = lock(&r.session);
        let ended = slot.as_ref().and_then(|x| lock(&x.ended).take());
        let replaced = !matches!((&want, &current), (Want::Record(a), Some(b)) if a == b);
        let old = if ended.is_some() || replaced { slot.take() } else { None };
        drop(slot);
        let mut last = lock(&r.last);
        if !s.on || last.as_ref().is_some_and(|(at, _)| at.elapsed() > LINGER) {
            *last = None;
        }
        if let Some(old) = old {
            if matches!(ended, Some(Ok(End::Closed))) {
                *last = Some((Instant::now(), old.held()));
            }
            drop(last);
            old.finish();
        } else {
            drop(last);
        }
        match ended {
            Some(Ok(how)) => tracing::info!("clipping ended: {how:?}"),
            Some(Err(e)) => {
                tracing::warn!("clipping failed: {e:#}");
                problem = Some(sentence(&format!("{e:#}")));
                retry = Instant::now() + Duration::from_secs(5);
            }
            None => {}
        }

        let mut status = Status { hotkey_trouble: lock(&r.hotkey_trouble).clone(), ..Default::default() };
        match want {
            Want::Off => (status.state, problem) = ("off", None),
            Want::Waiting(name) => (status.state, status.name, problem) = ("waiting", name, None),
            Want::Record(p) => {
                (status.name, status.exe) = (Some(p.name.clone()), p.exe.clone());
                let mut slot = lock(&r.session);
                if slot.is_none() && Instant::now() >= retry {
                    *slot = Some(Session::start(p, s.longest(), &recording_dir(core)));
                }
                if let Some(x) = slot.as_ref() {
                    let held = {
                        let mut b = lock(&x.buffer);
                        b.seconds = i64::from(s.longest());
                        b.held()
                    };
                    if held > 0.0 {
                        (status.state, problem) = ("clipping", None);
                        if let Some((w, h, encoder)) = lock(&x.output.size).clone() {
                            (status.width, status.height, status.encoder) = (w, h, Some(encoder));
                        }
                        status.black = x.output.black.load(Ordering::Relaxed);
                    }
                    (status.sound_trouble, status.mic_trouble) = (lock(&x.trouble[0]).clone(), lock(&x.trouble[1]).clone());
                }
                if status.state.is_empty() {
                    status.state = if problem.is_some() { "problem" } else { "starting" };
                }
                status.message = problem.clone();
            }
        }
        status.voice = voice::keep(core, &s, status.state == "clipping");
        let wait = Duration::from_millis(if status.state == "starting" { 250 } else { 1500 });
        if std::mem::replace(&mut *lock(&r.status), status.clone()) != status {
            let _ = core.app.emit("recorder", &status);
            crate::tray::refresh(core, &status);
        }
        let guard = lock(&r.wake.0);
        let (mut woken, _) = r.wake.1.wait_timeout_while(guard, wait, |w| !*w).unwrap_or_else(|e| e.into_inner());
        *woken = false;
    }
    let last = lock(&r.session).take();
    if let Some(s) = last {
        s.finish();
    }
    voice::shut_down(core);
}

fn sentence(text: &str) -> String {
    let mut c = text.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

pub fn wake(core: &Core) {
    *lock(&core.recorder.wake.0) = true;
    core.recorder.wake.1.notify_all();
}

pub fn quit(core: &Core) {
    core.recorder.quit.store(true, Ordering::Relaxed);
    wake(core);
}

pub fn status(core: &Core) -> Status {
    lock(&core.recorder.status).clone()
}

/// Whether you are in the middle of the game or app being clipped. Heavy work waits until you aren't.
/// Whether library work should wait: you're playing, and haven't asked for it to carry on anyway.
pub fn library_should_wait(core: &Core) -> bool {
    !core.settings().work_while_playing && in_a_game(core)
}

/// Whether you're playing right now: a game, or anything fullscreen, is in front, whether or not it's being clipped.
pub fn in_a_game(core: &Core) -> bool {
    let clipped = matches!(lock(&core.recorder.session).as_ref().map(|s| s.plan.params.source), Some(video::Source::Window(h)) if h == apps::foreground());
    let s = core.settings().clip;
    clipped || apps::game_in_front(&s.always, &s.never)
}

/// MEGAN's cache, emptied every time it starts, so nothing is left behind after a crash.
fn recording_dir(core: &Core) -> std::path::PathBuf {
    core.cache.join("tmp").join("recording")
}

/// Seconds held, and the bytes they take in memory and on disk.
pub fn held(core: &Core) -> (f64, usize, usize) {
    lock(&core.recorder.session).as_ref().map_or((0.0, 0, 0), |s| {
        let b = lock(&s.buffer);
        let (memory, disk) = b.bytes();
        (b.held(), memory, disk)
    })
}

/// The newest small picture of what is being recorded, and a request for the next one.
pub fn preview(core: &Core) -> Option<Vec<u8>> {
    let s = lock(&core.recorder.session);
    let out = &s.as_ref()?.output;
    out.preview_wanted.store(true, Ordering::Relaxed);
    let newest = lock(&out.preview).clone();
    newest
}

#[derive(Serialize)]
pub struct Choices {
    apps: Vec<apps::App>,
    screens: Vec<apps::Screen>,
    mics: Vec<audio::Mic>,
}

pub fn choices(core: &Core) -> Choices {
    let s = core.settings().clip;
    let mut apps = apps::windows(&s.always, &s.never);
    let mut seen = std::collections::HashSet::new();
    apps.retain(|a| seen.insert(a.exe.to_lowercase())); // one entry per program: its frontmost window
    Choices { apps, screens: apps::screens(), mics: audio::mics() }
}

// ---------------------------------------------------------------- hotkeys

/// Registers the hotkeys with Windows. Each also works with Shift or Ctrl held, because you may be sprinting or crouching,
/// unless that combination is one of your other hotkeys.
pub fn apply_hotkey(core: &Arc<Core>) {
    let keys = core.app.global_shortcut();
    let _ = keys.unregister_all();
    let s = core.settings().clip;
    let mut trouble = vec![None; s.binds.len()];
    if s.on {
        let mains: Vec<Option<Shortcut>> = s.binds.iter().map(|b| b.keys.parse().ok()).collect();
        let mut taken = std::collections::HashSet::new();
        for extra in [Modifiers::empty(), Modifiers::SHIFT, Modifiers::CONTROL] {
            for (i, (main, bind)) in mains.iter().zip(&s.binds).enumerate() {
                let Some(main) = main else { continue };
                if !extra.is_empty() && main.mods.contains(extra) {
                    continue;
                }
                let shortcut = Shortcut::new(Some(main.mods | extra), main.key);
                if !taken.insert(shortcut.id()) {
                    continue;
                }
                let (inner, seconds) = (core.clone(), bind.seconds);
                let result = keys.on_shortcut(shortcut, move |_, _, event| {
                    if event.state == ShortcutState::Pressed {
                        save_in_background(&inner, seconds);
                    }
                });
                if let (Err(e), true) = (result, extra.is_empty()) {
                    tracing::warn!("hotkey {}: {e}", bind.keys);
                    trouble[i] = Some("Another program is already using these keys. Choose different ones.".to_string());
                }
            }
        }
    }
    *lock(&core.recorder.hotkey_trouble) = trouble;
    wake(core);
}

/// "Alt + K" for "Alt+KeyK", as the window shows it.
pub fn keys_label(keys: &str) -> String {
    let key = |k: &str| match k.strip_prefix("Key").or_else(|| k.strip_prefix("Digit")).or_else(|| k.strip_prefix("Arrow")) {
        Some(rest) => rest.to_string(),
        None => k.replace("Numpad", "Num "),
    };
    keys.split('+').map(key).collect::<Vec<_>>().join(" + ")
}

/// "30 seconds", "2 minutes", "2 min 15 s": the same words the window uses.
pub fn length(seconds: u32) -> String {
    match (seconds / 60, seconds % 60) {
        (1, 0) => "1 minute".into(),
        (m, 0) if m > 0 => format!("{m} minutes"),
        (m, s) if m < 2 => format!("{} seconds", m * 60 + s),
        (m, s) => format!("{m} min {s} s"),
    }
}

#[cfg(test)]
mod tests;

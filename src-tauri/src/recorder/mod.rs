//! Clipping: keeps the last moments of a game, app or screen in memory, and saves them when you press one of your hotkeys.
mod apps;
mod audio;
mod buffer;
pub(crate) mod compress;
mod direct;
mod notice;
mod encoder;
mod save;
pub(crate) mod shrink;
mod video;
mod voice;

use crate::presence::Subject;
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

/// The most hotkeys there can be.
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
    /// One to four. The longest decides how much is kept.
    pub binds: Vec<Bind>,
    /// Starts and stops a recording. Empty when it has no keys.
    pub record_keys: String,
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
            record_keys: DEFAULT_RECORD_KEYS.into(),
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

/// Next to the clip hotkeys, and not one NVIDIA's or Windows' own recorders use.
pub const DEFAULT_RECORD_KEYS: &str = "Alt+F7";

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
        self.binds.truncate(BINDS);
        if self.binds.is_empty() {
            self.binds = default_binds();
        }
        let (old_keys, old_seconds) = (self.old_hotkey.take(), self.old_seconds.take());
        if old_keys.is_some() || old_seconds.is_some() {
            // The single hotkey you had becomes the second of the four, the one it already matched.
            self.binds = default_binds();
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
        // The same for recording, which gives way to the clip hotkeys if they share keys.
        match self.record_keys.parse::<Shortcut>() {
            Ok(k) if seen.insert(k.id()) => {}
            _ => self.record_keys.clear(),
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
    pub exe: Option<String>,
    message: Option<String>,
    width: u32,
    height: u32,
    encoder: Option<String>,
    sound_trouble: Option<String>,
    mic_trouble: Option<String>,
    /// The picture has been completely black for a while, which usually means exclusive fullscreen.
    black: bool,
    /// One for each hotkey, then one for the recording hotkey.
    hotkey_trouble: Vec<Option<String>>,
    voice: voice::VoiceStatus,
    /// When the recording going on now began, in milliseconds since 1970.
    pub recording_since: Option<i64>,
    /// How big that recording is so far.
    recording_bytes: u64,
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
    /// The recording going on now.
    recording: Mutex<Option<Recording>>,
    /// When recording was last started or stopped, so a held or bounced key doesn't do both.
    toggled: Mutex<Option<Instant>>,
    /// Recordings stopped but not yet safely in your clips folder. MEGAN waits for them before it closes.
    pending: (Mutex<usize>, Condvar),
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

    /// Waits for it to wind down, but not for ever: a graphics card that stopped answering never lets its thread go.
    fn finish(self, patience: Duration) {
        self.stop.store(true, Ordering::Relaxed);
        let asked = Instant::now();
        for t in self.threads {
            while !t.is_finished() && asked.elapsed() < patience {
                std::thread::sleep(Duration::from_millis(5));
            }
            if t.is_finished() {
                let _ = t.join();
            } else {
                tracing::warn!("part of the recorder didn't stop, so it's left behind");
                lock(&self.buffer).abandon();
            }
        }
    }
}

/// How long a session is given to stop.
const WIND_DOWN: Duration = Duration::from_secs(5);
/// No new picture for this long means the recorder is stuck. It repeats the last one when nothing moves, and gives up by
/// itself after eight seconds without a first one.
const STUCK: Duration = Duration::from_secs(15);

/// Notices when pictures stop coming, which can happen when the PC sleeps: the graphics card never answers, while the
/// sound carries on and piles up.
#[derive(Default)]
struct Watch {
    frame: Option<i64>,
    quiet: Duration,
}

impl Watch {
    /// `since` is the time since it last looked. Only a little of it counts, as the PC may have been asleep in between.
    fn stuck(&mut self, frame: Option<i64>, since: Duration) -> bool {
        if frame == self.frame {
            self.quiet += since.min(Duration::from_secs(2));
        } else {
            *self = Self { frame, quiet: Duration::ZERO };
        }
        self.quiet > STUCK
    }
}

// ---------------------------------------------------------------- choosing what to record

enum Want {
    Off,
    Waiting(Option<String>),
    Record(Plan),
}

/// While `recording`, whatever is being recorded stays chosen as long as it's open, even when you look at something else.
fn decide(s: &ClipSettings, current: Option<&Plan>, recording: bool) -> Want {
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
    let looking = || open.iter().find(|a| a.hwnd == front && !a.minimised);
    let pick = if recording { open.iter().find(already).or_else(looking) } else { looking().or_else(|| open.iter().find(already)) };
    let pick = pick.or_else(|| open.iter().find(|a| !a.minimised));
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
    let (mut watch, mut looked, mut stuck_before) = (Watch::default(), Instant::now(), 0u32);
    while !r.quit.load(Ordering::Relaxed) {
        let s = core.settings().clip;
        let current = lock(&r.session).as_ref().map(|x| x.plan.clone());
        let recorded = lock(&r.recording).as_ref().map(|x| x.held.0.clone());
        let want = decide(&s, current.as_ref(), recorded.is_some());

        // Recordings are stopped outside the lock, so the interface and the hotkey never wait for one to wind down.
        let mut slot = lock(&r.session);
        let ended = slot.as_ref().and_then(|x| lock(&x.ended).take());
        let replaced = !matches!((&want, &current), (Want::Record(a), Some(b)) if a == b);
        let since = std::mem::replace(&mut looked, Instant::now()).elapsed();
        let frame = slot.as_ref().and_then(|x| lock(&x.buffer).last_frame());
        let stuck = slot.is_some() && watch.stuck(frame, since) && ended.is_none();
        let old = if ended.is_some() || replaced || stuck { slot.take() } else { None };
        if old.is_some() || slot.is_none() {
            watch = Watch::default();
        }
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
            // A recording ends with the session it's in, and is saved.
            if recorded.as_ref().is_some_and(|b| Arc::ptr_eq(b, &old.buffer)) {
                let why = match (&ended, &want) {
                    (Some(Ok(End::Closed)), _) => format!("{} closed", old.plan.name),
                    (Some(Err(_)), _) => "The recorder stopped".into(),
                    _ if stuck => "The recorder stopped".into(),
                    (None, Want::Off) => "Clipping was turned off".into(),
                    _ => "What's being recorded changed".into(),
                };
                stop_recording(core, Some(why));
            }
            old.finish(WIND_DOWN);
        } else {
            drop(last);
        }
        if stuck {
            // Longer each time in a row, as each one leaves a stuck thread behind.
            let wait = Duration::from_secs(1 << (2 * stuck_before).min(8));
            stuck_before += 1;
            tracing::warn!("no picture for {} s, so clipping starts again in {} s", STUCK.as_secs(), wait.as_secs());
            problem = Some("Your graphics card stopped sending pictures, so clipping is starting again.".into());
            retry = Instant::now() + wait;
        } else if watch.frame.is_some() && watch.quiet.is_zero() {
            stuck_before = 0;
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
        let (mut stop_why, mut subject) = (None, None);
        match want {
            Want::Off => (status.state, problem) = ("off", None),
            Want::Waiting(name) => (status.state, status.name, problem) = ("waiting", name, None),
            Want::Record(p) => {
                (status.name, status.exe) = (Some(p.name.clone()), p.exe.clone());
                subject = Some(subject_of(core, &s, &p));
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
                    (stop_why, status.recording_bytes) = recording_progress(core, x);
                }
                if status.state.is_empty() {
                    status.state = if problem.is_some() { "problem" } else { "starting" };
                }
                status.message = problem.clone();
            }
        }
        if let Some(why) = stop_why {
            stop_recording(core, Some(why));
        }
        status.recording_since = lock(&r.recording).as_ref().map(|x| x.began.timestamp_millis());
        status.voice = voice::keep(core, &s, status.state == "clipping");
        crate::presence::follow(core, &status, subject);
        let wait = Duration::from_millis(if status.state == "starting" { 250 } else { 1500 });
        let before = std::mem::replace(&mut *lock(&r.status), status.clone());
        if before != status {
            let _ = core.app.emit("recorder", &status);
            // The size changes all the time while recording; the icon by the clock doesn't show it.
            let still = |s: &Status| Status { recording_bytes: 0, ..s.clone() };
            if still(&before) != still(&status) {
                crate::tray::refresh(core, &status);
            }
        }
        let guard = lock(&r.wake.0);
        let (mut woken, _) = r.wake.1.wait_timeout_while(guard, wait, |w| !*w).unwrap_or_else(|e| e.into_inner());
        *woken = false;
    }
    let last = lock(&r.session).take();
    if let Some(s) = last {
        s.finish(WIND_DOWN);
    }
    voice::shut_down(core);
}

/// What's being clipped, for your Discord profile. On a whole screen, that's whatever is in front on it.
fn subject_of(core: &Core, s: &ClipSettings, plan: &Plan) -> Subject {
    let of = |title: &str, exe: &str, game: bool, chosen: bool| {
        let name = if game { title.to_owned() } else { apps::program_name(exe) };
        Subject::Program { name, exe: exe.to_owned(), game, chosen }
    };
    match (plan.params.source, &plan.exe) {
        (video::Source::Window(_), Some(exe)) => of(&plan.name, exe, s.mode == Mode::Game || apps::known_game(exe, &s.always, &s.never), true),
        (video::Source::Screen(screen), _) if core.settings().discord_presence => {
            apps::on_screen(screen, &s.always, &s.never).map_or(Subject::Screen, |a| of(&a.title, &a.exe, a.game, false))
        }
        _ => Subject::Screen,
    }
}

fn sentence(text: &str) -> String {
    let mut c = text.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

pub fn wake(core: &Core) {
    *lock(&core.recorder.wake.0) = true;
    core.recorder.wake.1.notify_all();
}

/// Stops for good as MEGAN closes. A recording going on is saved first, as recorded, and one stopped a moment ago is
/// finished being written, so closing never loses either.
pub fn quit(core: &Arc<Core>) {
    core.recorder.quit.store(true, Ordering::Relaxed);
    crate::checks::quit(core);
    wake(core);
    let rec = lock(&core.recorder.recording).take();
    if let Some(rec) = rec {
        tracing::info!("saving the recording before closing");
        save::recording_saved(core, save::save_recording(core, rec, None), None);
    }
    let (count, done) = &core.recorder.pending;
    let _ = done.wait_timeout_while(lock(count), Duration::from_secs(600), |n| *n > 0);
}

/// MEGAN is closing, so nothing new should be started.
pub fn quitting(core: &Core) -> bool {
    core.recorder.quit.load(Ordering::Relaxed)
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

// ---------------------------------------------------------------- recording

/// A recording: everything from frame `from` on, in the session it started in. It uses the same recording clips come
/// from, told to keep everything from `from` rather than only the last moments, so it costs the game nothing extra.
pub(crate) struct Recording {
    held: Held,
    from: i64,
    began: chrono::DateTime<chrono::Local>,
}

/// A recording stops by itself after this long, so one left running can't fill the disk overnight.
const MAX_RECORDING: Duration = Duration::from_secs(8 * 3600);
/// Room kept free on the cache's drive. Saving a recording needs about as much again as it takes, so that's kept too.
const SPARE: u64 = 2 << 30;
/// Recordings belong on disk. If more than this is waiting in memory, writing to disk has failed.
const MOST_IN_MEMORY: usize = 1 << 30;

pub fn is_recording(core: &Core) -> bool {
    lock(&core.recorder.recording).is_some()
}

/// Starts a recording, or stops the one going on and saves it.
pub fn toggle_recording(core: &Arc<Core>) -> Result<()> {
    {
        let mut last = lock(&core.recorder.toggled);
        if last.is_some_and(|t| t.elapsed() < Duration::from_millis(700)) {
            return Ok(()); // a bounced or held key
        }
        *last = Some(Instant::now());
    }
    if is_recording(core) {
        stop_recording(core, None);
        Ok(())
    } else {
        start_recording(core)
    }
}

/// The same as `toggle_recording`, for a hotkey or the tray, where a problem can only be shown on the card.
pub fn toggle_recording_in_background(core: &Arc<Core>) {
    if let Err(e) = toggle_recording(core) {
        tracing::warn!("recording not started: {e:#}");
        save::chime(core, false);
        if core.settings().clip.notice {
            let why = format!("{e:#}");
            notice::show("Can't record", if why.chars().count() > 44 { "Open MEGAN to see why" } else { &why }, false);
        }
    }
}

fn start_recording(core: &Arc<Core>) -> Result<()> {
    core.tools_to("save recordings")?;
    let held = lock(&core.recorder.session).as_ref().map(Session::held);
    let held = held.ok_or_else(|| anyhow!("Nothing is being clipped right now. Turn on clipping and open a game, then record"))?;
    {
        let mut slot = lock(&core.recorder.recording);
        if slot.is_some() {
            return Ok(());
        }
        let from = {
            let mut b = lock(&held.0);
            if !b.is_on_disk() {
                return Err(anyhow!("Recordings need room in MEGAN's cache, and it can't be written to right now"));
            }
            let from = b.last_frame().ok_or_else(|| anyhow!("Clipping has only just started. Try again in a second"))?;
            b.hold(from);
            from
        };
        tracing::info!("recording {}", held.1);
        *slot = Some(Recording { held: held.clone(), from, began: chrono::Local::now() });
    }
    save::chime(core, true);
    let s = core.settings().clip;
    if s.notice {
        let stop = if s.record_keys.is_empty() { String::new() } else { format!(". {} stops it", keys_label(&s.record_keys)) };
        notice::show("Recording", &format!("{}{stop}", if held.2 { held.1.as_str() } else { "Your screen" }), true);
    }
    crate::tray::set_menu(core);
    wake(core);
    Ok(())
}

/// Stops the recording going on, if there is one, and saves it in the background. `why` says why it stopped by itself.
pub fn stop_recording(core: &Arc<Core>, why: Option<String>) {
    let Some(rec) = lock(&core.recorder.recording).take() else { return };
    tracing::info!("recording stopped{}", why.as_deref().map(|w| format!(": {w}")).unwrap_or_default());
    crate::tray::set_menu(core);
    wake(core);
    let (core, pending) = (core.clone(), Pending::new(core));
    std::thread::spawn(move || save::recording_saved(&core, save::save_recording(&core, rec, Some(pending)), why));
}

/// A clip or recording on its way to your clips folder. MEGAN doesn't close until it's there, or this is dropped for a problem.
pub(crate) struct Pending(Arc<Core>);

impl Pending {
    fn new(core: &Arc<Core>) -> Self {
        *lock(&core.recorder.pending.0) += 1;
        Self(core.clone())
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        let (count, done) = &self.0.recorder.pending;
        *lock(count) -= 1;
        done.notify_all();
    }
}

/// For the recording in `session`, if there is one: why it has to stop now, if it does (it's very long, or the disk is
/// nearly full), and how big it is so far.
fn recording_progress(core: &Core, session: &Session) -> (Option<String>, u64) {
    let Some((began, from)) = lock(&core.recorder.recording).as_ref().filter(|r| Arc::ptr_eq(&r.held.0, &session.buffer)).map(|r| (r.began, r.from)) else {
        return (None, 0);
    };
    let ((memory, disk), size) = {
        let b = lock(&session.buffer);
        (b.bytes(), b.bytes_since(from) as u64)
    };
    let why = if (chrono::Local::now() - began).to_std().unwrap_or_default() > MAX_RECORDING {
        Some(format!("Recordings stop after {} hours", MAX_RECORDING.as_secs() / 3600))
    } else if memory > MOST_IN_MEMORY {
        Some("MEGAN's cache can't be written to".into())
    } else {
        free_space(&recording_dir(core)).filter(|free| *free < disk as u64 + SPARE).map(|_| "Your disk is nearly full".into())
    };
    (why, size)
}

fn free_space(path: &std::path::Path) -> Option<u64> {
    use windows::{core::HSTRING, Win32::Storage::FileSystem::GetDiskFreeSpaceExW};
    let mut free = 0u64;
    // SAFETY: fills in a number we own.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(path.as_os_str()), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

/// "45 seconds", "12 minutes", "1 h 20 min": how long a recording is.
pub fn long_length(seconds: u32) -> String {
    match seconds {
        0..600 => length(seconds),
        600..3600 => format!("{} minutes", (seconds + 30) / 60),
        _ => match ((seconds + 30) / 60 / 60, (seconds + 30) / 60 % 60) {
            (h, 0) => format!("{h} h"),
            (h, m) => format!("{h} h {m} min"),
        },
    }
}

// ---------------------------------------------------------------- hotkeys

/// Registers the hotkeys with Windows. Each also works with Shift or Ctrl held, because you may be sprinting or crouching,
/// unless that combination is one of your other hotkeys.
pub fn apply_hotkey(core: &Arc<Core>) {
    let keys = core.app.global_shortcut();
    let _ = keys.unregister_all();
    let s = core.settings().clip;
    // The clip hotkeys, then the one for recording: what each does, and its keys.
    let actions: Vec<(Option<u32>, &str)> = s.binds.iter().map(|b| (Some(b.seconds), b.keys.as_str())).chain([(None, s.record_keys.as_str())]).collect();
    let mut trouble = vec![None; actions.len()];
    if s.on {
        let mains: Vec<Option<Shortcut>> = actions.iter().map(|(_, k)| k.parse().ok()).collect();
        let mut taken = std::collections::HashSet::new();
        for extra in [Modifiers::empty(), Modifiers::SHIFT, Modifiers::CONTROL] {
            for (i, (main, &(seconds, label))) in mains.iter().zip(&actions).enumerate() {
                let Some(main) = main else { continue };
                if !extra.is_empty() && main.mods.contains(extra) {
                    continue;
                }
                let shortcut = Shortcut::new(Some(main.mods | extra), main.key);
                if !taken.insert(shortcut.id()) {
                    continue;
                }
                let inner = core.clone();
                let result = keys.on_shortcut(shortcut, move |_, _, event| {
                    if event.state == ShortcutState::Pressed {
                        match seconds {
                            Some(seconds) => save_in_background(&inner, seconds),
                            None => toggle_recording_in_background(&inner),
                        }
                    }
                });
                if let (Err(e), true) = (result, extra.is_empty()) {
                    tracing::warn!("hotkey {label}: {e}");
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

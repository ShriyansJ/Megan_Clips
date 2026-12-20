//! Shared application state and the events the interface listens to.
use crate::ai::{classify::GameModel, clip::Clip, model, model::ModelState};
use crate::db::{Db, Settings};
use crate::media::Tools;
use anyhow::Result;
use serde::Serialize;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, RwLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScanState {
    pub running: bool,
    pub found: usize,
    pub error: Option<String>,
}

const MODEL_IDLE: Duration = Duration::from_secs(60);

/// Every analysed clip with its frames: (clip id, [(time, vector)]).
pub type Vectors = Vec<(i64, Vec<(f64, Vec<f32>)>)>;

#[derive(Default)]
struct Dirty {
    clips: HashSet<i64>,
    all: bool,
    queue: bool,
    app: bool,
}

/// Lock order where locks nest: scan_lock / games / vectors, then clip, then model or db.
pub struct Core {
    pub app: AppHandle,
    pub data: PathBuf,
    pub cache: PathBuf,
    pub db: Db,
    pub settings: RwLock<Settings>,
    pub tools: RwLock<Option<Tools>>,
    pub clip: Mutex<Option<Clip>>,
    clip_used: Mutex<Instant>,
    pub model: Mutex<ModelState>,
    pub ocr_error: Mutex<Option<String>>,
    pub cancel_download: AtomicBool,
    pub ffmpeg_setup: Mutex<crate::ffmpeg::Setup>,
    pub cancel_ffmpeg: AtomicBool,
    pub scan: Mutex<ScanState>,
    pub scan_lock: Mutex<()>,
    pub watcher: Mutex<Option<notify::RecommendedWatcher>>,
    pub games: Mutex<Option<Arc<Vec<GameModel>>>>,
    pub vectors: Mutex<Option<Arc<Vectors>>>,
    pub rescore: Mutex<(bool, bool)>, // (running, requested again)
    wake: (Mutex<u64>, Condvar),
    dirty: Mutex<Dirty>,
    pub recorder: crate::recorder::Recorder,
    /// Whether the interface may use anything beyond signing in. See `account.rs`.
    pub signed_in: AtomicBool,
    pub updates: crate::updates::Updates,
    pub presence: crate::presence::Presence,
    /// The clip open in the viewer, or 0. Its file isn't replaced meanwhile.
    pub watching: AtomicI64,
    pub checks: crate::checks::Checks,
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Core {
    pub fn new(app: AppHandle, data: PathBuf) -> Result<Arc<Self>> {
        let cache = data.join("cache");
        let _ = std::fs::remove_dir_all(cache.join("tmp")); // leftovers from an unexpected shutdown
        for d in ["thumbs", "strips", "proxies", "tmp"] {
            std::fs::create_dir_all(cache.join(d))?;
        }
        std::fs::create_dir_all(data.join("artwork"))?;
        let db = Db::open(&data.join("megan.db"))?;
        let settings = Settings::load(&db.lock());
        let tools = crate::ffmpeg::find(&data, settings.ffmpeg_dir.as_deref());
        let model = if model::installed(&data) { ModelState::Ready { device: None } } else { ModelState::Missing };
        Ok(Arc::new(Self {
            app,
            cache,
            data,
            db,
            settings: RwLock::new(settings),
            tools: RwLock::new(tools),
            clip: Mutex::new(None),
            clip_used: Mutex::new(Instant::now()),
            model: Mutex::new(model),
            ocr_error: Mutex::new(None),
            cancel_download: AtomicBool::new(false),
            ffmpeg_setup: Mutex::default(),
            cancel_ffmpeg: AtomicBool::new(false),
            scan: Mutex::default(),
            scan_lock: Mutex::new(()),
            watcher: Mutex::new(None),
            games: Mutex::new(None),
            vectors: Mutex::new(None),
            rescore: Mutex::new((false, false)),
            wake: Default::default(),
            dirty: Default::default(),
            recorder: Default::default(),
            signed_in: AtomicBool::new(false),
            updates: Default::default(),
            presence: Default::default(),
            watching: AtomicI64::new(0),
            checks: Default::default(),
        }))
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn tools(&self) -> Option<Tools> {
        self.tools.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Whether this clip is open in the viewer. Closing the window takes the viewer with it.
    pub fn is_watched(&self, id: i64) -> bool {
        self.watching.load(Ordering::Relaxed) == id && self.app.get_webview_window("main").is_some()
    }

    /// FFmpeg, or why you can't `what` without it just now.
    pub fn tools_to(&self, what: &str) -> Result<Tools> {
        self.tools().ok_or_else(|| {
            if lock(&self.ffmpeg_setup).working() {
                anyhow::anyhow!("Still getting FFmpeg. Try again in a minute") // short enough for the corner card
            } else {
                anyhow::anyhow!("FFmpeg is needed to {what}, and isn't set up. Set it up in Settings, under AI and processing")
            }
        })
    }

    pub fn model_ready(&self) -> bool {
        matches!(*lock(&self.model), ModelState::Ready { .. })
    }

    /// Runs `f` with the vision model, loading it on first use.
    pub fn with_clip<T>(&self, f: impl FnOnce(&mut Clip) -> Result<T>) -> Result<T> {
        let mut slot = lock(&self.clip);
        if slot.is_none() {
            if !self.model_ready() {
                anyhow::bail!("the AI model is not installed");
            }
            match Clip::load(&self.data) {
                Ok(c) => {
                    tracing::info!("OpenCLIP loaded on {}", c.device);
                    *lock(&self.model) = ModelState::Ready { device: Some(c.device.clone()) };
                    *slot = Some(c);
                }
                Err(e) => {
                    tracing::error!("model load failed: {e:#}");
                    *lock(&self.model) = ModelState::Failed { message: format!("{e:#}") };
                    self.app_changed();
                    return Err(e);
                }
            }
            self.app_changed();
        }
        *lock(&self.clip_used) = Instant::now();
        f(slot.as_mut().unwrap())
    }

    /// The loaded model holds around a gigabyte, which you would rather give to a game.
    fn release_idle_model(&self) {
        if lock(&self.clip_used).elapsed() < MODEL_IDLE {
            return;
        }
        if let Ok(mut slot) = self.clip.try_lock() {
            if slot.take().is_some() {
                tracing::info!("OpenCLIP unloaded after being idle");
            }
        }
    }

    /// Lets the interface load thumbnails, artwork and clips, and nothing else on disk.
    pub fn allow_assets(&self) -> Result<()> {
        let scope = self.app.asset_protocol_scope();
        scope.allow_directory(&self.cache, true)?;
        scope.allow_directory(self.data.join("artwork"), true)?;
        for f in crate::db::folders(&self.db.lock())? {
            scope.allow_directory(&f.path, true)?;
        }
        Ok(())
    }

    // ---- wake-ups for workers
    pub fn notify_workers(&self) {
        *lock(&self.wake.0) += 1;
        self.wake.1.notify_all();
    }
    pub fn wait_for_work(&self, seen: &mut u64) {
        let guard = lock(&self.wake.0);
        let (guard, _) = self
            .wake
            .1
            .wait_timeout_while(guard, Duration::from_secs(5), |v| *v == *seen)
            .unwrap_or_else(|e| e.into_inner());
        *seen = *guard;
    }

    // ---- change notifications, batched so thousands of jobs do not flood the interface
    pub fn clip_changed(&self, id: i64) {
        let mut d = lock(&self.dirty);
        d.clips.insert(id);
        d.queue = true;
    }
    pub fn library_changed(&self) {
        let mut d = lock(&self.dirty);
        d.all = true;
        d.queue = true;
    }
    pub fn queue_changed(&self) {
        lock(&self.dirty).queue = true;
    }
    pub fn app_changed(&self) {
        lock(&self.dirty).app = true;
    }
    pub fn start_notifier(self: &Arc<Self>) {
        let core = self.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(300));
            core.release_idle_model();
            let d = std::mem::take(&mut *lock(&core.dirty));
            if d.all || d.clips.len() > 400 {
                let _ = core.app.emit("library", ());
            } else if !d.clips.is_empty() {
                let _ = core.app.emit("clips", d.clips.into_iter().collect::<Vec<_>>());
            }
            if d.queue {
                let _ = core.app.emit("queue", ());
            }
            if d.app {
                let _ = core.app.emit("app", ());
            }
        });
    }

    pub fn start_model_download(self: &Arc<Self>) {
        {
            let mut m = lock(&self.model);
            if matches!(*m, ModelState::Downloading { .. } | ModelState::Ready { .. }) {
                return;
            }
            *m = ModelState::Downloading { done: 0, total: 1 };
        }
        self.cancel_download.store(false, Ordering::Relaxed);
        self.app_changed();
        let core = self.clone();
        std::thread::spawn(move || {
            let result = model::download(&core.data, &core.cancel_download, |done, total| {
                *lock(&core.model) = ModelState::Downloading { done, total };
                core.app_changed();
            });
            let cancelled = core.cancel_download.load(Ordering::Relaxed);
            *lock(&core.model) = match result {
                Ok(()) => ModelState::Ready { device: None },
                Err(_) if cancelled => ModelState::Missing,
                Err(e) => {
                    tracing::error!("model download failed: {e:#}");
                    ModelState::Failed { message: format!("{e:#}") }
                }
            };
            core.app_changed();
            core.queue_changed();
            core.notify_workers();
        });
    }
}

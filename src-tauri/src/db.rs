//! SQLite access: schema, migrations, settings and row types.
use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

pub const APPLICATION_ID: i32 = 0x4D47_414E; // "MGAN"
pub const APP_NAME: &str = "MEGAN";
const MIGRATIONS: &[&str] = &[include_str!("schema.sql"), include_str!("schema_2.sql"), include_str!("schema_3.sql"), include_str!("schema_4.sql"), include_str!("schema_5.sql"), include_str!("schema_6.sql"), include_str!("schema_7.sql")];

pub struct Db {
    conn: Mutex<Connection>,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path).with_context(|| format!("open {}", path.display()))?;
        configure(&conn)?;
        // A library made by an earlier MEGAN is copied before it is upgraded.
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        let db = Self { conn: Mutex::new(conn) };
        if let (1.., Some(dir)) = (version, path.parent().filter(|_| (version as usize) < MIGRATIONS.len())) {
            let dir = dir.join("backups");
            std::fs::create_dir_all(&dir)?;
            db.backup_to(&dir.join(format!("before-upgrade-from-{version}.db")))?;
        }
        db.migrate()?;
        Ok(db)
    }

    /// Every statement the app runs is short, so one guarded connection keeps writes serialised
    /// without SQLITE_BUSY handling. A poisoned lock is still a valid connection.
    pub fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn migrate(&self) -> Result<()> {
        let mut conn = self.lock();
        let version: usize = conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
        if version > MIGRATIONS.len() {
            bail!("this library was created by a newer version of this app");
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version) {
            let tx = conn.transaction()?;
            tx.execute_batch(sql).with_context(|| format!("migration {}", i + 1))?;
            tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            tx.commit()?;
        }
        conn.pragma_update(None, "application_id", APPLICATION_ID)?;
        // Up to 1.1.1, a name like "Game 2026-12-12 01-00-00" could be read as the year -2026, hiding the clip.
        conn.execute("UPDATE clip_metadata SET recorded_at=NULL WHERE recorded_at < 631152000000", [])?;
        crate::games::seed_builtin(&conn)?;
        Ok(())
    }

    pub fn backup_to(&self, dest: &Path) -> Result<()> {
        if dest.exists() {
            std::fs::remove_file(dest).context("replace existing backup")?;
        }
        self.lock().execute("VACUUM INTO ?1", [dest.to_string_lossy()])?;
        Ok(())
    }

    /// Replaces the live database with a backup after checking it really is a MEGAN library.
    pub fn restore_from(&self, src: &Path) -> Result<()> {
        let source = Connection::open_with_flags(src, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let app_id: i32 = source
            .query_row("PRAGMA application_id", [], |r| r.get(0))
            .context("that file is not a readable database")?;
        let version: i64 = source.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if app_id != APPLICATION_ID {
            bail!("that file is not a library backup");
        }
        if version as usize > MIGRATIONS.len() {
            bail!("that backup was made by a newer version of this app");
        }
        let check: String = source.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if check != "ok" {
            bail!("that backup is damaged: {check}");
        }
        {
            let mut live = self.lock();
            let backup = rusqlite::backup::Backup::new(&source, &mut live)?;
            backup.run_to_completion(500, std::time::Duration::ZERO, None)?;
        }
        configure(&self.lock())?;
        self.migrate()
    }
}

fn configure(conn: &Connection) -> Result<()> {
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")?;
    Ok(())
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

// ---------------------------------------------------------------- settings

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub watch_folders: bool,
    pub auto_categorise: bool,
    /// Percent. At or above: categorise without review.
    pub auto_threshold: u8,
    /// Percent. At or above: categorise but flag. Below: Unsorted.
    pub review_threshold: u8,
    /// Width in pixels of generated thumbnails.
    pub thumb_width: u32,
    pub workers: u8,
    pub paused: bool,
    pub ffmpeg_dir: Option<String>,
    pub app_name: String,
    pub logo_image: Option<String>,
    pub hero_image: Option<String>,
    pub hover_preview: bool,
    pub find_highlights: bool,
    /// Ask GitHub now and then whether there's a newer MEGAN.
    pub check_updates: bool,
    /// Install a newer MEGAN by itself when the app opens, instead of waiting to be asked.
    pub auto_update: bool,
    /// Keep sorting the library and making smaller copies while a game is open, instead of waiting for it to close.
    pub work_while_playing: bool,
    /// Show what's being clipped on your Discord profile.
    pub discord_presence: bool,
    /// Name the apps being clipped there too, not only games.
    pub discord_apps: bool,
    pub clip: crate::recorder::ClipSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            watch_folders: true,
            auto_categorise: true,
            auto_threshold: 90,
            review_threshold: 70,
            thumb_width: 640,
            workers: 3,
            paused: false,
            ffmpeg_dir: None,
            app_name: APP_NAME.into(),
            logo_image: None,
            hero_image: None,
            hover_preview: true,
            find_highlights: true,
            check_updates: true,
            auto_update: true,
            work_while_playing: false,
            discord_presence: false,
            discord_apps: false,
            clip: Default::default(),
        }
    }
}

impl Settings {
    pub fn load(conn: &Connection) -> Self {
        conn.query_row("SELECT value FROM settings WHERE key='app'", [], |r| r.get::<_, String>(0))
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .map(Self::sanitise) // also brings older settings up to date
            .unwrap_or_default()
    }

    pub fn sanitise(mut self) -> Self {
        self.auto_threshold = self.auto_threshold.clamp(50, 100);
        self.review_threshold = self.review_threshold.clamp(20, self.auto_threshold);
        self.thumb_width = self.thumb_width.clamp(320, 1280);
        self.workers = self.workers.clamp(1, 8);
        let name: String = self.app_name.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
        self.app_name = name.chars().take(24).collect::<String>().trim().to_owned();
        if self.app_name.is_empty() {
            self.app_name = APP_NAME.into();
        }
        self.clip = self.clip.sanitise();
        self
    }

    pub fn save(&self, conn: &Connection) -> Result<()> {
        conn.execute(
            "INSERT INTO settings(key,value) VALUES('app',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [serde_json::to_string(self)?],
        )?;
        Ok(())
    }
}

// ---------------------------------------------------------------- rows

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub id: i64,
    pub path: String,
    pub enabled: bool,
    pub last_scan_at: Option<i64>,
    pub available: bool,
}

pub fn folders(conn: &Connection) -> Result<Vec<Folder>> {
    let mut st = conn.prepare("SELECT id,path,enabled,last_scan_at FROM folders ORDER BY id")?;
    let rows = st
        .query_map([], |r| {
            let path: String = r.get(1)?;
            Ok(Folder {
                id: r.get(0)?,
                available: Path::new(&path).is_dir(),
                path,
                enabled: r.get(2)?,
                last_scan_at: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub ext: String,
    pub size: i64,
    pub mtime: i64,
    pub added_at: i64,
    pub recorded_at: i64,
    pub duration: Option<f64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub fps: Option<f64>,
    pub source_title: Option<String>,
    pub game_id: Option<i64>,
    pub game_source: Option<String>,
    pub confidence: Option<f64>,
    pub needs_review: bool,
    pub favourite: bool,
    pub tags: Vec<String>,
    pub cache_key: Option<String>,
    pub index_state: String,
    pub ai_state: String,
    /// Kills in the best round. None when this clip has not been looked at for highlights.
    pub best: Option<i64>,
    /// When each highlight happens, in seconds.
    pub moments: Vec<f64>,
    /// In a folder called Recordings, where MEGAN puts recordings: a whole match rather than a moment.
    pub recording: bool,
}

/// The folder recordings go in, inside your clips folder. Any folder with this name holds recordings, whoever made them.
pub const RECORDINGS: &str = "Recordings";

/// Whether the file at `path` is a recording: it's in a folder called Recordings.
pub fn is_recording(path: &str) -> bool {
    std::path::Path::new(path).parent().and_then(|p| p.file_name()).is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(RECORDINGS))
}

const CLIP_SQL: &str = "
SELECT c.id,c.path,c.name,c.ext,c.size,c.mtime,c.added_at,COALESCE(m.recorded_at,c.mtime),
  m.duration,m.width,m.height,m.fps,m.source_title,
  c.game_id,c.game_source,c.confidence,c.needs_review,
  f.clip_id IS NOT NULL,
  (SELECT group_concat(t.name, char(31)) FROM clip_tags ct JOIN tags t ON t.id=ct.tag_id WHERE ct.clip_id=c.id),
  c.cache_key,
  COALESCE((SELECT status FROM jobs WHERE clip_id=c.id AND kind='index'),'done'),
  COALESCE((SELECT status FROM jobs WHERE clip_id=c.id AND kind='classify'),'none'),
  h.best,h.moments
FROM clips c
LEFT JOIN clip_metadata m ON m.clip_id=c.id
LEFT JOIN favourites f ON f.clip_id=c.id
LEFT JOIN highlights h ON h.clip_id=c.id AND h.game_id=c.game_id
WHERE c.missing=0";

fn clip_row(r: &Row) -> rusqlite::Result<Clip> {
    let tags: Option<String> = r.get(18)?;
    let mut tags: Vec<String> = tags.map(|t| t.split('\u{1f}').map(String::from).collect()).unwrap_or_default();
    tags.sort_by_key(|t| t.to_lowercase());
    let path: String = r.get(1)?;
    Ok(Clip {
        id: r.get(0)?,
        recording: is_recording(&path),
        path,
        name: r.get(2)?,
        ext: r.get(3)?,
        size: r.get(4)?,
        mtime: r.get(5)?,
        added_at: r.get(6)?,
        recorded_at: r.get(7)?,
        duration: r.get(8)?,
        width: r.get(9)?,
        height: r.get(10)?,
        fps: r.get(11)?,
        source_title: r.get(12)?,
        game_id: r.get(13)?,
        game_source: r.get(14)?,
        confidence: r.get(15)?,
        needs_review: r.get(16)?,
        favourite: r.get(17)?,
        tags,
        cache_key: r.get(19)?,
        index_state: r.get(20)?,
        ai_state: r.get(21)?,
        best: r.get(22)?,
        moments: r.get::<_, Option<String>>(23)?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(),
    })
}

pub fn clips(conn: &Connection, ids: Option<&[i64]>) -> Result<Vec<Clip>> {
    let Some(ids) = ids else {
        let mut st = conn.prepare_cached(CLIP_SQL)?;
        let rows = st.query_map([], clip_row)?.collect::<rusqlite::Result<_>>()?;
        return Ok(rows);
    };
    let mut st = conn.prepare_cached(&format!("{CLIP_SQL} AND c.id=?1"))?;
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(c) = st.query_row([id], clip_row).optional()? {
            out.push(c);
        }
    }
    Ok(out)
}

pub fn clip_path(conn: &Connection, id: i64) -> Result<PathBuf> {
    conn.query_row("SELECT path FROM clips WHERE id=?1", [id], |r| r.get::<_, String>(0))
        .optional()?
        .map(PathBuf::from)
        .context("that clip is no longer in the library")
}

/// Queues (or re-queues) a job. One row per clip and kind, so rescans cannot pile up duplicates.
pub fn enqueue(conn: &Connection, clip_id: i64, kind: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO jobs(clip_id,kind,status,attempts,created_at) VALUES(?1,?2,'queued',0,?3)
         ON CONFLICT(clip_id,kind) DO UPDATE SET status='queued',attempts=0,error=NULL,created_at=excluded.created_at,finished_at=NULL",
        params![clip_id, kind, now_ms()],
    )?;
    Ok(())
}

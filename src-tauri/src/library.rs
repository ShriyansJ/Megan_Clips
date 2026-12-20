//! Finds clips on disk and keeps the database in step with them. The only change it ever makes to your files is a rename
//! you ask for.
use crate::state::{lock, Core};
use crate::db::{self, now_ms};
use crate::media::VIDEO_EXTS;
use anyhow::{anyhow, bail, Context, Result};
use notify::{RecursiveMode, Watcher};
use rusqlite::{params, OptionalExtension};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant, UNIX_EPOCH};
use walkdir::WalkDir;

struct Found {
    path: String,
    name: String,
    ext: String,
    size: i64,
    mtime: i64,
}

/// When a file last changed, as the library keeps it.
fn modified_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64)
}

impl Found {
    fn new(path: &Path, meta: &std::fs::Metadata) -> Self {
        Self {
            path: path.to_string_lossy().into_owned(),
            name: path.file_stem().unwrap_or_default().to_string_lossy().trim().to_string(),
            ext: path.extension().unwrap_or_default().to_string_lossy().to_lowercase(),
            size: meta.len() as i64,
            mtime: modified_ms(meta),
        }
    }
}

struct Known {
    id: i64,
    size: i64,
    mtime: i64,
    missing: bool,
    folder: Option<i64>,
}

pub fn is_clip(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    // `.part.mp4` and friends are files another program is still writing.
    VIDEO_EXTS.contains(&ext.as_str()) && !stem.ends_with(".part") && !stem.ends_with(".tmp")
}

/// Returns the clips under `root`, and whether every directory could be read.
fn walk(root: &Path, skip: &Path) -> (Vec<Found>, bool) {
    let mut complete = true;
    let mut out = Vec::new();
    let entries = WalkDir::new(root).into_iter().filter_entry(|e| {
        let n = e.file_name().to_string_lossy();
        e.depth() == 0 || (!n.starts_with('$') && n != "System Volume Information" && e.path() != skip)
    });
    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(err) => {
                tracing::warn!("scan: {err}");
                complete = false;
                continue;
            }
        };
        if !entry.file_type().is_file() || !is_clip(entry.path()) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            complete = false;
            continue;
        };
        if meta.len() == 0 {
            continue;
        }
        out.push(Found::new(entry.path(), &meta));
    }
    (out, complete)
}

/// Starts tracking a folder, or turns it back on.
/// Adds any number of folders, then looks through all of them in one scan.
pub fn add_folders(core: &Arc<Core>, paths: &[String]) -> Result<()> {
    {
        let mut conn = core.db.lock();
        let tx = conn.transaction()?;
        for path in paths {
            tx.execute("INSERT INTO folders(path,added_at) VALUES(?1,?2) ON CONFLICT(path) DO UPDATE SET enabled=1", params![path, now_ms()])?;
        }
        tx.commit()?;
    }
    core.allow_assets()?;
    refresh_watcher(core)?;
    scan_in_background(core);
    core.app_changed();
    Ok(())
}

pub fn scan_in_background(core: &Arc<Core>) {
    let core = core.clone();
    std::thread::spawn(move || {
        let _ = scan_reporting(&core);
    });
}

/// What a scan found.
#[derive(serde::Serialize, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Scanned {
    pub added: usize,
    pub changed: usize,
    pub gone: usize,
    /// Clips folders that were looked through; unplugged ones and ones turned off aren't.
    pub folders: usize,
}

fn scan_reporting(core: &Core) -> Result<Scanned> {
    let result = scan(core);
    if let Err(e) = &result {
        tracing::error!("scan failed: {e:#}");
        lock(&core.scan).error = Some(format!("{e:#}"));
    }
    lock(&core.scan).running = false;
    core.app_changed();
    result
}

/// Scans now and says what it found, for the Scan now buttons.
pub fn scan_now(core: &Core) -> Result<Scanned> {
    scan_reporting(core)
}

fn scan(core: &Core) -> Result<Scanned> {
    let _one_at_a_time = lock(&core.scan_lock);
    {
        let mut s = lock(&core.scan);
        s.running = true;
        s.found = 0;
        s.error = None;
    }
    core.app_changed();
    let started = Instant::now();
    let folders = db::folders(&core.db.lock())?;
    let (mut added, mut changed, mut gone, mut looked) = (0, 0, 0, 0);
    for folder in folders.iter().filter(|f| f.enabled) {
        if !folder.available {
            continue; // unplugged drive: keep the clips rather than treating them as deleted
        }
        looked += 1;
        let (found, complete) = walk(Path::new(&folder.path), &core.data);
        lock(&core.scan).found += found.len();
        core.app_changed();
        let (a, c, g) = apply(core, folder.id, &found, complete)?;
        added += a;
        changed += c;
        gone += g;
    }
    tracing::info!("scan: +{added} new, {changed} changed, {gone} missing in {:?}", started.elapsed());
    if added + changed + gone > 0 {
        *lock(&core.vectors) = None;
        core.library_changed();
        core.notify_workers();
    }
    Ok(Scanned { added, changed, gone, folders: looked })
}

fn apply(core: &Core, folder_id: i64, found: &[Found], complete: bool) -> Result<(usize, usize, usize)> {
    let mut conn = core.db.lock();
    let tx = conn.transaction()?;
    let mut known: HashMap<String, Known> = HashMap::new();
    {
        let mut st = tx.prepare("SELECT path,id,size,mtime,missing,folder_id FROM clips")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let k = Known { id: r.get(1)?, size: r.get(2)?, mtime: r.get(3)?, missing: r.get(4)?, folder: r.get(5)? };
            known.insert(r.get::<_, String>(0)?.to_lowercase(), k);
        }
    }
    let on_disk: HashSet<String> = found.iter().map(|f| f.path.to_lowercase()).collect();

    // Missing first, so a renamed file can be matched to the record it came from.
    let mut gone = 0;
    if complete {
        for (path, k) in &known {
            if k.folder == Some(folder_id) && !k.missing && !on_disk.contains(path) {
                tx.execute("UPDATE clips SET missing=1 WHERE id=?1", [k.id])?;
                gone += 1;
            }
        }
    }
    let (mut added, mut changed) = (0, 0);
    for f in found {
        if let Some(k) = known.get(&f.path.to_lowercase()) {
            if k.size != f.size || k.mtime != f.mtime {
                tx.execute(
                    "UPDATE clips SET size=?2,mtime=?3,missing=0,folder_id=?4 WHERE id=?1",
                    params![k.id, f.size, f.mtime, folder_id],
                )?;
                // The content changed, so everything the models saw is out of date.
                tx.execute("DELETE FROM frame_embeddings WHERE clip_id=?1", [k.id])?;
                tx.execute("DELETE FROM ocr_text WHERE clip_id=?1", [k.id])?;
                tx.execute("DELETE FROM highlights WHERE clip_id=?1", [k.id])?;
                tx.execute("DELETE FROM jobs WHERE clip_id=?1 AND kind<>'index'", [k.id])?;
                db::enqueue(&tx, k.id, "index")?;
                changed += 1;
            } else if k.missing || k.folder.is_none() {
                tx.execute("UPDATE clips SET missing=0,folder_id=?2 WHERE id=?1", params![k.id, folder_id])?;
                changed += 1;
            }
            continue;
        }
        // Same size and timestamp as a file that just vanished: it was renamed or moved.
        let moved: Option<i64> = tx
            .query_row(
                "SELECT id FROM clips WHERE missing=1 AND size=?1 AND mtime=?2 AND ext=?3 LIMIT 1",
                params![f.size, f.mtime, f.ext],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = moved {
            tx.execute(
                "UPDATE clips SET path=?2,name=?3,folder_id=?4,missing=0 WHERE id=?1",
                params![id, f.path, f.name, folder_id],
            )?;
            changed += 1;
            continue;
        }
        tx.execute(
            "INSERT INTO clips(folder_id,path,name,ext,size,mtime,added_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![folder_id, f.path, f.name, f.ext, f.size, f.mtime, now_ms()],
        )?;
        db::enqueue(&tx, tx.last_insert_rowid(), "index")?;
        added += 1;
    }
    tx.execute("UPDATE folders SET last_scan_at=?2 WHERE id=?1", params![folder_id, now_ms()])?;
    tx.commit()?;
    Ok((added, changed, gone))
}

// ---------------------------------------------------------------- clips MEGAN has just saved

/// Adds a clip MEGAN has just put in your clips folder straight away, without looking through every folder for it.
pub fn add_saved(core: &Core, path: &Path) -> Result<i64> {
    let _scan = lock(&core.scan_lock);
    let folder = db::folders(&core.db.lock())?
        .into_iter()
        .filter(|f| f.enabled && crate::recorder::is_inside(path, Path::new(&f.path)))
        .max_by_key(|f| f.path.len())
        .context("its folder isn't in the library")?;
    // Spelled the way a scan would, or the next one would take it for another file.
    let root = Path::new(&folder.path);
    let path = root.join(path.components().skip(root.components().count()).collect::<PathBuf>());
    let found = Found::new(&path, &std::fs::metadata(&path)?);
    apply(core, folder.id, std::slice::from_ref(&found), false)?;
    let id = core.db.lock().query_row("SELECT id FROM clips WHERE path=?1", [&found.path], |r| r.get(0))?;
    core.clip_changed(id);
    Ok(id)
}

/// How long to keep trying to put a smaller copy in place while something has the clip open.
const SWAP_WITHIN: Duration = Duration::from_secs(60 * 60);

/// Puts `small`, a smaller copy of a clip that was `full` bytes, in its place. The library sees the same clip, so its
/// thumbnail, game, tags and highlights all stay. It waits while you're watching the clip or something is reading it,
/// follows it if you rename it, and does nothing if you've deleted it.
pub fn put_smaller(core: &Core, id: i64, full: u64, small: &Path, probe: &crate::media::Probe) -> Result<()> {
    let started = Instant::now();
    let mut beside: Option<PathBuf> = None; // a copy on the clip's own drive, if that isn't the one MEGAN's cache is on
    let result = loop {
        if crate::recorder::quitting(core) {
            break Ok(());
        }
        let outcome = if core.is_watched(id) {
            Ok(Swap::Busy("it's being watched".into()))
        } else {
            let _scan = lock(&core.scan_lock); // so a scan can't see it half-done
            let conn = core.db.lock();
            swap(&conn, id, full, beside.as_deref().unwrap_or(small), probe)
        };
        match outcome {
            Ok(Swap::Done(bytes)) => {
                tracing::info!("clip {id} made smaller: {} KB to {} KB", full / 1024, bytes / 1024);
                core.clip_changed(id);
                return Ok(());
            }
            Ok(Swap::Gone) => {
                tracing::info!("clip {id} was deleted or changed while it was being made smaller, so it's left alone");
                break Ok(());
            }
            // Moving a file only works within a drive. Copied here, outside the locks, since it can be gigabytes.
            Ok(Swap::OtherDrive) if beside.is_none() => {
                let path = match db::clip_path(&core.db.lock(), id) {
                    Ok(path) => path,
                    Err(_) => break Ok(()),
                };
                let part = path.with_extension("part.mp4");
                let copied = std::fs::copy(small, &part);
                beside = Some(part);
                if let Err(e) = copied {
                    break Err(anyhow!(e).context("the smaller copy couldn't be put beside it"));
                }
            }
            Ok(Swap::OtherDrive) => break Err(anyhow!("it's on another drive now")),
            Ok(Swap::Busy(why)) if started.elapsed() > SWAP_WITHIN => break Err(anyhow!("it was in use: {why}")),
            Ok(Swap::Busy(why)) => {
                tracing::debug!("waiting to replace clip {id}: {why}");
                std::thread::sleep(Duration::from_millis(500));
            }
            Err(e) => break Err(e),
        }
    };
    if let Some(part) = beside {
        let _ = std::fs::remove_file(part); // only ever our own copy
    }
    result
}

#[derive(Debug)]
enum Swap {
    Done(u64),
    Gone,
    Busy(String),
    OtherDrive,
}

fn swap(conn: &rusqlite::Connection, id: i64, full: u64, small: &Path, probe: &crate::media::Probe) -> Result<Swap> {
    let row = conn.query_row("SELECT path FROM clips WHERE id=?1 AND missing=0", [id], |r| r.get::<_, String>(0)).optional()?;
    let Some(path) = row.map(PathBuf::from) else { return Ok(Swap::Gone) };
    let Ok(was) = std::fs::metadata(&path) else { return Ok(Swap::Gone) };
    if was.len() != full {
        return Ok(Swap::Gone); // no longer the file the copy was made from
    }
    // The same date, so it sorts in the same place.
    std::fs::File::options().write(true).open(small)?.set_modified(was.modified()?)?;
    if let Err(e) = std::fs::rename(small, &path) {
        return Ok(if e.raw_os_error() == Some(17) { Swap::OtherDrive } else { Swap::Busy(e.to_string()) });
    }
    let now = std::fs::metadata(&path)?;
    conn.execute("UPDATE clips SET size=?2,mtime=?3 WHERE id=?1", params![id, now.len() as i64, modified_ms(&now)])?;
    conn.execute("UPDATE clip_metadata SET video_codec=?2,bitrate=?3 WHERE clip_id=?1", params![id, probe.video_codec, probe.bitrate])?;
    Ok(Swap::Done(now.len()))
}

/// Re-queues clips whose generated images have gone missing, e.g. after a restore or a cleared cache.
pub fn repair_cache(core: &Core) -> Result<usize> {
    let conn = core.db.lock();
    let rows: Vec<(i64, Option<String>)> = conn
        .prepare("SELECT c.id,c.cache_key FROM clips c JOIN jobs j ON j.clip_id=c.id AND j.kind='index' AND j.status='done' WHERE c.missing=0")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut n = 0;
    for (id, key) in rows {
        let ok = key.is_some_and(|k| {
            crate::media::thumb_path(&core.cache, &k).is_file() && crate::media::strip_path(&core.cache, &k).is_file()
        });
        if !ok {
            db::enqueue(&conn, id, "index")?;
            n += 1;
        }
    }
    Ok(n)
}

// ---------------------------------------------------------------- monitoring

/// (Re)starts folder monitoring to match the current folders and settings.
pub fn refresh_watcher(core: &Arc<Core>) -> Result<()> {
    *lock(&core.watcher) = None; // dropping the old watcher ends its thread
    if !core.settings().watch_folders {
        return Ok(());
    }
    let (tx, rx) = mpsc::channel::<PathBuf>();
    let mut watcher = notify::recommended_watcher(move |ev: notify::Result<notify::Event>| {
        let Ok(ev) = ev else { return };
        if matches!(ev.kind, notify::EventKind::Access(_)) {
            return;
        }
        for p in ev.paths {
            // Directories matter too: moving one in or out reports only the directory itself.
            if is_clip(&p) || p.extension().is_none() {
                let _ = tx.send(p);
            }
        }
    })?;
    for f in db::folders(&core.db.lock())?.iter().filter(|f| f.enabled && f.available) {
        if let Err(e) = watcher.watch(Path::new(&f.path), RecursiveMode::Recursive) {
            tracing::warn!("cannot monitor {}: {e}", f.path);
        }
    }
    *lock(&core.watcher) = Some(watcher);
    let core = core.clone();
    std::thread::spawn(move || {
        while rx.recv().is_ok() {
            // Wait for two quiet seconds: recorders touch a file constantly until it is finished.
            while rx.recv_timeout(Duration::from_secs(2)).is_ok() {}
            let _ = scan_reporting(&core);
        }
    });
    Ok(())
}

// ---------------------------------------------------------------- renaming

/// A new name for a clip, checked the way Windows will check it, without the extension. Spaces and dots at the end are
/// dropped, because Windows drops them anyway.
pub fn clip_name(raw: &str) -> Result<String> {
    let name = raw.trim().trim_end_matches(['.', ' ']).to_string();
    if name.is_empty() {
        bail!("give it a name");
    }
    if let Some(c) = name.chars().find(|c| r#"\/:*?"<>|"#.contains(*c) || c.is_control()) {
        bail!("names can't contain {}", if c.is_control() { "control characters".to_string() } else { format!("{c}") });
    }
    if name.chars().count() > 150 {
        bail!("that's too long: 150 characters at most");
    }
    let stem = name.split('.').next().unwrap_or_default().trim().to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit() && stem.as_bytes()[3] != b'0');
    if reserved {
        bail!("Windows keeps the name {stem} for itself");
    }
    Ok(name)
}

/// Renames a clip's file in its own folder, keeping its extension, and never over another file.
fn rename_file(old: &Path, name: &str) -> Result<PathBuf> {
    if !old.is_file() {
        bail!("the file isn't there right now, so it can't be renamed");
    }
    let ext = old.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let new = old.with_file_name(format!("{name}{ext}"));
    let only_case = new.to_string_lossy().to_lowercase() == old.to_string_lossy().to_lowercase();
    if !only_case && std::fs::symlink_metadata(&new).is_ok() {
        bail!("there's already a file called {name}{ext} in that folder");
    }
    std::fs::rename(old, &new).map_err(|e| match e.raw_os_error() {
        Some(32 | 33) => anyhow!("another app has it open. Close it there and try again"),
        Some(5) => anyhow!("Windows didn't allow it (access denied)"),
        _ => anyhow!(e).context("it couldn't be renamed"),
    })?;
    Ok(new)
}

/// Renames a clip, file and all. Its tags, favourite, game, collections and everything MEGAN worked out stay with it.
pub fn rename_clip(core: &Core, id: i64, raw: &str) -> Result<String> {
    let name = clip_name(raw)?;
    let _still = crate::checks::let_go(core, id);
    let _scan = lock(&core.scan_lock); // so a scan can't see the file half-renamed
    let old = db::clip_path(&core.db.lock(), id)?;
    if !is_clip(&old) {
        bail!("that isn't a video");
    }
    if old.file_stem().is_some_and(|s| s.to_string_lossy() == name) {
        return Ok(name);
    }
    let new = rename_file(&old, &name)?;
    let saved = (|| -> Result<()> {
        let conn = core.db.lock();
        let new = new.to_string_lossy();
        // A clip whose file is gone can still hold this path; it gives it up, or the new path couldn't be recorded.
        let freed = conn.execute("DELETE FROM clips WHERE path=?1 AND id<>?2 AND missing=1", params![new, id])?;
        if freed > 0 {
            tracing::info!("forgot a missing clip that was called {new}");
        }
        conn.execute("UPDATE clips SET path=?2,name=?3 WHERE id=?1", params![id, new, name]).context("the library couldn't be updated")?;
        Ok(())
    })();
    if let Err(e) = saved {
        let _ = std::fs::rename(&new, &old); // put the file back as it was
        return Err(e);
    }
    tracing::info!("renamed {} to {}", old.display(), new.display());
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_names_like_windows_does() {
        assert_eq!(clip_name("  Ace on Bind  ").unwrap(), "Ace on Bind");
        assert_eq!(clip_name("clutch...").unwrap(), "clutch");
        assert_eq!(clip_name("v1.2 final").unwrap(), "v1.2 final");
        assert_eq!(clip_name("COM10").unwrap(), "COM10");
        for bad in ["", "   ", "...", "a/b", "a\\b", "what?", "a:b", "x*", "<x>", "a|b", "\"quote\"", "tab\there"] {
            assert!(clip_name(bad).is_err(), "{bad:?} should be refused");
        }
        for reserved in ["CON", "con", "Nul.backup", "COM1", "lpt9"] {
            assert!(clip_name(reserved).unwrap_err().to_string().contains("keeps the name"), "{reserved}");
        }
        assert!(clip_name(&"a".repeat(151)).is_err());
    }

    #[test]
    fn renames_in_place_and_never_over_another_file() {
        let dir = std::env::temp_dir().join(format!("megan-rename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("Clip 1.MP4");
        std::fs::write(&clip, b"video").unwrap();
        std::fs::write(dir.join("Taken.MP4"), b"other").unwrap();

        let err = rename_file(&clip, "Taken").unwrap_err().to_string();
        assert!(err.contains("already a file called Taken.MP4"), "{err}");
        assert_eq!(std::fs::read(dir.join("Taken.MP4")).unwrap(), b"other", "the other file is untouched");

        let new = rename_file(&clip, "Ace on Bind").unwrap();
        assert_eq!(new, dir.join("Ace on Bind.MP4"));
        assert!(!clip.exists());
        assert_eq!(std::fs::read(&new).unwrap(), b"video");

        // Only the case changes: allowed, even though Windows says the name is taken.
        let upper = rename_file(&new, "ACE ON BIND").unwrap();
        let listed: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert!(listed.contains(&"ACE ON BIND.MP4".to_string()), "{listed:?}");

        assert!(rename_file(&dir.join("gone.mp4"), "x").unwrap_err().to_string().contains("isn't there"));
        let _ = upper;
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_smaller_copy_takes_a_clips_place_without_the_library_noticing() {
        let dir = std::env::temp_dir().join(format!("megan-swap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = db::Db::open(&dir.join("test.db")).unwrap();
        let conn = db.lock();
        let (clip, small) = (dir.join("Ace.mp4"), dir.join("small.mp4"));
        let probe = crate::media::Probe { video_codec: "hevc".into(), bitrate: Some(6), ..Default::default() };
        let old = std::time::SystemTime::now() - Duration::from_secs(3600);
        let write = |p: &Path, bytes: &[u8]| std::fs::write(p, bytes).unwrap();
        write(&clip, b"full size");
        std::fs::File::options().write(true).open(&clip).unwrap().set_modified(old).unwrap();
        let found = Found::new(&clip, &std::fs::metadata(&clip).unwrap());
        conn.execute("INSERT INTO clips(path,name,ext,size,mtime,added_at) VALUES(?1,'Ace','mp4',?2,?3,0)", params![found.path, found.size, found.mtime]).unwrap();
        let id = conn.last_insert_rowid();
        conn.execute("INSERT INTO clip_metadata(clip_id,video_codec,bitrate) VALUES(?1,'h264',20)", [id]).unwrap();

        // The file isn't the one the copy was made from any more.
        write(&small, b"small");
        assert!(matches!(swap(&conn, id, 4, &small, &probe).unwrap(), Swap::Gone));
        // FFmpeg has it open, which Windows won't move a file over.
        {
            use std::os::windows::fs::OpenOptionsExt;
            let _reading = std::fs::File::options().read(true).share_mode(1).open(&clip).unwrap();
            assert!(matches!(swap(&conn, id, 9, &small, &probe).unwrap(), Swap::Busy(_)));
            assert_eq!(std::fs::read(&clip).unwrap(), b"full size");
        }
        // Renamed meanwhile: the copy goes to the new name, and the old one doesn't come back.
        let renamed = dir.join("Ace on Bind.mp4");
        std::fs::rename(&clip, &renamed).unwrap();
        conn.execute("UPDATE clips SET path=?2 WHERE id=?1", params![id, renamed.to_string_lossy()]).unwrap();
        assert!(matches!(swap(&conn, id, 9, &small, &probe).unwrap(), Swap::Done(5)));
        assert_eq!(std::fs::read(&renamed).unwrap(), b"small");
        assert!(!clip.exists() && !small.exists());
        // What a scan compares is what's on disk, and the date is the original's.
        let after = Found::new(&renamed, &std::fs::metadata(&renamed).unwrap());
        let row: (i64, i64, String) = conn.query_row("SELECT size,mtime,video_codec FROM clips JOIN clip_metadata ON clip_id=id", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!(row, (after.size, after.mtime, "hevc".into()));
        assert_eq!(after.mtime, found.mtime);

        // Deleted meanwhile: it stays deleted.
        write(&small, b"tiny");
        std::fs::remove_file(&renamed).unwrap();
        assert!(matches!(swap(&conn, id, 5, &small, &probe).unwrap(), Swap::Gone));
        assert!(!renamed.exists());
        drop(conn);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recognises_clips_and_skips_unfinished_files() {
        assert!(is_clip(Path::new("a/B.MP4")));
        assert!(is_clip(Path::new("a/b.mkv")));
        assert!(!is_clip(Path::new("a/b.part.mp4")));
        assert!(!is_clip(Path::new("a/report.csv")));
    }
}

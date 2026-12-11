//! Finds clips on disk and keeps the database in step with them. Read-only with respect to your files.
use crate::state::{lock, Core};
use crate::db::{self, now_ms};
use crate::media::VIDEO_EXTS;
use anyhow::Result;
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
        let mtime = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64);
        out.push(Found {
            path: entry.path().to_string_lossy().into_owned(),
            name: entry.path().file_stem().unwrap_or_default().to_string_lossy().trim().to_string(),
            ext: entry.path().extension().unwrap_or_default().to_string_lossy().to_lowercase(),
            size: meta.len() as i64,
            mtime,
        });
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
    std::thread::spawn(move || scan_reporting(&core));
}

fn scan_reporting(core: &Core) {
    if let Err(e) = scan(core) {
        tracing::error!("scan failed: {e:#}");
        lock(&core.scan).error = Some(format!("{e:#}"));
    }
    lock(&core.scan).running = false;
    core.app_changed();
}

fn scan(core: &Core) -> Result<()> {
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
    let (mut added, mut changed, mut gone) = (0, 0, 0);
    for folder in folders.iter().filter(|f| f.enabled) {
        if !folder.available {
            continue; // unplugged drive: keep the clips rather than treating them as deleted
        }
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
    Ok(())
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
            scan_reporting(&core);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognises_clips_and_skips_unfinished_files() {
        assert!(is_clip(Path::new("a/B.MP4")));
        assert!(is_clip(Path::new("a/b.mkv")));
        assert!(!is_clip(Path::new("a/b.part.mp4")));
        assert!(!is_clip(Path::new("a/report.csv")));
    }
}

//! Smaller copies of clips you already have, made one at a time in the background.
//!
//! Originals are only ever read. Each copy keeps its original's name and goes in `Videos\MEGAN Compressed` (or your
//! user folder, if Windows won't let MEGAN write in Videos), so you can compare them and choose which to keep.
//! Like the rest of the library work, it waits while you play, unless you've chosen to let it carry on.
use crate::db::now_ms;
use crate::media::Tools;
use crate::recorder::compress;
use crate::state::Core;
use anyhow::{anyhow, bail, Result};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Mbps for 1080p at 60 fps: a little smaller, standard, a lot smaller. The same choices as Clip Settings.
pub const STRENGTHS: [u32; 3] = [10, 6, 4];
const FOLDER: &str = "MEGAN Compressed";

/// Where new copies go.
pub fn folder(core: &Core) -> Result<PathBuf> {
    Ok(crate::recorder::first_usable(&crate::recorder::default_folders(core, FOLDER))?.0)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Requested {
    pub added: usize,
    /// Already have a smaller copy, or are one.
    pub already: usize,
}

/// Queues smaller copies of `ids`, joining the batch still being made if there is one.
pub fn request(core: &Core, ids: &[i64], mbps: u32) -> Result<Requested> {
    if !STRENGTHS.contains(&mbps) {
        bail!("choose how much smaller the copies should be");
    }
    let dir = folder(core)?;
    let mut conn = core.db.lock();
    let tx = conn.transaction()?;
    let open: Option<i64> = tx
        .query_row(
            "SELECT b.id FROM copy_batches b WHERE EXISTS(SELECT 1 FROM copies c WHERE c.batch=b.id AND c.status IN ('queued','running'))
             ORDER BY b.id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let batch = match open {
        Some(b) => b,
        None => {
            tx.execute("INSERT INTO copy_batches(folder,started_at) VALUES(?1,?2)", params![dir.to_string_lossy(), now_ms()])?;
            tx.last_insert_rowid()
        }
    };
    let (mut added, mut already) = (0, 0);
    for id in ids {
        let Some((path, size)) =
            tx.query_row("SELECT path,size FROM clips WHERE id=?1 AND missing=0", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).optional()?
        else {
            continue;
        };
        // A copy MEGAN made isn't made smaller again, and a clip whose copy is still there doesn't get a second one.
        let is_copy: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM copies WHERE status='done' AND path=?1 COLLATE NOCASE)", [&path], |r| r.get(0))?;
        let has_copy: Option<(String, Option<String>)> =
            tx.query_row("SELECT status,path FROM copies WHERE clip_id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        let busy = has_copy.as_ref().is_some_and(|(s, p)| s == "running" || s == "queued" || (s == "done" && p.as_deref().is_some_and(|p| Path::new(p).is_file())));
        if is_copy || busy {
            already += 1;
            continue;
        }
        tx.execute(
            "INSERT INTO copies(clip_id,batch,strength,status,original,original_bytes,created_at) VALUES(?1,?2,?3,'queued',?4,?5,?6)
             ON CONFLICT(clip_id) DO UPDATE SET batch=excluded.batch,strength=excluded.strength,status='queued',original=excluded.original,
               original_bytes=excluded.original_bytes,path=NULL,bytes=NULL,error=NULL,created_at=excluded.created_at,finished_at=NULL",
            params![id, batch, mbps, path, size, now_ms()],
        )?;
        added += 1;
    }
    if added == 0 {
        tx.execute("DELETE FROM copy_batches WHERE id=?1 AND NOT EXISTS(SELECT 1 FROM copies WHERE batch=?1)", [batch])?;
    }
    tx.commit()?;
    drop(conn);
    core.notify_workers();
    core.queue_changed();
    Ok(Requested { added, already })
}

/// Starts the thread that makes the copies. A copy cut off by closing MEGAN starts again.
pub fn start(core: &Arc<Core>) -> Result<()> {
    {
        let conn = core.db.lock();
        let unfinished: Vec<String> = conn.prepare("SELECT path FROM copies WHERE status='running' AND path IS NOT NULL")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        for path in unfinished {
            let _ = std::fs::remove_file(Path::new(&path).with_extension("part.mp4")); // only ever our own unfinished file
        }
        conn.execute("UPDATE copies SET status='queued',path=NULL WHERE status='running'", [])?;
    }
    let core = core.clone();
    std::thread::Builder::new().name("copies".into()).spawn(move || {
        crate::queue::background();
        let mut seen = 0;
        loop {
            match next(&core) {
                Ok(true) => {}
                Ok(false) => core.wait_for_work(&mut seen),
                Err(e) => {
                    tracing::error!("copies: {e:#}");
                    core.wait_for_work(&mut seen);
                }
            }
        }
    })?;
    Ok(())
}

struct Job {
    clip_id: i64,
    batch: i64,
    strength: u32,
    original: PathBuf,
}

enum Made {
    Copy(PathBuf, u64),
    /// The copy came out about as big as the original, so there's no point keeping it.
    NoSmaller,
}

/// Makes the next copy, if there is one and now is a good time. Returns whether it did any work.
fn next(core: &Core) -> Result<bool> {
    if core.settings().paused || crate::recorder::library_should_wait(core) {
        return Ok(false);
    }
    let Some(tools) = core.tools() else { return Ok(false) };
    let job = core
        .db
        .lock()
        .query_row(
            "UPDATE copies SET status='running' WHERE clip_id=(SELECT clip_id FROM copies WHERE status='queued' ORDER BY batch,created_at,clip_id LIMIT 1)
             RETURNING clip_id,batch,strength,original",
            [],
            |r| Ok(Job { clip_id: r.get(0)?, batch: r.get(1)?, strength: r.get(2)?, original: PathBuf::from(r.get::<_, String>(3)?) }),
        )
        .optional()?;
    let Some(job) = job else { return Ok(false) };
    core.queue_changed();
    let folder: String = core.db.lock().query_row("SELECT folder FROM copy_batches WHERE id=?1", [job.batch], |r| r.get(0))?;
    let started = std::time::Instant::now();
    let result = make(core, &tools, &job, Path::new(&folder));
    let conn = core.db.lock();
    match result {
        Ok(Made::Copy(path, bytes)) => {
            tracing::info!("smaller copy of {} made in {:?}: {} KB", job.original.display(), started.elapsed(), bytes / 1024);
            conn.execute(
                "UPDATE copies SET status='done',path=?2,bytes=?3,finished_at=?4 WHERE clip_id=?1",
                params![job.clip_id, path.to_string_lossy(), bytes as i64, now_ms()],
            )?
        }
        Ok(Made::NoSmaller) => conn.execute(
            "UPDATE copies SET status='skipped',path=NULL,error='It is already about as small as it can be',finished_at=?2 WHERE clip_id=?1",
            params![job.clip_id, now_ms()],
        )?,
        Err(e) => {
            tracing::warn!("no smaller copy of {}: {e:#}", job.original.display());
            conn.execute(
                "UPDATE copies SET status='failed',path=NULL,error=?2,finished_at=?3 WHERE clip_id=?1",
                params![job.clip_id, format!("{e:#}"), now_ms()],
            )?
        }
    };
    let (left, made): (i64, i64) = conn.query_row(
        "SELECT COALESCE(SUM(status IN ('queued','running')),0),COALESCE(SUM(status='done'),0) FROM copies WHERE batch=?1",
        [job.batch],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    drop(conn);
    core.queue_changed();
    // The report waits in MEGAN's window, which may be hidden in the notification area, so say it's ready.
    if left == 0 && core.settings().clip.notice {
        let title = if made > 0 { "Smaller copies ready" } else { "No smaller copies made" };
        crate::recorder::notice(title, "Open MEGAN to see where they are", made > 0);
    }
    Ok(true)
}

fn make(core: &Core, tools: &Tools, job: &Job, folder: &Path) -> Result<Made> {
    let src = &job.original;
    if !src.is_file() {
        bail!("the original is no longer there");
    }
    crate::recorder::usable(folder).map_err(|e| anyhow!(crate::recorder::why_not(folder, &e)))?;
    let stem = src.file_stem().map_or_else(|| "Clip".into(), |s| s.to_string_lossy().into_owned());
    let dest = free_name(folder, &stem);
    core.db.lock().execute("UPDATE copies SET path=?2 WHERE clip_id=?1", params![job.clip_id, dest.to_string_lossy()])?;
    let part = dest.with_extension("part.mp4");
    if let Err(e) = compress::compress(tools, src, &part, job.strength, &|| false) {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(u64::MAX);
    let (before, after) = (size(src), size(&part));
    if after >= before / 20 * 19 {
        let _ = std::fs::remove_file(&part);
        return Ok(Made::NoSmaller);
    }
    // The same date as the original, so it sorts in the same place.
    if let Ok(modified) = std::fs::metadata(src).and_then(|m| m.modified()) {
        let _ = std::fs::File::options().write(true).open(&part).and_then(|f| f.set_modified(modified));
    }
    std::fs::rename(&part, &dest).map_err(|e| anyhow!(crate::recorder::why_not(folder, &e)))?;
    Ok(Made::Copy(dest, after))
}

/// The original's name, with " (2)" and so on if a file of that name is already there. Never over an existing file.
fn free_name(folder: &Path, stem: &str) -> PathBuf {
    (1..).map(|i| folder.join(if i == 1 { format!("{stem}.mp4") } else { format!("{stem} ({i}).mp4") })).find(|p| !p.exists() && !p.with_extension("part.mp4").exists()).unwrap()
}

// ---------------------------------------------------------------- progress and the report

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Batch {
    id: i64,
    folder: PathBuf,
    total: i64,
    done: i64,
    skipped: i64,
    failed: i64,
    /// Still to make, including the one being made.
    waiting: i64,
    /// The clip being made now.
    current: Option<String>,
    /// Originals and copies of the ones made.
    before: i64,
    after: i64,
    /// Each folder the originals are in, with one of its clips to show it by.
    originals: Vec<(PathBuf, i64)>,
    problems: Vec<(String, String)>,
    /// Waiting for a game to close, or for the queue to be resumed.
    paused: bool,
    in_library: bool,
    seen: bool,
}

/// The newest batch: how far along it is, or what it made.
pub fn status(core: &Core) -> Result<Option<Batch>> {
    let paused = core.settings().paused || crate::recorder::library_should_wait(core);
    let conn = core.db.lock();
    let Some((id, folder, seen)) =
        conn.query_row("SELECT id,folder,seen FROM copy_batches ORDER BY id DESC LIMIT 1", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, bool>(2)?))).optional()?
    else {
        return Ok(None);
    };
    let (total, done, skipped, failed, waiting, before, after) = conn.query_row(
        "SELECT COUNT(*),COALESCE(SUM(status='done'),0),COALESCE(SUM(status='skipped'),0),COALESCE(SUM(status='failed'),0),
                COALESCE(SUM(status IN ('queued','running')),0),
                COALESCE(SUM(CASE WHEN status='done' THEN original_bytes END),0),COALESCE(SUM(CASE WHEN status='done' THEN bytes END),0)
         FROM copies WHERE batch=?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
    )?;
    let name = |p: &str| Path::new(p).file_name().map_or_else(|| p.to_owned(), |n| n.to_string_lossy().into_owned());
    let current = conn.query_row("SELECT original FROM copies WHERE batch=?1 AND status='running'", [id], |r| r.get::<_, String>(0)).optional()?.map(|p| name(&p));
    let mut originals: Vec<(PathBuf, i64)> = Vec::new();
    let mut st = conn.prepare("SELECT clip_id,original FROM copies WHERE batch=?1 ORDER BY status<>'done',clip_id")?;
    for row in st.query_map([id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        let (clip, path) = row?;
        let dir = Path::new(&path).parent().map(Path::to_path_buf).unwrap_or_default();
        if !originals.iter().any(|(d, _)| d == &dir) {
            originals.push((dir, clip));
        }
    }
    let problems = conn
        .prepare("SELECT original,COALESCE(error,'') FROM copies WHERE batch=?1 AND status='failed' ORDER BY clip_id LIMIT 5")?
        .query_map([id], |r| Ok((name(&r.get::<_, String>(0)?), r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let folder = PathBuf::from(folder);
    let in_library = crate::db::folders(&conn)?.iter().any(|f| f.enabled && crate::recorder::is_inside(&folder, Path::new(&f.path)));
    Ok(Some(Batch { id, folder, total, done, skipped, failed, waiting, current, before, after, originals, problems, paused, in_library, seen }))
}

pub fn dismiss(core: &Core, batch: i64) -> Result<()> {
    core.db.lock().execute("UPDATE copy_batches SET seen=1 WHERE id=?1", [batch])?;
    core.queue_changed();
    Ok(())
}

/// Stops after the copy being made now; the rest aren't made.
pub fn stop(core: &Core) -> Result<()> {
    let conn = core.db.lock();
    conn.execute("DELETE FROM copies WHERE status='queued'", [])?;
    conn.execute("DELETE FROM copy_batches WHERE NOT EXISTS(SELECT 1 FROM copies WHERE batch=copy_batches.id)", [])?;
    drop(conn);
    core.queue_changed();
    Ok(())
}

/// Shows one of the batch's copies in File Explorer, or the folder if none was made.
pub fn show(core: &Core, batch: i64) -> Result<PathBuf> {
    let conn = core.db.lock();
    let copy: Option<String> =
        conn.query_row("SELECT path FROM copies WHERE batch=?1 AND status='done' ORDER BY finished_at DESC LIMIT 1", [batch], |r| r.get(0)).optional()?;
    let folder: String = conn.query_row("SELECT folder FROM copy_batches WHERE id=?1", [batch], |r| r.get(0))?;
    Ok(copy.map(PathBuf::from).filter(|p| p.is_file()).unwrap_or_else(|| PathBuf::from(folder)))
}

/// A folder holding smaller copies that are still there.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    folder: PathBuf,
    copies: i64,
    bytes: i64,
    /// The most recent copy in it, to show the folder by.
    newest: PathBuf,
}

/// Every folder with smaller copies in it, newest first. Copies deleted or moved since aren't counted.
pub fn places(core: &Core) -> Result<Vec<Place>> {
    let conn = core.db.lock();
    let mut st = conn.prepare("SELECT path,COALESCE(bytes,0) FROM copies WHERE status='done' AND path IS NOT NULL ORDER BY finished_at DESC")?;
    let mut out: Vec<Place> = vec![];
    for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (path, bytes) = row?;
        let path = PathBuf::from(path);
        if !path.is_file() {
            continue;
        }
        let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
        match out.iter_mut().find(|p| p.folder == folder) {
            Some(p) => { p.copies += 1; p.bytes += bytes; }
            None => out.push(Place { folder, copies: 1, bytes, newest: path }),
        }
    }
    Ok(out)
}

/// Every smaller copy made: when it finished (ms), the original's size and the copy's, for the monthly recap.
pub fn savings(core: &Core) -> Result<Vec<[i64; 3]>> {
    let conn = core.db.lock();
    let mut st = conn.prepare("SELECT finished_at,original_bytes,bytes FROM copies WHERE status='done' AND finished_at IS NOT NULL AND bytes IS NOT NULL")?;
    let rows = st.query_map([], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?]))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// This clip's smaller copy, if it has one that's still there.
pub fn copy_of(core: &Core, clip: i64) -> Result<Option<PathBuf>> {
    let path: Option<String> = core.db.lock().query_row("SELECT path FROM copies WHERE clip_id=?1 AND status='done'", [clip], |r| r.get(0)).optional()?.flatten();
    Ok(path.map(PathBuf::from).filter(|p| p.is_file()))
}

pub fn batch_folder(core: &Core, batch: i64) -> Result<PathBuf> {
    Ok(PathBuf::from(core.db.lock().query_row("SELECT folder FROM copy_batches WHERE id=?1", [batch], |r| r.get::<_, String>(0))?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_keep_the_original_name_and_never_overwrite() {
        let dir = std::env::temp_dir().join(format!("megan-copies-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(free_name(&dir, "VALORANT 2026-12-12"), dir.join("VALORANT 2026-12-12.mp4"));
        std::fs::write(dir.join("VALORANT 2026-12-12.mp4"), b"").unwrap();
        std::fs::write(dir.join("VALORANT 2026-12-12 (2).part.mp4"), b"").unwrap(); // another copy still being made
        assert_eq!(free_name(&dir, "VALORANT 2026-12-12"), dir.join("VALORANT 2026-12-12 (3).mp4"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

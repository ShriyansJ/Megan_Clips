//! Making saved clips and recordings smaller, one at a time, once you've stopped playing.
//!
//! Encoding one takes the graphics card for several seconds, and a fifth or more of a game's frames with it. So it waits while
//! you play, and stops if you go back to a game part-way, unless you've chosen to let work carry on.
use super::compress;
use crate::media::{self, Tools};
use crate::state::Core;
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// One that keeps being cut off, by a crash for instance, is left at full size after this many tries.
const MAX_ATTEMPTS: i64 = 3;

#[derive(Debug, PartialEq)]
struct Job {
    id: i64,
    path: PathBuf,
    mbps: u32,
    size: u64,
    recording: bool,
}

/// Remembers that a clip just saved, `size` bytes at full size, is to be made smaller.
pub(super) fn queue(conn: &Connection, id: i64, mbps: u32, size: u64, recording: bool) -> Result<()> {
    conn.execute("INSERT OR REPLACE INTO shrinks(clip_id,mbps,size,recording) VALUES(?1,?2,?3,?4)", params![id, mbps, size as i64, recording])?;
    Ok(())
}

/// Starts the thread that does it, carrying on with any left from last time.
pub fn start(core: &Arc<Core>) -> Result<()> {
    recover(&core.db.lock())?;
    let core = core.clone();
    std::thread::Builder::new().name("shrink".into()).spawn(move || {
        let mut seen = 0;
        while !super::quitting(&core) {
            match next(&core) {
                Ok(true) => {}
                Ok(false) => core.wait_for_work(&mut seen),
                Err(e) => {
                    tracing::error!("making clips smaller: {e:#}");
                    core.wait_for_work(&mut seen);
                }
            }
        }
    })?;
    Ok(())
}

/// Anything marked running when MEGAN starts was cut off by closing it.
fn recover(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM shrinks WHERE status='running' AND attempts>=?1", [MAX_ATTEMPTS])?;
    conn.execute("UPDATE shrinks SET status='queued' WHERE status='running'", [])?;
    Ok(())
}

/// Takes the smallest one waiting, so a long recording doesn't hold up the clips. Its thumbnail comes first, and one whose
/// drive is unplugged waits until it's back.
fn claim(conn: &Connection) -> Result<Option<Job>> {
    conn.execute("DELETE FROM shrinks WHERE status='queued' AND size<>(SELECT size FROM clips WHERE id=clip_id)", [])?; // changed since
    let waiting: Vec<Job> = conn
        .prepare_cached(
            "SELECT s.clip_id,c.path,s.mbps,s.size,s.recording FROM shrinks s JOIN clips c ON c.id=s.clip_id
             WHERE s.status='queued' AND c.missing=0
               AND NOT EXISTS(SELECT 1 FROM jobs j WHERE j.clip_id=s.clip_id AND j.kind='index' AND j.status IN ('queued','running'))
             ORDER BY s.size,s.clip_id",
        )?
        .query_map([], |r| Ok(Job { id: r.get(0)?, path: PathBuf::from(r.get::<_, String>(1)?), mbps: r.get(2)?, size: r.get::<_, i64>(3)? as u64, recording: r.get(4)? }))?
        .collect::<rusqlite::Result<_>>()?;
    let Some(job) = waiting.into_iter().find(|j| j.path.is_file()) else { return Ok(None) };
    conn.execute("UPDATE shrinks SET status='running',attempts=attempts+1 WHERE clip_id=?1", [job.id])?;
    Ok(Some(job))
}

/// Puts one that was stopped back in the queue. Stopping for a game isn't a failed try.
fn put_back(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("UPDATE shrinks SET status='queued',attempts=attempts-1 WHERE clip_id=?1", [id])?;
    Ok(())
}

fn forget(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM shrinks WHERE clip_id=?1", [id])?;
    Ok(())
}

/// Makes the next one smaller, if there is one and now is a good time. Returns whether it did any work.
fn next(core: &Arc<Core>) -> Result<bool> {
    let any = core.db.lock().query_row("SELECT 1 FROM shrinks WHERE status='queued' LIMIT 1", [], |_| Ok(())).optional()?;
    if any.is_none() || super::library_should_wait(core) {
        return Ok(false);
    }
    let Some(tools) = core.tools() else { return Ok(false) };
    let Some(job) = claim(&core.db.lock())? else { return Ok(false) };
    static TURN: AtomicU64 = AtomicU64::new(0);
    let scratch = core.cache.join("tmp").join(format!("shrink-{}", TURN.fetch_add(1, Ordering::Relaxed)));
    let small = scratch.join("small.mp4");
    let stop = || super::quitting(core) || super::library_should_wait(core);
    match make(&tools, &job, &scratch, &small, &stop) {
        Ok(Some(probe)) => {
            // It may have to wait until you've finished watching the clip, which mustn't hold up the others.
            let core = core.clone();
            std::thread::spawn(move || {
                if let Err(e) = crate::library::put_smaller(&core, job.id, job.size, &small, &probe) {
                    tracing::warn!("kept full size: {e:#}");
                }
                let _ = std::fs::remove_dir_all(&scratch); // only ever our own copies
                if !super::quitting(&core) {
                    let _ = forget(&core.db.lock(), job.id);
                }
            });
            return Ok(true);
        }
        Ok(None) => {
            tracing::info!("compressing didn't make clip {} smaller, so it's kept as recorded", job.id);
            forget(&core.db.lock(), job.id)?;
        }
        Err(e) if e.is::<media::Stopped>() => {
            tracing::info!("making clip {} smaller waits until you've stopped playing", job.id);
            put_back(&core.db.lock(), job.id)?;
        }
        Err(e) => {
            tracing::warn!("kept full size: {e:#}");
            forget(&core.db.lock(), job.id)?;
        }
    }
    let _ = std::fs::remove_dir_all(&scratch); // only ever our own copies
    Ok(true)
}

/// Writes a smaller copy to `small`, or returns `None` if it doesn't come out smaller.
fn make(tools: &Tools, job: &Job, scratch: &Path, small: &Path, stop: &dyn Fn() -> bool) -> Result<Option<media::Probe>> {
    std::fs::create_dir_all(scratch)?;
    // A clip is read from a copy, so the one in your clips folder isn't in use and can be renamed or deleted meanwhile.
    // A recording can be tens of gigabytes, so there's only ever the one of it.
    let full = if job.recording {
        job.path.clone()
    } else {
        let full = scratch.join("full.mp4");
        std::fs::copy(&job.path, &full)?;
        full
    };
    compress::compress(tools, &full, small, job.mbps, stop)?;
    if std::fs::metadata(small)?.len() >= job.size / 20 * 19 {
        return Ok(None);
    }
    Ok(Some(media::probe(tools, small)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn clips_wait_their_turn_and_survive_being_stopped() {
        let dir = std::env::temp_dir().join(format!("megan-shrink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = db::Db::open(&dir.join("test.db")).unwrap();
        let conn = db.lock();
        let add = |name: &str, size: i64| {
            let path = dir.join(name);
            std::fs::write(&path, b"video").unwrap();
            conn.execute("INSERT INTO clips(path,name,ext,size,mtime,added_at) VALUES(?1,?2,'mp4',?3,0,0)", params![path.to_string_lossy(), name, size]).unwrap();
            conn.last_insert_rowid()
        };
        let (long, clip, unplugged) = (add("long.mp4", 900), add("clip.mp4", 100), add("unplugged.mp4", 50));
        for (id, size, recording) in [(long, 900, true), (clip, 100, false), (unplugged, 50, false)] {
            queue(&conn, id, 6, size, recording).unwrap();
        }
        std::fs::remove_file(dir.join("unplugged.mp4")).unwrap();

        // Its thumbnail isn't made yet, so the recording goes first; then the clip does.
        db::enqueue(&conn, clip, "index").unwrap();
        let job = claim(&conn).unwrap().unwrap();
        assert_eq!((job.id, job.recording), (long, true));
        conn.execute("UPDATE jobs SET status='done'", []).unwrap();
        // Going back to a game any number of times never counts as failing.
        for _ in 0..5 {
            assert_eq!(claim(&conn).unwrap().unwrap().id, clip);
            put_back(&conn, clip).unwrap();
        }
        assert_eq!(claim(&conn).unwrap().unwrap().id, clip);
        assert_eq!(claim(&conn).unwrap(), None); // the only other one's file isn't there

        // Closed part-way: both carry on next time, but not for ever.
        for _ in 1..MAX_ATTEMPTS {
            recover(&conn).unwrap();
            assert_eq!(claim(&conn).unwrap().unwrap().id, clip);
            assert_eq!(claim(&conn).unwrap().unwrap().id, long);
        }
        recover(&conn).unwrap();
        assert_eq!(claim(&conn).unwrap(), None);

        // Changed since it was saved: left alone.
        queue(&conn, clip, 6, 100, false).unwrap();
        conn.execute("UPDATE clips SET size=70 WHERE id=?1", [clip]).unwrap();
        assert_eq!(claim(&conn).unwrap(), None);
        let left: Vec<i64> = conn.prepare("SELECT clip_id FROM shrinks").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(left, [unplugged]);
        drop(conn);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Stops part-way through a real clip: it must stop soon, leave no file, and not count against the encoder.
    #[test]
    #[ignore = "needs a clip: MEGAN_IN=clip.mp4 MEGAN_OUT=folder"]
    fn stops_when_a_game_starts() {
        let tools = media::find_tools(None).unwrap();
        let out = PathBuf::from(std::env::var("MEGAN_OUT").unwrap()).join("stopped");
        let path = PathBuf::from(std::env::var("MEGAN_IN").unwrap());
        let job = Job { id: 1, size: std::fs::metadata(&path).unwrap().len(), path, mbps: 6, recording: false };
        let small = out.join("small.mp4");
        let asked = std::cell::Cell::new(None::<std::time::Instant>);
        let began = std::time::Instant::now();
        let playing = || {
            let yes = small.exists() && began.elapsed().as_secs_f32() > 2.0; // well into the encode itself
            if yes && asked.get().is_none() {
                asked.set(Some(std::time::Instant::now()));
            }
            yes
        };
        let e = make(&tools, &job, &out, &small, &playing).unwrap_err();
        println!("stopped {:?} after the game started", asked.get().unwrap().elapsed());
        assert!(e.is::<media::Stopped>(), "{e:#}");
        assert!(!small.exists() && asked.get().unwrap().elapsed().as_secs_f32() < 0.5);
        // And it works the next time it's tried.
        let t = std::time::Instant::now();
        let probe = make(&tools, &job, &out, &small, &|| false).unwrap().expect("smaller");
        println!("then made smaller in {:?}: {} x {}, {:.2} s, {}", t.elapsed(), probe.width, probe.height, probe.duration, probe.video_codec);
        let _ = std::fs::remove_dir_all(&out);
    }
}

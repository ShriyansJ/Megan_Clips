//! Finding damaged clips. When you ask, each clip is played through from start to end by FFmpeg, one at a time in the
//! background, and any it has trouble with is listed. Clips are only ever read.
//!
//! The processor does the decoding, not the graphics card: a card hides damage inside a frame instead of reporting it.
//! Even so, one spoiled frame can decode without complaint, so a clean result means "plays through", not "perfect".
use crate::db::now_ms;
use crate::media::{self, Tools};
use crate::state::{lock, Core};
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// FFmpeg has to get somewhere in this long, or the clip is given up on.
const STUCK: Duration = Duration::from_secs(180);

#[derive(Default)]
pub struct Checks {
    /// The clip being played through, and the FFmpeg doing it. Whoever takes it out stops it.
    playing: Mutex<Option<(i64, Child)>>,
    /// Held while one is being started, and by `let_go`, so a clip isn't opened again just as you rename it.
    gate: Mutex<()>,
}

/// Windows won't rename or delete a file FFmpeg has open, so if it's this clip, it's stopped and checked again later.
/// No other check starts until what's returned is dropped.
pub fn let_go(core: &Core, id: i64) -> MutexGuard<'_, ()> {
    let gate = lock(&core.checks.gate);
    let mut playing = lock(&core.checks.playing);
    if playing.as_ref().is_some_and(|(p, _)| *p == id) {
        end(&mut playing);
    }
    gate
}

/// MEGAN is closing. The clip is checked again from the start next time.
pub fn quit(core: &Core) {
    let _gate = lock(&core.checks.gate); // not between a check being chosen and started
    end(&mut lock(&core.checks.playing));
}

fn end(playing: &mut Option<(i64, Child)>) {
    if let Some((_, mut child)) = playing.take() {
        let _ = child.kill();
        let _ = child.wait(); // only then is its file closed
    }
}

/// Checks cut off by closing MEGAN start again.
pub fn recover(conn: &Connection) -> Result<()> {
    conn.execute("UPDATE checks SET status='queued' WHERE status='running'", [])?;
    Ok(())
}

/// Starts the thread that does the checking.
pub fn start(core: &Arc<Core>) -> Result<()> {
    recover(&core.db.lock())?;
    let core = core.clone();
    std::thread::Builder::new().name("checks".into()).spawn(move || {
        // Only FFmpeg runs at low priority: this thread does next to nothing, and mustn't be slow to let go of a clip.
        media::background_thread();
        let mut seen = 0;
        loop {
            match next(&core) {
                Ok(true) => {}
                Ok(false) => core.wait_for_work(&mut seen),
                Err(e) => {
                    tracing::error!("checks: {e:#}");
                    core.wait_for_work(&mut seen);
                }
            }
        }
    })?;
    Ok(())
}

// ---------------------------------------------------------------- the queue

/// A result still counts while the file is the one that was checked.
const FRESH: &str = "k.status='done' AND k.size=c.size AND k.mtime=c.mtime";

/// Queues every clip that hasn't been checked, or `again` every clip there is. Returns how many.
pub fn request(core: &Core, again: bool) -> Result<usize> {
    core.tools_to("check clips")?;
    let added = queue(&core.db.lock(), again)?;
    core.notify_workers();
    core.queue_changed();
    Ok(added)
}

fn queue(conn: &Connection, again: bool) -> Result<usize> {
    Ok(conn.execute(
        &format!(
            "INSERT INTO checks(clip_id,status) SELECT c.id,'queued' FROM clips c LEFT JOIN checks k ON k.clip_id=c.id
             WHERE c.missing=0 AND COALESCE(k.status,'done')='done' AND (?1 OR k.clip_id IS NULL OR NOT COALESCE({FRESH},0))
             ON CONFLICT(clip_id) DO UPDATE SET status='queued'"
        ),
        [again],
    )?)
}

/// Stops, keeping what's been found so far.
pub fn stop(core: &Core) -> Result<()> {
    let _gate = lock(&core.checks.gate); // not between a check being chosen and started
    unqueue(&core.db.lock())?;
    end(&mut lock(&core.checks.playing));
    core.queue_changed();
    Ok(())
}

/// Clips checked before keep that result.
fn unqueue(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM checks WHERE status<>'done' AND checked_at IS NULL", [])?;
    conn.execute("UPDATE checks SET status='done' WHERE status<>'done'", [])?;
    Ok(())
}

/// You've looked at it and it's fine: it isn't listed again unless the file changes.
pub fn dismiss(core: &Core, id: i64) -> Result<()> {
    core.db.lock().execute("UPDATE checks SET fine=1 WHERE clip_id=?1", [id])?;
    core.queue_changed();
    Ok(())
}

struct Job {
    id: i64,
    path: PathBuf,
    size: i64,
    mtime: i64,
    duration: f64,
}

fn waits(core: &Core) -> bool {
    core.settings().paused || crate::recorder::library_should_wait(core)
}

/// Checks the next clip, newest first, if there is one and now is a good time. Returns whether it did any work.
fn next(core: &Core) -> Result<bool> {
    if waits(core) {
        return Ok(false);
    }
    let Some(tools) = core.tools() else { return Ok(false) };
    let (job, play) = {
        let _gate = lock(&core.checks.gate);
        if crate::recorder::quitting(core) {
            return Ok(false);
        }
        let claimed = claim(&core.db.lock())?;
        let Some(job) = claimed else { return Ok(false) };
        let play = match std::fs::File::open(&job.path) {
            Ok(_) => Play::start(core, &tools, &job),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                core.db.lock().execute("DELETE FROM checks WHERE clip_id=?1", [job.id])?;
                return Ok(true); // the next scan notices it's gone
            }
            Err(e) => {
                record(&core.db.lock(), &job, Some(&Problem { kind: "unchecked", at: None, detail: e.to_string() }))?;
                return Ok(true);
            }
        };
        (job, play)
    };
    core.queue_changed();
    let found = match play.and_then(|p| p.finish(core, &job)) {
        Ok(Some(found)) => found,
        stopped => {
            // Something more important came along, or FFmpeg wouldn't start, so it waits for another turn.
            core.db.lock().execute("UPDATE checks SET status='queued' WHERE clip_id=?1 AND status='running'", [job.id])?;
            core.queue_changed();
            return stopped.map(|_| true);
        }
    };
    let (left, listed) = {
        let conn = core.db.lock();
        let found = match found {
            None => glitched(&conn, job.id)?,
            found => found,
        };
        if let Some(p) = &found {
            tracing::info!("{} may be damaged: {} at {:?} s: {}", job.path.display(), p.kind, p.at, p.detail);
        }
        record(&conn, &job, found.as_ref())?;
        let left: i64 = conn.query_row("SELECT COUNT(*) FROM checks k JOIN clips c ON c.id=k.clip_id WHERE k.status<>'done' AND c.missing=0", [], |r| r.get(0))?;
        (left, if left == 0 { problems(&conn)?.len() } else { 0 })
    };
    core.queue_changed();
    if left == 0 && core.settings().clip.notice {
        let says = match listed {
            0 => "No damage found".to_owned(),
            1 => "1 clip needs a look in Storage".to_owned(),
            n => format!("{n} clips need a look in Storage"),
        };
        crate::recorder::notice("Finished checking clips", &says, listed == 0);
    }
    Ok(true)
}

fn claim(conn: &Connection) -> Result<Option<Job>> {
    let id: Option<i64> = conn
        .query_row(
            "UPDATE checks SET status='running' WHERE clip_id=(
               SELECT k.clip_id FROM checks k JOIN clips c ON c.id=k.clip_id WHERE k.status='queued' AND c.missing=0 ORDER BY c.mtime DESC LIMIT 1)
             RETURNING clip_id",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let Some(id) = id else { return Ok(None) };
    let sql = "SELECT c.path,c.size,c.mtime,COALESCE(m.duration,0) FROM clips c LEFT JOIN clip_metadata m ON m.clip_id=c.id WHERE c.id=?1";
    Ok(Some(conn.query_row(sql, [id], |r| Ok(Job { id, path: PathBuf::from(r.get::<_, String>(0)?), size: r.get(1)?, mtime: r.get(2)?, duration: r.get(3)? }))?))
}

fn record(conn: &Connection, job: &Job, found: Option<&Problem>) -> Result<()> {
    conn.execute(
        "UPDATE checks SET status='done',fine=(fine AND size IS ?2 AND mtime IS ?3),size=?2,mtime=?3,problem=?4,at=?5,detail=?6,checked_at=?7 WHERE clip_id=?1",
        params![job.id, job.size, job.mtime, found.map(|p| p.kind), found.and_then(|p| p.at), found.map(|p| &p.detail), now_ms()],
    )?;
    Ok(())
}

// ---------------------------------------------------------------- playing a clip through

#[derive(Debug, Clone, PartialEq)]
struct Problem {
    kind: &'static str,
    at: Option<f64>,
    detail: String,
}

struct Play {
    /// How far through the clip FFmpeg has got, in microseconds.
    reached: Arc<AtomicI64>,
    progress: std::thread::JoinHandle<()>,
    complaints: std::thread::JoinHandle<Vec<Complaint>>,
}

#[derive(Debug, Clone, PartialEq)]
struct Complaint {
    of: Part,
    at: f64,
    text: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    Picture,
    Sound,
    File,
}

impl Play {
    fn start(core: &Core, tools: &Tools, job: &Job) -> Result<Self> {
        let mut child = play(tools, &job.path)?;
        if !crate::recorder::in_a_game(core) {
            media::full_speed(&child); // a whole library takes long enough; but if you have it carry on while you play, your game comes first
        }
        let play = Self::follow(&mut child);
        *lock(&core.checks.playing) = Some((job.id, child));
        Ok(play)
    }

    fn follow(child: &mut Child) -> Self {
        let (out, err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
        let reached = Arc::new(AtomicI64::new(0));
        let (writes, reads) = (reached.clone(), reached.clone());
        let progress = std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(std::result::Result::ok) {
                if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.parse::<i64>().ok()) {
                    writes.fetch_max(us, Ordering::Relaxed);
                }
            }
        });
        let complaints = std::thread::spawn(move || {
            let mut out: Vec<Complaint> = Vec::new();
            for line in BufReader::new(err).split(b'\n').map_while(std::result::Result::ok) {
                // A badly damaged clip can have thousands, and the first few say enough. The rest are still read, or FFmpeg would stall.
                if out.len() < 50 {
                    let at = reads.load(Ordering::Relaxed) as f64 / 1e6;
                    out.extend(complaint(&String::from_utf8_lossy(&line)).map(|(of, text)| Complaint { of, at, text }));
                }
            }
            out
        });
        Self { reached, progress, complaints }
    }

    /// Waits for it to finish. `None` if it was stopped part-way: to let go of the file, or because you've started playing.
    fn finish(self, core: &Core, job: &Job) -> Result<Option<Option<Problem>>> {
        let (mut looked, mut moved, mut at) = (Instant::now(), Instant::now(), 0);
        let ended = loop {
            std::thread::sleep(Duration::from_millis(50));
            let mut playing = lock(&core.checks.playing);
            let Some((_, child)) = playing.as_mut() else { break None }; // somebody needed the file
            if let Some(status) = child.try_wait()? {
                *playing = None;
                break Some(Ok(status.success()));
            }
            let reached = self.reached.load(Ordering::Relaxed);
            if reached != at {
                (at, moved) = (reached, Instant::now());
            } else if moved.elapsed() > STUCK {
                end(&mut playing);
                break Some(Err("FFmpeg got stuck on it"));
            }
            drop(playing); // what's next asks Windows what's in front, which can take a moment
            if looked.elapsed() > Duration::from_secs(1) {
                looked = Instant::now();
                if waits(core) {
                    end(&mut lock(&core.checks.playing));
                    break None;
                }
            }
        };
        let _ = self.progress.join();
        let complaints = self.complaints.join().unwrap_or_default();
        Ok(ended.map(|e| match e {
            Ok(worked) => verdict(worked, self.reached.load(Ordering::Relaxed) as f64 / 1e6, job.duration, &complaints),
            Err(why) => Some(Problem { kind: "unchecked", at: None, detail: why.into() }),
        }))
    }
}

/// Decodes all of the picture and sound and throws it away, saying how far it's got as it goes.
fn play(tools: &Tools, path: &Path) -> Result<Child> {
    let mut c = media::command(&tools.ffmpeg);
    // Smoothing between blocks is only for looking at, and takes time: damage is found without it.
    c.args(["-v", "error", "-nostdin", "-progress", "pipe:1", "-stats_period", "0.1", "-threads", "2", "-skip_loop_filter", "all", "-i"]).arg(path);
    // Every frame just as it's timed in the file, so uneven timing isn't mistaken for damage.
    c.args(["-map", "0:v:0", "-map", "0:a?", "-fps_mode", "passthrough", "-enc_time_base:v", "demux", "-f", "null", "-"]);
    c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().context("could not start FFmpeg")
}

/// One line of what FFmpeg says, like "[hevc @ 000001a5b4bad040] [dec:hevc @ …] what's wrong": which part of the clip it's
/// about, and what's wrong. Nothing if it isn't about the clip.
fn complaint(line: &str) -> Option<(Part, String)> {
    const SOUND: [&str; 12] = ["aac", "aac_latm", "opus", "libopus", "mp3", "mp3float", "ac3", "eac3", "vorbis", "flac", "wmav2", "wmapro"];
    const FILE: [&str; 5] = ["avi", "flv", "mpegts", "asf", "matroska,webm"];
    let mut said = line.trim();
    let mut of = None;
    while let Some((from, rest)) = said.strip_prefix('[').and_then(|s| s.split_once("] ")) {
        let name = from.split(" @ ").next().unwrap_or_default();
        let name = name.rsplit([':', '/']).next().unwrap_or_default(); // "aist#0:1/aac", "dec:aac"
        if name == "null" {
            return None; // where the frames are thrown away, complaining about their timing
        }
        of.get_or_insert(if SOUND.contains(&name) || name.starts_with("pcm_") {
            Part::Sound
        } else if FILE.contains(&name) || name.starts_with("mov,mp4") || name.starts_with("in#") {
            Part::File
        } else {
            Part::Picture
        });
        said = rest;
    }
    (!said.is_empty() && !said.starts_with("Last message repeated")).then(|| (of.unwrap_or(Part::File), said.to_owned()))
}

/// What's wrong with a clip, from how far it played and what FFmpeg said on the way.
fn verdict(worked: bool, reached: f64, duration: f64, complaints: &[Complaint]) -> Option<Problem> {
    let first = |of: Part| complaints.iter().find(|c| c.of == of);
    let says = |c: Option<&Complaint>| c.map(|c| c.text.clone()).unwrap_or_default();
    if reached <= 0.0 {
        return Some(Problem { kind: "unreadable", at: None, detail: says(complaints.first()) });
    }
    // Sound often runs a little longer or shorter than the picture, which isn't damage.
    let short = reached < duration - (duration * 0.02).max(1.0);
    let picture = first(Part::Picture);
    // A clip that's cut off usually ends on half a frame. What's said about that comes up to a few seconds before the end.
    if short && picture.is_none_or(|c| reached - c.at < 3.0) {
        return Some(Problem { kind: "short", at: Some(reached), detail: says(first(Part::File).or(picture)) });
    }
    if let Some(c) = picture {
        return Some(Problem { kind: "picture", at: Some(c.at), detail: c.text.clone() });
    }
    if let Some(c) = first(Part::Sound) {
        return Some(Problem { kind: "sound", at: Some(c.at), detail: c.text.clone() });
    }
    (!worked).then(|| Problem { kind: "unchecked", at: None, detail: says(complaints.first()) })
}

// ---------------------------------------------------------------- what an older MEGAN did

/// When 1.2.9 was made and 1.2.18 came out, in milliseconds. Saving a clip in the versions between could spoil the next ten
/// seconds or so of what was still being recorded, so another clip with those seconds in it may have a broken picture. Making
/// it smaller afterwards hid that from FFmpeg, so it can only be told from when the clips were saved.
const SPOILED: (i64, i64) = (1_797_212_340_000, 1_797_791_476_000);

fn glitched(conn: &Connection, id: i64) -> Result<Option<Problem>> {
    // Clips of the whole screen don't say who recorded them, except by name.
    let ours = |m: &str, c: &str| format!("({m}.recorder='{}' OR ({m}.recorder IS NULL AND {c}.name LIKE 'Screen 20__-__-__ %'))", crate::recorder::RECORDER);
    // Two that began together are the same recording: a clip and its trimmed or smaller copy. A trimmed one doesn't end when it was saved.
    let sql = format!(
        "SELECT (bm.recorded_at+bm.duration*1000-am.recorded_at)/1000.0 AS saved
         FROM clips a JOIN clip_metadata am ON am.clip_id=a.id, clips b JOIN clip_metadata bm ON bm.clip_id=b.id
         WHERE a.id=?1 AND ABS(bm.recorded_at-am.recorded_at)>1000 AND b.name NOT LIKE '% trimmed%' AND {} AND {} AND am.recorded_at BETWEEN ?2 AND ?3
           AND saved>-9 AND saved<am.duration-0.5
         ORDER BY saved LIMIT 1",
        ours("am", "a"),
        ours("bm", "b")
    );
    let saved = conn.query_row(&sql, params![id, SPOILED.0, SPOILED.1], |r| r.get::<_, f64>(0)).optional()?;
    Ok(saved.map(|at| Problem { kind: "glitch", at: Some(at.max(0.0)), detail: String::new() }))
}

// ---------------------------------------------------------------- progress and the list

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// Every clip in the library, how many of them have been checked as they are now, and how many are still to do.
    total: i64,
    checked: i64,
    waiting: i64,
    /// The clip being checked now.
    current: Option<String>,
    /// Waiting for a game to close, or for the queue to be resumed.
    paused: bool,
    problems: Vec<Listed>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    id: i64,
    problem: String,
    at: Option<f64>,
    detail: Option<String>,
}

pub fn status(core: &Core) -> Result<Status> {
    let paused = waits(core);
    let conn = core.db.lock();
    let (total, checked, waiting) = conn.query_row(
        &format!("SELECT COUNT(*),COALESCE(SUM({FRESH}),0),COALESCE(SUM(k.status<>'done'),0) FROM clips c LEFT JOIN checks k ON k.clip_id=c.id WHERE c.missing=0"),
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let current = conn.query_row("SELECT c.name FROM checks k JOIN clips c ON c.id=k.clip_id WHERE k.status='running'", [], |r| r.get(0)).optional()?;
    Ok(Status { total, checked, waiting, current, paused, problems: problems(&conn)? })
}

/// Clips with something wrong that you haven't said are fine, worst first. One being checked again stays listed until it's done.
fn problems(conn: &Connection) -> Result<Vec<Listed>> {
    let mut st = conn.prepare(
        "SELECT c.id,k.problem,k.at,k.detail FROM checks k JOIN clips c ON c.id=k.clip_id
         WHERE c.missing=0 AND k.problem IS NOT NULL AND k.fine=0 AND k.size=c.size AND k.mtime=c.mtime
         ORDER BY CASE k.problem WHEN 'unreadable' THEN 0 WHEN 'short' THEN 1 WHEN 'picture' THEN 2 WHEN 'sound' THEN 3 WHEN 'glitch' THEN 4 ELSE 5 END,c.mtime DESC",
    )?;
    let rows = st.query_map([], |r| Ok(Listed { id: r.get(0)?, problem: r.get(1)?, at: r.get(2)?, detail: r.get(3)? }))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests;

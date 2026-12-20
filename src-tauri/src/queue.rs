//! The persistent processing queue. Jobs live in SQLite, so closing the app just pauses the work.
use crate::ai::{classify, clip, model::MODEL_ID, ocr};
use crate::state::{lock, Core, Vectors};
use crate::db::{self, now_ms, Settings};
use crate::{games, highlights, media};
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const AI_FRAMES: usize = 6;
const MAX_ATTEMPTS: i64 = 3;
const MAX_WORKERS: u8 = 8;
const MAX_EXEMPLARS: i64 = 150; // per game, newest first

struct Job {
    id: i64,
    clip_id: i64,
    kind: String,
    /// Where the clip was when the job started, so a rename part-way through is noticed.
    path: String,
}

/// Anything marked running when the app starts was cut off by a shutdown.
pub fn recover(conn: &Connection) -> Result<usize> {
    conn.execute(
        "UPDATE jobs SET status='failed', error='Interrupted repeatedly while processing this file' WHERE status='running' AND attempts>=?1",
        [MAX_ATTEMPTS],
    )?;
    Ok(conn.execute("UPDATE jobs SET status='queued' WHERE status='running'", [])?)
}

pub fn start(core: &Arc<Core>) {
    for n in 0..MAX_WORKERS {
        let core = core.clone();
        std::thread::Builder::new().name(format!("worker-{n}")).spawn(move || worker(core, n)).expect("spawn worker");
    }
}

fn worker(core: Arc<Core>, n: u8) {
    background();
    let mut seen = 0;
    let mut reader: Option<ocr::Ocr> = None;
    loop {
        let s = core.settings();
        let job = if s.paused || n >= s.workers || core.tools().is_none() {
            None
        } else {
            claim(&core).unwrap_or_else(|e| {
                tracing::error!("queue: {e:#}");
                None
            })
        };
        let Some(job) = job else {
            core.wait_for_work(&mut seen);
            continue;
        };
        core.clip_changed(job.clip_id);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match job.kind.as_str() {
            "index" => index(&core, job.clip_id),
            "highlight" => highlight(&core, job.clip_id),
            _ => analyse(&core, job.clip_id, &mut reader),
        }))
        .unwrap_or_else(|_| Err(anyhow::anyhow!("internal error while processing this clip")));
        finish(&core, &job, result);
    }
}

/// Library work gives way to everything else: processor, disk and memory.
pub(crate) fn background() {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
    media::background_thread();
    // SAFETY: only changes how this thread is scheduled.
    if let Err(e) = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) } {
        tracing::debug!("background priority: {e}");
    }
}

fn claim(core: &Core) -> Result<Option<Job>> {
    // A game, or anything filling the screen, needs the processor, graphics card and disk more than the library does.
    // Thumbnails wait too: the clip is safe on disk and is sorted the moment you stop playing. Unless you'd rather not wait,
    // and except for a clip you've just saved, which `index_now` reads straight away.
    if crate::recorder::library_should_wait(core) {
        return Ok(None);
    }
    let ai = core.model_ready();
    let conn = core.db.lock();
    // Thumbnails first: the library should look complete before AI work starts.
    let job = conn
        .query_row(
            "UPDATE jobs SET status='running', attempts=attempts+1, started_at=?1, error=NULL WHERE id=(
               SELECT j.id FROM jobs j JOIN clips c ON c.id=j.clip_id
               WHERE j.status='queued' AND c.missing=0 AND (j.kind<>'classify' OR ?2)
               ORDER BY CASE j.kind WHEN 'index' THEN 0 WHEN 'classify' THEN 1 ELSE 2 END, c.mtime DESC LIMIT 1)
             RETURNING id,clip_id,kind",
            params![now_ms(), ai],
            |r| Ok(Job { id: r.get(0)?, clip_id: r.get(1)?, kind: r.get(2)?, path: String::new() }),
        )
        .optional()?;
    job.map(|mut j| {
        j.path = conn.query_row("SELECT path FROM clips WHERE id=?1", [j.clip_id], |r| r.get(0))?;
        Ok(j)
    })
    .transpose()
}

/// Reads a clip you've just saved straight away, on this thread, rather than when its turn comes or your game ends.
pub fn index_now(core: &Core, id: i64) {
    let job = {
        let conn = core.db.lock();
        conn.query_row(
            "UPDATE jobs SET status='running', attempts=attempts+1, started_at=?1, error=NULL
             WHERE clip_id=?2 AND kind='index' AND status='queued' RETURNING id",
            params![now_ms(), id],
            |r| r.get(0),
        )
        .and_then(|job| Ok(Job { id: job, clip_id: id, kind: "index".into(), path: conn.query_row("SELECT path FROM clips WHERE id=?1", [id], |r| r.get(0))? }))
    };
    let Ok(job) = job else { return }; // a worker got there first
    core.clip_changed(id);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| index(core, id))).unwrap_or_else(|_| Err(anyhow::anyhow!("internal error while processing this clip")));
    finish(core, &job, result);
}

fn finish(core: &Core, job: &Job, result: Result<()>) {
    let model_ready = core.model_ready();
    let conn = core.db.lock();
    let done = match result {
        // 'running' guard: a rescan may have re-queued the job because the file changed meanwhile.
        Ok(()) => conn.execute("UPDATE jobs SET status='done',finished_at=?2 WHERE id=?1 AND status='running'", params![job.id, now_ms()]),
        // The model vanished or failed to load: that is not the clip's fault, so keep it pending.
        Err(_) if job.kind == "classify" && !model_ready => {
            conn.execute("UPDATE jobs SET status='queued',attempts=0 WHERE id=?1", [job.id])
        }
        Err(e) => {
            let path = db::clip_path(&conn, job.clip_id).unwrap_or_default();
            // Renamed while it was being read: the old name has gone, so try again under the new one.
            if path.to_string_lossy() != job.path && path.exists() {
                tracing::info!("{} was renamed while {} ran, so it runs again", path.display(), job.kind);
                let _ = conn.execute("UPDATE jobs SET status='queued',attempts=0 WHERE id=?1 AND status='running'", [job.id]);
                drop(conn);
                core.notify_workers();
                return;
            }
            if !path.exists() {
                tracing::info!("{} disappeared before it was processed", path.display());
                let _ = conn.execute("UPDATE clips SET missing=1 WHERE id=?1", [job.clip_id]);
                let _ = conn.execute("UPDATE jobs SET status='queued',attempts=0 WHERE id=?1", [job.id]);
                core.library_changed();
                return;
            }
            tracing::warn!("{} failed for {}: {e:#}", job.kind, path.display());
            conn.execute(
                "UPDATE jobs SET status='failed',error=?2,finished_at=?3 WHERE id=?1 AND status='running'",
                params![job.id, format!("{e:#}"), now_ms()],
            )
        }
    };
    if let Err(e) = done {
        tracing::error!("queue: {e}");
    }
    core.clip_changed(job.clip_id);
}

// ---------------------------------------------------------------- indexing

fn index(core: &Core, id: i64) -> Result<()> {
    let tools = core.tools().context("FFmpeg is not available")?;
    let s = core.settings();
    let (path, size, mtime, old_key): (String, i64, i64, Option<String>) = core.db.lock().query_row(
        "SELECT path,size,mtime,cache_key FROM clips WHERE id=?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let src = PathBuf::from(&path);
    let started = std::time::Instant::now();
    let p = media::probe(&tools, &src)?;
    let probed = started.elapsed();
    let digest = Sha256::digest(format!("{}|{size}|{mtime}", path.to_lowercase()));
    let key = format!("{}-{}", digest.iter().take(10).map(|b| format!("{b:02x}")).collect::<String>(), s.thumb_width);
    media::make_thumbs(&tools, &src, &core.cache, &key, p.duration, s.thumb_width)?;
    tracing::debug!("indexed {} (probe {probed:?}, total {:?})", src.display(), started.elapsed());

    let recorded = p.recorded_at.or_else(|| date_in_name(&src)).unwrap_or(mtime);
    let conn = core.db.lock();
    conn.execute(
        "INSERT OR REPLACE INTO clip_metadata(clip_id,duration,width,height,fps,video_codec,audio_codec,audio_tracks,bitrate,container,source_title,recorder,recorded_at)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
        params![
            id, p.duration, p.width, p.height, p.fps, p.video_codec, p.audio_codec, p.audio_tracks, p.bitrate, p.container,
            p.source_title, p.recorder, recorded
        ],
    )?;
    conn.execute("UPDATE clips SET cache_key=?2 WHERE id=?1", params![id, key])?;
    if let Some(old) = old_key.filter(|k| *k != key) {
        let _ = std::fs::remove_file(media::thumb_path(&core.cache, &old));
        let _ = std::fs::remove_file(media::strip_path(&core.cache, &old));
        let _ = std::fs::remove_file(media::exact_strip_path(&core.cache, &old));
    }
    if s.auto_categorise {
        let analysed: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM frame_embeddings WHERE clip_id=?1 AND model=?2)",
            params![id, MODEL_ID],
            |r| r.get(0),
        )?;
        if !analysed {
            db::enqueue(&conn, id, "classify")?;
            drop(conn);
            core.notify_workers();
        }
    }
    Ok(())
}

/// `Game 2026-12-05 03-05-42.mp4` style names, in local time.
fn date_in_name(path: &Path) -> Option<i64> {
    use chrono::{Datelike, TimeZone};
    let name = path.file_stem()?.to_string_lossy().into_owned();
    (0..name.len().saturating_sub(18)).find_map(|i| {
        let part: String = name.get(i..i + 19)?.chars().map(|c| if c.is_ascii_digit() { c } else { '-' }).collect();
        // Starting one character early, " 2026-…" would read as the year -2026.
        if !part.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        let t = chrono::NaiveDateTime::parse_from_str(&part, "%Y-%m-%d-%H-%M-%S").ok().filter(|t| (1990..=2100).contains(&t.year()))?;
        Some(chrono::Local.from_local_datetime(&t).earliest()?.timestamp_millis())
    })
}

// ---------------------------------------------------------------- AI

/// Samples real frames, runs the vision model and OCR on them, stores what was seen, then scores it.
fn analyse(core: &Core, id: i64, reader: &mut Option<ocr::Ocr>) -> Result<()> {
    let tools = core.tools().context("FFmpeg is not available")?;
    let (path, duration): (String, f64) = core.db.lock().query_row(
        "SELECT c.path,m.duration FROM clips c JOIN clip_metadata m ON m.clip_id=c.id WHERE c.id=?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let frames = media::ai_frames(&tools, Path::new(&path), &core.cache, duration, AI_FRAMES)?;

    if reader.is_none() {
        match ocr::Ocr::new() {
            Ok(r) => *reader = Some(r),
            Err(e) => *lock(&core.ocr_error) = Some(format!("{e:#}")),
        }
    }
    let mut text = String::new();
    let mut vectors = Vec::with_capacity(frames.len());
    for (at, img) in &frames {
        if let Some(r) = reader.as_ref() {
            match r.read(img) {
                Ok(t) => {
                    text.push_str(&t);
                    text.push('\n');
                }
                Err(e) => tracing::warn!("text recognition failed on one frame: {e:#}"),
            }
        }
        let pixels = clip::preprocess(img);
        vectors.push((*at, core.with_clip(|c| c.embed_image(pixels))?));
    }
    drop(frames);
    {
        let mut conn = core.db.lock();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM frame_embeddings WHERE clip_id=?1", [id])?;
        for (i, (at, v)) in vectors.iter().enumerate() {
            tx.execute(
                "INSERT INTO frame_embeddings(clip_id,model,frame,at,vector) VALUES(?1,?2,?3,?4,?5)",
                params![id, MODEL_ID, i as i64, at, clip::to_blob(v)],
            )?;
        }
        tx.execute("INSERT OR REPLACE INTO ocr_text(clip_id,text,engine) VALUES(?1,?2,?3)", params![id, text, ocr::ENGINE])?;
        tx.commit()?;
    }
    *lock(&core.vectors) = None;
    let models = game_models(core)?;
    let s = core.settings();
    score(&core.db.lock(), &models, &s, id)?;
    enqueue_highlights(core)
}

// ---------------------------------------------------------------- highlights

/// Queues every clip of a supported game that the current detector has not looked at.
/// Cheap enough to call whenever clips may have changed game.
pub fn enqueue_highlights(core: &Core) -> Result<()> {
    if !core.settings().find_highlights {
        return Ok(());
    }
    let added = core.db.lock().execute(
        "INSERT INTO jobs(clip_id,kind,status,attempts,created_at)
         SELECT c.id,'highlight','queued',0,?1 FROM clips c JOIN games g ON g.id=c.game_id JOIN clip_metadata m ON m.clip_id=c.id
         LEFT JOIN highlights h ON h.clip_id=c.id AND h.detector=?3 AND h.game_id=c.game_id
         LEFT JOIN jobs j ON j.clip_id=c.id AND j.kind='highlight'
         WHERE g.slug=?2 AND c.missing=0 AND h.clip_id IS NULL AND (j.id IS NULL OR j.status='done')
         ON CONFLICT(clip_id,kind) DO UPDATE SET status='queued',attempts=0,error=NULL,created_at=excluded.created_at,finished_at=NULL",
        params![now_ms(), highlights::GAME, highlights::DETECTOR],
    )?;
    if added > 0 {
        core.queue_changed();
        core.notify_workers();
    }
    Ok(())
}

fn highlight(core: &Core, id: i64) -> Result<()> {
    let tools = core.tools().context("FFmpeg is not available")?;
    let (path, game, slug, w, h, duration): (String, Option<i64>, Option<String>, i64, i64, f64) = core.db.lock().query_row(
        "SELECT c.path,c.game_id,g.slug,m.width,m.height,m.duration FROM clips c JOIN clip_metadata m ON m.clip_id=c.id
         LEFT JOIN games g ON g.id=c.game_id WHERE c.id=?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
    )?;
    if slug.as_deref() != Some(highlights::GAME) {
        return Ok(()); // it was moved to another game while waiting
    }
    let started = std::time::Instant::now();
    let found = highlights::find(&tools, Path::new(&path), w, h, duration)?;
    tracing::debug!("{} kills, best {} in {path} ({:?})", found.kills.len(), found.best, started.elapsed());
    core.db.lock().execute(
        "INSERT OR REPLACE INTO highlights(clip_id,game_id,detector,best,moments,found_at) VALUES(?1,?2,?3,?4,?5,?6)",
        params![id, game, highlights::DETECTOR, found.best, serde_json::to_string(&found.kills)?, now_ms()],
    )?;
    Ok(())
}

/// Game categories with their prompt embeddings and your corrections, cached until either changes.
/// The cache lock is held while building so an invalidation cannot be overwritten by stale data.
pub fn game_models(core: &Core) -> Result<Arc<Vec<classify::GameModel>>> {
    let mut cache = lock(&core.games);
    if let Some(m) = cache.as_ref() {
        return Ok(m.clone());
    }
    let list = games::all(&core.db.lock())?;
    let mut out = Vec::new();
    for g in list.into_iter().filter(|g| g.enabled || g.slug == games::OTHER) {
        let mut prompts = Vec::new();
        for p in &g.prompts {
            let stored: Option<Vec<u8>> = core
                .db
                .lock()
                .query_row("SELECT vector FROM text_embeddings WHERE model=?1 AND prompt=?2", [MODEL_ID, p], |r| r.get(0))
                .optional()?;
            if let Some(b) = stored {
                prompts.push(clip::from_blob(&b));
                continue;
            }
            let v = core.with_clip(|c| c.embed_text(p))?;
            core.db.lock().execute(
                "INSERT OR REPLACE INTO text_embeddings(model,prompt,vector) VALUES(?1,?2,?3)",
                params![MODEL_ID, p, clip::to_blob(&v)],
            )?;
            prompts.push(v);
        }
        let conn = core.db.lock();
        let corrected: Vec<(i64, Option<String>)> = conn
            .prepare(
                "SELECT x.clip_id, CASE WHEN m.recorder IS NOT NULL THEN m.source_title END
                 FROM corrections x LEFT JOIN clip_metadata m ON m.clip_id=x.clip_id
                 WHERE x.game_id=?1 ORDER BY x.created_at DESC LIMIT ?2",
            )?
            .query_map([g.id, MAX_EXEMPLARS], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut exemplars = Vec::new();
        for (id, title) in corrected {
            let frames = frames_of(&conn, id)?;
            if !frames.is_empty() {
                exemplars.push(classify::Exemplar::new(id, classify::mean_vector(&frames), title.as_deref()));
            }
        }
        drop(conn);
        out.push(classify::build_model(g, prompts, exemplars));
    }
    let out = Arc::new(out);
    *cache = Some(out.clone());
    Ok(out)
}

fn frames_of(conn: &Connection, id: i64) -> Result<Vec<Vec<f32>>> {
    let mut st = conn.prepare_cached("SELECT vector FROM frame_embeddings WHERE clip_id=?1 AND model=?2 ORDER BY frame")?;
    let rows = st.query_map(params![id, MODEL_ID], |r| r.get::<_, Vec<u8>>(0))?;
    Ok(rows.map(|b| b.map(|b| clip::from_blob(&b))).collect::<rusqlite::Result<_>>()?)
}

struct Scored {
    path: String,
    title: Option<String>,
    recorder: Option<String>,
    ocr: Option<String>,
    manual: bool,
    game: Option<i64>,
    confidence: Option<f64>,
    review: bool,
}

/// Scores one analysed clip and records the result. Returns whether its category changed.
fn score(conn: &Connection, models: &[classify::GameModel], s: &Settings, id: i64) -> Result<bool> {
    let frames = frames_of(conn, id)?;
    let old = conn.query_row(
        "SELECT c.path,m.source_title,m.recorder,o.text,COALESCE(c.game_source='manual',0),c.game_id,c.confidence,c.needs_review
         FROM clips c LEFT JOIN clip_metadata m ON m.clip_id=c.id LEFT JOIN ocr_text o ON o.clip_id=c.id WHERE c.id=?1",
        [id],
        |r| {
            Ok(Scored {
                path: r.get(0)?,
                title: r.get(1)?,
                recorder: r.get(2)?,
                ocr: r.get(3)?,
                manual: r.get(4)?,
                game: r.get(5)?,
                confidence: r.get(6)?,
                review: r.get(7)?,
            })
        },
    )?;
    let obs = classify::Observation {
        clip_id: id,
        frames: &frames,
        ocr: old.ocr.as_deref().unwrap_or(""),
        path: Path::new(&old.path),
        source_title: old.title.as_deref(),
        title_is_window: old.recorder.is_some(),
    };
    let Some(p) = classify::classify(models, &obs) else { return Ok(false) };
    let top: Vec<_> = p.evidence.iter().take(4).collect();
    // Keep a short history per clip rather than one row per re-score forever.
    conn.execute(
        "DELETE FROM classifications WHERE clip_id=?1 AND id NOT IN (SELECT id FROM classifications WHERE clip_id=?1 ORDER BY id DESC LIMIT 4)",
        [id],
    )?;
    conn.execute(
        "INSERT INTO classifications(clip_id,game_id,confidence,model,evidence,created_at) VALUES(?1,?2,?3,?4,?5,?6)",
        params![id, p.game_id, p.confidence, MODEL_ID, serde_json::to_string(&top)?, now_ms()],
    )?;
    if old.manual {
        return Ok(false); // your decision always wins; the prediction is kept for reference only
    }
    let pct = (p.confidence * 100.0).floor();
    let (game, review) = if pct >= s.auto_threshold as f32 {
        (Some(p.game_id), false)
    } else if pct >= s.review_threshold as f32 {
        (Some(p.game_id), true)
    } else {
        (None, false)
    };
    conn.execute(
        "UPDATE clips SET game_id=?2,game_source='ai',confidence=?3,needs_review=?4 WHERE id=?1",
        params![id, game, p.confidence, review],
    )?;
    Ok(old.game != game || old.review != review || old.confidence.is_none_or(|c| (c - p.confidence as f64).abs() > 0.005))
}

/// Re-scores every AI-categorised clip from stored frames and text. Called when corrections, categories
/// or thresholds change; no video is decoded again. Calls made while one is running are merged.
pub fn rescore_in_background(core: &Arc<Core>) {
    {
        let mut r = lock(&core.rescore);
        if r.0 {
            r.1 = true;
            return;
        }
        r.0 = true;
    }
    let core = core.clone();
    std::thread::spawn(move || loop {
        *lock(&core.games) = None;
        if let Err(e) = rescore(&core).and_then(|_| enqueue_highlights(&core)) {
            tracing::warn!("re-scoring skipped: {e:#}");
        }
        let mut r = lock(&core.rescore);
        if !std::mem::take(&mut r.1) {
            r.0 = false;
            break;
        }
    });
}

fn rescore(core: &Core) -> Result<()> {
    let ids: Vec<i64> = core
        .db
        .lock()
        .prepare(
            "SELECT c.id FROM clips c WHERE COALESCE(c.game_source,'ai')='ai'
             AND EXISTS(SELECT 1 FROM frame_embeddings e WHERE e.clip_id=c.id AND e.model=?1)",
        )?
        .query_map([MODEL_ID], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if ids.is_empty() {
        return Ok(());
    }
    let models = game_models(core)?;
    let s = core.settings();
    let mut changed = 0;
    for chunk in ids.chunks(50) {
        let mut conn = core.db.lock(); // released between chunks so the interface stays responsive
        let tx = conn.transaction()?;
        for id in chunk {
            if score(&tx, &models, &s, *id)? {
                core.clip_changed(*id);
                changed += 1;
            }
        }
        tx.commit()?;
    }
    tracing::info!("re-scored {} clips, {changed} changed", ids.len());
    Ok(())
}

pub fn all_vectors(core: &Core) -> Result<Arc<Vectors>> {
    let mut cache = lock(&core.vectors);
    if let Some(v) = cache.as_ref() {
        return Ok(v.clone());
    }
    let conn = core.db.lock();
    let mut st = conn.prepare(
        "SELECT e.clip_id,e.at,e.vector FROM frame_embeddings e JOIN clips c ON c.id=e.clip_id
         WHERE e.model=?1 AND c.missing=0 ORDER BY e.clip_id,e.frame",
    )?;
    let mut out: Vectors = Vec::new();
    let mut rows = st.query([MODEL_ID])?;
    while let Some(r) = rows.next()? {
        let (id, at, v) = (r.get(0)?, r.get(1)?, clip::from_blob(&r.get::<_, Vec<u8>>(2)?));
        match out.last_mut() {
            Some((last, f)) if *last == id => f.push((at, v)),
            _ => out.push((id, vec![(at, v)])),
        }
    }
    let out = Arc::new(out);
    *cache = Some(out.clone());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_dates_from_recorder_filenames() {
        assert!(date_in_name(Path::new("VALORANT   2026-04-05 17-45-54 compressed.mp4")).is_some());
        use chrono::TimeZone;
        let when = chrono::Local.with_ymd_and_hms(2026, 12, 12, 1, 0, 0).unwrap().timestamp_millis();
        assert_eq!(date_in_name(Path::new("VALORANT 2026-12-12 01-00-00 compressed.mp4")), Some(when));
        assert_eq!(date_in_name(Path::new("Game 0001-01-01 00-00-00.mp4")), None);
        assert!(date_in_name(Path::new("5k ace split.mp4")).is_none());
        assert!(date_in_name(Path::new("日本語クリップのとても長い名前です.mp4")).is_none());
    }
}

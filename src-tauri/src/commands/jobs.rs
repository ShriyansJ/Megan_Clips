//! The background queue.
use super::*;

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    queued: i64,
    running: i64,
    done: i64,
    failed: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueInfo {
    discovered: i64,
    index: Counts,
    classify: Counts,
    highlight: Counts,
    categorised: i64,
    needs_review: i64,
    unsorted: i64,
    per_minute: i64,
}

#[tauri::command(async)]
pub fn queue_info(core: Ctx) -> Reply<QueueInfo> {
    let conn = core.db.lock();
    let counts = |kind: &str| -> rusqlite::Result<Counts> {
        conn.prepare_cached(
            "SELECT COALESCE(SUM(j.status='queued'),0),COALESCE(SUM(j.status='running'),0),COALESCE(SUM(j.status='done'),0),COALESCE(SUM(j.status='failed'),0)
             FROM jobs j JOIN clips c ON c.id=j.clip_id WHERE c.missing=0 AND j.kind=?1",
        )?
        .query_row([kind], |r| Ok(Counts { queued: r.get(0)?, running: r.get(1)?, done: r.get(2)?, failed: r.get(3)? }))
    };
    let (discovered, categorised, needs_review, unsorted) = conn.query_row(
        "SELECT COUNT(*),COALESCE(SUM(game_id IS NOT NULL AND needs_review=0),0),COALESCE(SUM(needs_review),0),
                COALESCE(SUM(game_id IS NULL AND game_source IS NOT NULL),0) FROM clips WHERE missing=0",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    Ok(QueueInfo {
        discovered,
        index: counts("index")?,
        classify: counts("classify")?,
        highlight: counts("highlight")?,
        categorised,
        needs_review,
        unsorted,
        per_minute: conn.query_row("SELECT COUNT(*) FROM jobs WHERE status='done' AND finished_at>?1", [now_ms() - 60_000], |r| r.get(0))?,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    id: i64,
    clip_id: i64,
    name: String,
    kind: String,
    status: String,
    attempts: i64,
    error: Option<String>,
    at: Option<i64>,
}

#[tauri::command(async)]
pub fn queue_items(core: Ctx, kind: Option<String>, status: Option<String>) -> Reply<Vec<QueueItem>> {
    let conn = core.db.lock();
    let mut st = conn.prepare_cached(
        "SELECT j.id,j.clip_id,c.name,j.kind,j.status,j.attempts,j.error,COALESCE(j.finished_at,j.started_at,j.created_at)
         FROM jobs j JOIN clips c ON c.id=j.clip_id
         WHERE c.missing=0 AND (?1 IS NULL OR j.kind=?1) AND (?2 IS NULL OR j.status=?2)
         ORDER BY CASE j.status WHEN 'running' THEN 0 WHEN 'failed' THEN 1 WHEN 'queued' THEN 2 ELSE 3 END,
                  CASE WHEN j.status='queued' THEN -c.mtime ELSE -COALESCE(j.finished_at,0) END LIMIT 200",
    )?;
    let rows = st
        .query_map(params![kind, status], |r| {
            Ok(QueueItem {
                id: r.get(0)?,
                clip_id: r.get(1)?,
                name: r.get(2)?,
                kind: r.get(3)?,
                status: r.get(4)?,
                attempts: r.get(5)?,
                error: r.get(6)?,
                at: r.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

#[tauri::command(async)]
pub fn retry_jobs(core: Ctx, ids: Option<Vec<i64>>) -> Reply {
    {
        let conn = core.db.lock();
        let sql = "UPDATE jobs SET status='queued',attempts=0,error=NULL WHERE status='failed'";
        match ids {
            None => {
                conn.execute(sql, [])?;
            }
            Some(ids) => {
                for id in ids {
                    conn.execute(&format!("{sql} AND id=?1"), [id])?;
                }
            }
        }
    }
    core.library_changed();
    core.notify_workers();
    Ok(())
}

//! One clip or many: details, games, favourites, tags and playback.
use super::*;

#[tauri::command(async)]
pub fn list_clips(core: Ctx, ids: Option<Vec<i64>>) -> Reply<Vec<Clip>> {
    Ok(db::clips(&core.db.lock(), ids.as_deref())?)
}

/// Which clip the viewer has open, if any, so its file isn't replaced while it plays.
#[tauri::command(async)]
pub fn watching(core: Ctx, id: Option<i64>) {
    core.watching.store(id.unwrap_or(0), Ordering::Relaxed);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipDetail {
    video_codec: Option<String>,
    audio_codec: Option<String>,
    audio_tracks: Option<i64>,
    bitrate: Option<i64>,
    container: Option<String>,
    strip: Option<PathBuf>,
    /// False while only the quick keyframe strip exists; the interface then asks for `refine_strip`.
    strip_exact: bool,
    strip_times: Vec<f64>,
    proxy: Option<PathBuf>,
    prediction: Option<serde_json::Value>,
    collections: Vec<i64>,
    index_error: Option<String>,
    ai_error: Option<String>,
}

fn proxy_path(core: &Core, key: &str) -> PathBuf {
    core.cache.join("proxies").join(format!("{key}.mp4"))
}

#[tauri::command(async)]
pub fn clip_detail(core: Ctx, id: i64) -> Reply<ClipDetail> {
    let conn = core.db.lock();
    let key: Option<String> =
        conn.query_row("SELECT cache_key FROM clips WHERE id=?1", [id], |r| r.get(0)).optional()?.context("that clip is no longer in the library")?;
    let mut d = ClipDetail {
        video_codec: None,
        audio_codec: None,
        audio_tracks: None,
        bitrate: None,
        container: None,
        strip: key
            .as_deref()
            .and_then(|k| [media::exact_strip_path(&core.cache, k), media::strip_path(&core.cache, k)].into_iter().find(|p| p.is_file())),
        strip_exact: key.as_deref().is_some_and(|k| media::exact_strip_path(&core.cache, k).is_file()),
        strip_times: vec![],
        proxy: key.as_deref().map(|k| proxy_path(&core, k)).filter(|p| p.is_file()),
        prediction: None,
        collections: vec![],
        index_error: None,
        ai_error: None,
    };
    conn.query_row(
        "SELECT video_codec,audio_codec,audio_tracks,bitrate,container,duration FROM clip_metadata WHERE clip_id=?1",
        [id],
        |r| {
            d.video_codec = r.get(0)?;
            d.audio_codec = r.get(1)?;
            d.audio_tracks = r.get(2)?;
            d.bitrate = r.get(3)?;
            d.container = r.get(4)?;
            d.strip_times = media::sample_times(r.get(5)?, media::STRIP_FRAMES);
            Ok(())
        },
    )
    .optional()?;
    d.prediction = conn
        .query_row(
            "SELECT game_id,confidence,evidence,created_at FROM classifications WHERE clip_id=?1 ORDER BY id DESC LIMIT 1",
            [id],
            |r| {
                Ok(serde_json::json!({
                    "gameId": r.get::<_, Option<i64>>(0)?,
                    "confidence": r.get::<_, f64>(1)?,
                    "evidence": serde_json::from_str::<serde_json::Value>(&r.get::<_, String>(2)?).unwrap_or_default(),
                    "at": r.get::<_, i64>(3)?,
                }))
            },
        )
        .optional()?;
    d.collections = conn
        .prepare("SELECT collection_id FROM collection_clips WHERE clip_id=?1")?
        .query_map([id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let error = |kind: &str| {
        conn.query_row("SELECT error FROM jobs WHERE clip_id=?1 AND kind=?2 AND status='failed'", params![id, kind], |r| r.get(0)).optional()
    };
    d.index_error = error("index")?.flatten();
    d.ai_error = error("classify")?.flatten();
    Ok(d)
}

/// Assigns clips by hand. `None` files them under Unsorted.
#[tauri::command(async)]
pub fn set_game(core: Ctx, ids: Vec<i64>, game_id: Option<i64>) -> Reply {
    assign(&core, &ids, game_id)?;
    Ok(())
}

pub(super) fn assign(core: &Arc<Core>, ids: &[i64], game_id: Option<i64>) -> anyhow::Result<()> {
    {
        let mut conn = core.db.lock();
        let tx = conn.transaction()?;
        for id in ids {
            tx.execute("UPDATE clips SET game_id=?2,game_source='manual',confidence=NULL,needs_review=0 WHERE id=?1", params![id, game_id])?;
            match game_id {
                Some(g) => tx.execute(
                    "INSERT OR REPLACE INTO corrections(clip_id,predicted_game_id,game_id,created_at)
                     VALUES(?1,(SELECT game_id FROM classifications WHERE clip_id=?1 ORDER BY id DESC LIMIT 1),?2,?3)",
                    params![id, g, now_ms()],
                )?,
                None => tx.execute("DELETE FROM corrections WHERE clip_id=?1", [id])?,
            };
        }
        tx.commit()?;
    }
    ids.iter().for_each(|id| core.clip_changed(*id));
    queue::rescore_in_background(core);
    Ok(())
}

/// Accepts the AI's answer for flagged clips, which also teaches it that these examples are right.
#[tauri::command(async)]
pub fn confirm_games(core: Ctx, ids: Vec<i64>) -> Reply {
    let pairs: Vec<(i64, i64)> = {
        let conn = core.db.lock();
        let mut st = conn.prepare("SELECT game_id FROM clips WHERE id=?1 AND game_id IS NOT NULL")?;
        ids.iter().filter_map(|id| st.query_row([id], |r| r.get(0)).ok().map(|g| (*id, g))).collect()
    };
    for (id, game) in pairs {
        assign(&core, &[id], Some(game))?;
    }
    Ok(())
}

/// Hands clips back to the AI: drops any manual choice and analyses the video again.
#[tauri::command(async)]
pub fn reanalyse(core: Ctx, ids: Vec<i64>) -> Reply {
    {
        let mut conn = core.db.lock();
        let tx = conn.transaction()?;
        for id in &ids {
            tx.execute("DELETE FROM corrections WHERE clip_id=?1", [id])?;
            tx.execute("UPDATE clips SET game_id=NULL,game_source=NULL,confidence=NULL,needs_review=0 WHERE id=?1", [id])?;
            db::enqueue(&tx, *id, "classify")?;
        }
        tx.commit()?;
    }
    *lock(&core.games) = None;
    ids.iter().for_each(|id| core.clip_changed(*id));
    core.notify_workers();
    Ok(())
}

#[tauri::command(async)]
pub fn set_favourite(core: Ctx, ids: Vec<i64>, on: bool) -> Reply {
    let mut conn = core.db.lock();
    let tx = conn.transaction()?;
    for id in &ids {
        if on {
            tx.execute("INSERT OR IGNORE INTO favourites(clip_id,created_at) VALUES(?1,?2)", params![id, now_ms()])?;
        } else {
            tx.execute("DELETE FROM favourites WHERE clip_id=?1", [id])?;
        }
    }
    tx.commit()?;
    ids.iter().for_each(|id| core.clip_changed(*id));
    Ok(())
}

#[tauri::command(async)]
pub fn add_tag(core: Ctx, ids: Vec<i64>, name: String) -> Reply {
    let name: String = name.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(40).collect();
    if name.is_empty() {
        bail_reply("a tag needs a name")?;
    }
    let mut conn = core.db.lock();
    let tx = conn.transaction()?;
    tx.execute("INSERT OR IGNORE INTO tags(name) VALUES(?1)", [&name])?;
    for id in &ids {
        tx.execute("INSERT OR IGNORE INTO clip_tags(clip_id,tag_id) SELECT ?1,id FROM tags WHERE name=?2", params![id, name])?;
    }
    tx.commit()?;
    ids.iter().for_each(|id| core.clip_changed(*id));
    Ok(())
}

#[tauri::command(async)]
pub fn remove_tag(core: Ctx, ids: Vec<i64>, name: String) -> Reply {
    let mut conn = core.db.lock();
    let tx = conn.transaction()?;
    for id in &ids {
        tx.execute("DELETE FROM clip_tags WHERE clip_id=?1 AND tag_id=(SELECT id FROM tags WHERE name=?2)", params![id, name])?;
    }
    tx.execute("DELETE FROM tags WHERE id NOT IN (SELECT tag_id FROM clip_tags)", [])?;
    tx.commit()?;
    ids.iter().for_each(|id| core.clip_changed(*id));
    Ok(())
}

#[tauri::command(async)]
pub fn reveal_clip(core: Ctx, id: i64) -> Reply {
    let path = db::clip_path(&core.db.lock(), id)?;
    core.app.opener().reveal_item_in_dir(path)?;
    Ok(())
}

#[tauri::command(async)]
pub fn open_clip_externally(core: Ctx, id: i64) -> Reply {
    let path = db::clip_path(&core.db.lock(), id)?;
    core.app.opener().open_path(path.to_string_lossy(), None::<&str>)?;
    Ok(())
}

#[tauri::command(async)]
pub fn open_data_folder(core: Ctx) -> Reply {
    core.app.opener().open_path(core.data.to_string_lossy(), None::<&str>)?;
    Ok(())
}

#[tauri::command(async)]
pub fn refine_strip(core: Ctx, id: i64) -> Reply<PathBuf> {
    let (path, key, duration): (String, String, f64) = core.db.lock().query_row(
        "SELECT c.path,c.cache_key,m.duration FROM clips c JOIN clip_metadata m ON m.clip_id=c.id WHERE c.id=?1 AND c.cache_key IS NOT NULL",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    Ok(media::refine_strip(&core.tools().context("FFmpeg is not available")?, Path::new(&path), &core.cache, &key, duration)?)
}

/// Makes a playable copy in the cache for formats the built-in player cannot decode.
#[tauri::command(async)]
pub fn make_playable(core: Ctx, id: i64) -> Reply<PathBuf> {
    let (path, key, duration): (String, String, f64) = core.db.lock().query_row(
        "SELECT c.path,c.cache_key,m.duration FROM clips c JOIN clip_metadata m ON m.clip_id=c.id WHERE c.id=?1 AND c.cache_key IS NOT NULL",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    ).context("this clip has not been indexed yet")?;
    let dest = proxy_path(&core, &key);
    if !dest.is_file() {
        if !Path::new(&path).is_file() {
            return Err(anyhow::anyhow!("The file is not at {path} any more. It may have been moved, or its drive is disconnected.").into());
        }
        let tools = core.tools().context("FFmpeg is not available")?;
        media::make_proxy(&tools, Path::new(&path), &dest, duration, |p| {
            let _ = core.app.emit("proxy", (id, p));
        })?;
    }
    Ok(dest)
}

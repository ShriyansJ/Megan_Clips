//! Collections of clips.
use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    id: i64,
    name: String,
    created_at: i64,
    clips: Vec<i64>,
}

#[tauri::command(async)]
pub fn list_collections(core: Ctx) -> Reply<Vec<Collection>> {
    let conn = core.db.lock();
    let mut members = conn.prepare("SELECT clip_id FROM collection_clips WHERE collection_id=?1 ORDER BY added_at DESC")?;
    let mut list = conn
        .prepare("SELECT id,name,created_at FROM collections ORDER BY name COLLATE NOCASE")?
        .query_map([], |r| Ok(Collection { id: r.get(0)?, name: r.get(1)?, created_at: r.get(2)?, clips: vec![] }))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for c in &mut list {
        c.clips = members.query_map([c.id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    }
    Ok(list)
}

#[tauri::command(async)]
pub fn save_collection(core: Ctx, id: Option<i64>, name: String) -> Reply<i64> {
    let name = name.trim().to_string();
    if name.is_empty() {
        bail_reply("a collection needs a name")?;
    }
    let conn = core.db.lock();
    let taken: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM collections WHERE name=?1 AND id IS NOT ?2)",
        params![name, id],
        |r| r.get(0),
    )?;
    if taken {
        bail_reply("there is already a collection with that name")?;
    }
    Ok(match id {
        Some(id) => {
            conn.execute("UPDATE collections SET name=?2 WHERE id=?1", params![id, name])?;
            id
        }
        None => {
            conn.execute("INSERT INTO collections(name,created_at) VALUES(?1,?2)", params![name, now_ms()])?;
            conn.last_insert_rowid()
        }
    })
}

#[tauri::command(async)]
pub fn delete_collection(core: Ctx, id: i64) -> Reply {
    core.db.lock().execute("DELETE FROM collections WHERE id=?1", [id])?;
    Ok(())
}

#[tauri::command(async)]
pub fn set_in_collection(core: Ctx, id: i64, clip_ids: Vec<i64>, on: bool) -> Reply {
    let mut conn = core.db.lock();
    let tx = conn.transaction()?;
    for c in clip_ids {
        if on {
            tx.execute("INSERT OR IGNORE INTO collection_clips(collection_id,clip_id,added_at) VALUES(?1,?2,?3)", params![id, c, now_ms()])?;
        } else {
            tx.execute("DELETE FROM collection_clips WHERE collection_id=?1 AND clip_id=?2", params![id, c])?;
        }
    }
    tx.commit()?;
    Ok(())
}

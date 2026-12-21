//! Clip showdown: remembering which of two clips you picked. The interface works out the ranking.
use super::*;
use rusqlite::Connection;

#[derive(Serialize, Debug, PartialEq)]
pub struct Pick {
    id: i64,
    winner: i64,
    loser: i64,
}

fn list(conn: &Connection) -> rusqlite::Result<Vec<Pick>> {
    conn.prepare("SELECT id,winner,loser FROM showdown_picks ORDER BY id")?
        .query_map([], |r| Ok(Pick { id: r.get(0)?, winner: r.get(1)?, loser: r.get(2)? }))?
        .collect()
}

fn add(conn: &Connection, winner: i64, loser: i64) -> rusqlite::Result<i64> {
    conn.execute("INSERT INTO showdown_picks(winner,loser,at) VALUES(?1,?2,?3)", params![winner, loser, now_ms()])?;
    Ok(conn.last_insert_rowid())
}

#[tauri::command(async)]
pub fn showdown_picks(core: Ctx) -> Reply<Vec<Pick>> {
    Ok(list(&core.db.lock())?)
}

#[tauri::command(async)]
pub fn add_showdown_pick(core: Ctx, winner: i64, loser: i64) -> Reply<i64> {
    Ok(add(&core.db.lock(), winner, loser).context("that pick couldn't be saved")?)
}

#[tauri::command(async)]
pub fn undo_showdown_pick(core: Ctx, id: i64) -> Reply {
    core.db.lock().execute("DELETE FROM showdown_picks WHERE id=?1", [id])?;
    Ok(())
}

#[tauri::command(async)]
pub fn clear_showdown(core: Ctx) -> Reply {
    core.db.lock().execute("DELETE FROM showdown_picks", [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_are_kept_in_order_and_go_with_their_clips() {
        let dir = std::env::temp_dir().join(format!("megan-showdown-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        {
            let db = db::Db::open(&dir.join("test.db")).unwrap();
            let conn = db.lock();
            for id in 1..=3 {
                conn.execute("INSERT INTO clips(id,path,name,ext,size,mtime,added_at) VALUES(?1,?2,'c','mp4',1,1,1)", params![id, format!("C:/{id}.mp4")]).unwrap();
            }
            let first = add(&conn, 1, 2).unwrap();
            let second = add(&conn, 3, 1).unwrap();
            assert_eq!(list(&conn).unwrap(), [Pick { id: first, winner: 1, loser: 2 }, Pick { id: second, winner: 3, loser: 1 }]);
            assert!(add(&conn, 1, 1).is_err(), "a clip can't face itself");
            assert!(add(&conn, 1, 99).is_err(), "nor one that isn't in the library");
            conn.execute("DELETE FROM clips WHERE id=2", []).unwrap();
            assert_eq!(list(&conn).unwrap(), [Pick { id: second, winner: 3, loser: 1 }]);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

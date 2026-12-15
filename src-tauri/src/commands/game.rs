//! The Game Library.
use super::*;

#[tauri::command(async)]
pub fn list_games(core: Ctx) -> Reply<Vec<games::Game>> {
    let mut list = games::all(&core.db.lock())?;
    let art = crate::steam::art(&core.data.join("artwork"), &list);
    let text = |p: &Option<std::path::PathBuf>| p.as_ref().map(|p| p.to_string_lossy().into_owned());
    for g in &mut list {
        if let Some(a) = art.get(&g.id) {
            g.art_path = text(&a.wide);
            g.logo_path = text(&a.logo);
        }
    }
    Ok(list)
}

#[tauri::command(async)]
pub fn create_game(core: Ctx, name: String, colour: String, aliases: Vec<String>, clip_ids: Vec<i64>) -> Reply<i64> {
    let name = name.trim().to_string();
    if name.is_empty() || name.chars().count() > 60 {
        bail_reply("a game needs a name of up to 60 characters")?;
    }
    let mut aliases: Vec<String> = aliases.into_iter().map(|a| a.trim().to_lowercase()).filter(|a| !a.is_empty()).collect();
    aliases.push(name.to_lowercase());
    aliases.sort();
    aliases.dedup();
    let id = {
        let conn = core.db.lock();
        let taken: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM games WHERE name=?1 COLLATE NOCASE)", [&name], |r| r.get(0))?;
        if taken {
            bail_reply("there is already a game with that name")?;
        }
        conn.execute(
            "INSERT INTO games(slug,name,kind,colour,aliases,prompts,created_at) VALUES(?1,?2,'custom',?3,?4,?5,?6)",
            params![
                format!("custom-{}", now_ms()), name, colour, serde_json::to_string(&aliases)?,
                serde_json::to_string(&games::default_prompts(&name))?, now_ms()
            ],
        )?;
        conn.last_insert_rowid()
    };
    if clip_ids.is_empty() {
        queue::rescore_in_background(&core);
    } else {
        clips::assign(&core, &clip_ids, Some(id))?;
    }
    core.library_changed();
    Ok(id)
}

#[tauri::command(async)]
pub fn update_game(core: Ctx, id: i64, name: String, colour: String, enabled: bool) -> Reply {
    let name = name.trim().to_string();
    if name.is_empty() {
        bail_reply("a game needs a name")?;
    }
    core.db.lock().execute("UPDATE games SET name=?2,colour=?3,enabled=(?4 OR kind='other') WHERE id=?1", params![id, name, colour, enabled])?;
    queue::rescore_in_background(&core);
    core.library_changed();
    Ok(())
}

#[tauri::command(async)]
pub fn delete_game(core: Ctx, id: i64) -> Reply {
    {
        let mut conn = core.db.lock();
        let tx = conn.transaction()?;
        let kind: String = tx.query_row("SELECT kind FROM games WHERE id=?1", [id], |r| r.get(0))?;
        if kind != "custom" {
            bail_reply("built-in games can be switched off but not deleted")?;
        }
        tx.execute("UPDATE clips SET game_id=NULL,game_source=NULL,confidence=NULL,needs_review=0 WHERE game_id=?1", [id])?;
        tx.execute("DELETE FROM games WHERE id=?1", [id])?;
        tx.commit()?;
    }
    queue::rescore_in_background(&core);
    core.library_changed();
    Ok(())
}

/// Sets a game's cover from an image file or a clip's thumbnail; neither clears it.
#[tauri::command(async)]
pub fn set_game_cover(core: Ctx, id: i64, image: Option<String>, clip_id: Option<i64>) -> Reply {
    let src = match (image, clip_id) {
        (Some(p), _) => Some(p),
        (None, Some(c)) => {
            let key: Option<String> = core.db.lock().query_row("SELECT cache_key FROM clips WHERE id=?1", [c], |r| r.get(0))?;
            Some(media::thumb_path(&core.cache, &key.context("that clip has no thumbnail yet")?).to_string_lossy().into_owned())
        }
        _ => None,
    };
    let dest = src.map(|s| appearance::import_artwork(&core, &s, &format!("game-{id}"))).transpose()?;
    let old: Option<String> = core.db.lock().query_row("SELECT cover_path FROM games WHERE id=?1", [id], |r| r.get(0))?;
    core.db.lock().execute("UPDATE games SET cover_path=?2 WHERE id=?1", params![id, dest.map(|d| d.to_string_lossy().into_owned())])?;
    if let Some(old) = old {
        let _ = std::fs::remove_file(old); // always a copy inside MEGAN's artwork folder
    }
    core.library_changed();
    Ok(())
}

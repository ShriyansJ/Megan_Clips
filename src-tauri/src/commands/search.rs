//! Searching clips by description, and finding similar ones.
use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    id: i64,
    score: f32,
    /// Best-matching moment, in seconds.
    at: f64,
    on_screen: bool,
}

fn ranked(mut m: Vec<Match>, limit: usize) -> Vec<Match> {
    m.sort_by(|a, b| b.score.total_cmp(&a.score));
    m.truncate(limit);
    m
}

/// Finds clips whose frames look like the description, boosted when the words were on screen.
#[tauri::command(async)]
pub fn search_clips(core: Ctx, query: String) -> Reply<Vec<Match>> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Ok(vec![]);
    }
    let (a, b) = core.with_clip(|c| Ok((c.embed_text(&query)?, c.embed_text(&format!("a video game screenshot of {query}"))?)))?;
    let q = clip::normalise(a.iter().zip(&b).map(|(x, y)| x + y).collect());
    let vectors = queue::all_vectors(&core)?;
    let on_screen: HashSet<i64> = {
        let conn = core.db.lock();
        let escaped = query.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
        let ids = conn
            .prepare("SELECT clip_id FROM ocr_text WHERE text LIKE ?1 ESCAPE '\\'")?
            .query_map([format!("%{escaped}%")], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        ids
    };
    let matches = vectors
        .iter()
        .filter_map(|(id, frames)| {
            let (at, s) = frames.iter().map(|(t, v)| (*t, clip::dot(&q, v))).max_by(|a, b| a.1.total_cmp(&b.1))?;
            let seen = on_screen.contains(id);
            Some(Match { id: *id, score: s + if seen { 0.06 } else { 0.0 }, at, on_screen: seen })
        })
        .collect();
    Ok(ranked(matches, 60))
}

#[tauri::command(async)]
pub fn similar_clips(core: Ctx, id: i64) -> Reply<Vec<Match>> {
    let vectors = queue::all_vectors(&core)?;
    let mean = |f: &[(f64, Vec<f32>)]| {
        let only: Vec<Vec<f32>> = f.iter().map(|x| x.1.clone()).collect();
        crate::ai::classify::mean_vector(&only)
    };
    let Some((_, target)) = vectors.iter().find(|(i, _)| *i == id) else {
        return Err(anyhow!("this clip has not been analysed yet").into());
    };
    let target = mean(target);
    let matches = vectors
        .iter()
        .filter(|(i, _)| *i != id)
        .map(|(i, f)| Match { id: *i, score: clip::dot(&target, &mean(f)), at: 0.0, on_screen: false })
        .collect();
    Ok(ranked(matches, 48))
}

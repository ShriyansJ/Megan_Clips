//! Copies for Discord, and pictures of a recap to save or paste.
use super::*;

fn part(start: Option<f64>, end: Option<f64>) -> Option<(f64, f64)> {
    start.zip(end)
}

#[tauri::command(async)]
pub fn discord_plan(core: Ctx, id: i64, start: Option<f64>, end: Option<f64>, limit_mb: u32) -> Reply<crate::discord::Plan> {
    Ok(crate::discord::plan_for(&core, id, part(start, end), limit_mb)?)
}

#[tauri::command(async)]
pub fn export_for_discord(core: Ctx, id: i64, start: Option<f64>, end: Option<f64>, limit_mb: u32) -> Reply<crate::discord::Exported> {
    Ok(crate::discord::export(&core, id, part(start, end), limit_mb)?)
}

#[tauri::command(async)]
pub fn add_discord_channel(core: Ctx, link: String, name: String) -> Reply<crate::webhooks::Channel> {
    Ok(crate::webhooks::add(&core, &link, &name)?)
}

#[tauri::command(async)]
pub fn remove_discord_channel(core: Ctx, id: String) -> Reply {
    Ok(crate::webhooks::remove(&core, &id)?)
}

#[tauri::command(async)]
pub fn set_discord_channel_limit(core: Ctx, id: String, limit_mb: u32) -> Reply {
    Ok(crate::webhooks::set_limit(&core, &id, limit_mb)?)
}

#[tauri::command(async)]
pub fn post_to_discord(core: Ctx, id: i64, start: Option<f64>, end: Option<f64>, channel: String, message: String) -> Reply<crate::webhooks::Posted> {
    Ok(crate::webhooks::post(&core, id, part(start, end), &channel, &message)?)
}

/// Opens a message MEGAN posted, in Discord or the browser.
#[tauri::command(async)]
pub fn open_discord_message(core: Ctx, link: String) -> Reply {
    if !crate::webhooks::is_message_link(&link) {
        return Err(anyhow!("that isn't a link to a Discord message").into());
    }
    core.app.opener().open_url(link, None::<&str>)?;
    Ok(())
}

/// Only for copies MEGAN made for Discord.
fn discord_file(core: &Core, path: &Path) -> anyhow::Result<PathBuf> {
    let path = path.canonicalize().context("that copy is no longer there")?;
    if !crate::discord::folders(core).iter().filter_map(|f| f.canonicalize().ok()).any(|f| path.starts_with(f)) {
        return Err(anyhow!("that isn't a copy MEGAN made for Discord"));
    }
    Ok(path)
}

#[tauri::command(async)]
pub fn copy_discord_file(core: Ctx, path: PathBuf) -> Reply {
    Ok(crate::discord::copy_to_clipboard(&discord_file(&core, &path)?)?)
}

#[tauri::command(async)]
pub fn show_discord_file(core: Ctx, path: PathBuf) -> Reply {
    core.app.opener().reveal_item_in_dir(discord_file(&core, &path)?)?;
    Ok(())
}

/// Saves a picture of a recap, drawn by the page and sent as PNG bytes. With a `dest` header (the path you chose in
/// the save dialog) it goes there. Without one it goes in the cache and onto the clipboard, ready to paste into Discord.
#[tauri::command(async)]
pub fn save_picture(core: Ctx, request: tauri::ipc::Request<'_>) -> Reply<PathBuf> {
    let tauri::ipc::InvokeBody::Raw(png) = request.body() else { return Err(anyhow!("the picture didn't arrive").into()) };
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(anyhow!("that isn't a PNG picture").into());
    }
    let header = |key: &str| request.headers().get(key).and_then(|v| v.to_str().ok()).map(unescape);
    if let Some(dest) = header("dest") {
        let dest = PathBuf::from(dest);
        if !dest.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
            return Err(anyhow!("pictures are saved as .png").into());
        }
        std::fs::write(&dest, png).with_context(|| format!("couldn't save {}", dest.display()))?;
        return Ok(dest);
    }
    let name: String = header("name").unwrap_or_default().chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).take(80).collect();
    let dir = core.cache.join("share");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.png", if name.trim().is_empty() { "MEGAN recap" } else { name.trim() }));
    std::fs::write(&path, png)?;
    crate::discord::copy_to_clipboard(&path)?;
    Ok(path)
}

/// Undoes encodeURIComponent, so a header can carry any path.
fn unescape(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::with_capacity(s.len()), 0);
    while i < b.len() {
        match (b[i], b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(v)) => { out.push(v); i += 3; }
            (c, _) => { out.push(c); i += 1; }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
#[test]
fn headers_carry_any_path() {
    assert_eq!(unescape("C%3A%5CUsers%5Cshriy%5CPictures%5CMEGAN%20November%202026.png"), r"C:\Users\shriy\Pictures\MEGAN November 2026.png");
    assert_eq!(unescape("%E2%9C%A8 100%"), "✨ 100%");
}

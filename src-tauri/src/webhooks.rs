//! Posting clips straight to a Discord channel, through a webhook you make for it in Discord.
//!
//! A webhook link is a key to the channel: anyone who has it can post there. So it stays in MEGAN's database on this
//! PC, the window only ever sees a channel's name, and MEGAN only sends to Discord's own address.
use crate::discord::{self, Exported};
use crate::state::Core;
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// What a server's channels take, by how boosted it is.
pub const LIMITS_MB: [u32; 3] = [10, 50, 100];
const KEY: &str = "discord_channels";

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Stored {
    id: String,
    name: String,
    limit_mb: u32,
    url: String,
    guild_id: Option<String>,
    channel_id: Option<String>,
}

/// A channel as the window sees it: no link.
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    id: String,
    name: String,
    limit_mb: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Posted {
    #[serde(flatten)]
    copy: Exported,
    channel: String,
    /// The message in Discord, when Discord says where it is.
    link: Option<String>,
}

fn load(core: &Core) -> Vec<Stored> {
    core.db
        .lock()
        .query_row("SELECT value FROM settings WHERE key=?1", [KEY], |r| r.get::<_, String>(0))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn store(core: &Core, all: &[Stored]) -> Result<()> {
    core.db.lock().execute(
        "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [KEY, &serde_json::to_string(all)?],
    )?;
    core.app_changed();
    Ok(())
}

pub fn channels(core: &Core) -> Vec<Channel> {
    load(core).into_iter().map(|s| Channel { id: s.id, name: s.name, limit_mb: s.limit_mb }).collect()
}

/// Discord's webhook links, in any of the forms Discord hands out, as (id, token).
fn parse(link: &str) -> Result<(String, String)> {
    let link = link.trim();
    let rest = ["https://discord.com/", "https://discordapp.com/", "https://ptb.discord.com/", "https://canary.discord.com/"]
        .iter()
        .find_map(|p| link.strip_prefix(p))
        .ok_or_else(|| anyhow!("That isn't a Discord webhook link. In Discord, copy it from the channel's Integrations → Webhooks."))?;
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let parts: Vec<&str> = rest.trim_end_matches('/').split('/').collect();
    let (id, token) = match parts.as_slice() {
        ["api", "webhooks", id, token] => (*id, *token),
        ["api", v, "webhooks", id, token] if v.starts_with('v') => (*id, *token),
        _ => bail!("That isn't a webhook link. It should look like https://discord.com/api/webhooks/…"),
    };
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) || token.len() < 20 || !token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        bail!("That webhook link looks cut short. Copy it again from Discord.");
    }
    Ok((id.to_owned(), token.to_owned()))
}

fn clean_name(name: &str) -> String {
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ");
    name.chars().take(40).collect::<String>().trim().to_owned()
}

/// Asks Discord about the webhook before keeping it, so a wrong link is caught now and not when you post.
pub fn add(core: &Core, link: &str, name: &str) -> Result<Channel> {
    let (id, token) = parse(link)?;
    let url = format!("https://discord.com/api/webhooks/{id}/{token}");
    let body = look_up(&url)?;
    let given = body.get("name").and_then(Value::as_str).unwrap_or("Discord");
    let name = Some(clean_name(name)).filter(|n| !n.is_empty()).unwrap_or_else(|| clean_name(given));
    let text = |k: &str| body.get(k).and_then(Value::as_str).map(str::to_owned);
    let mut all = load(core);
    let limit_mb = all.iter().find(|s| s.id == id).map_or(LIMITS_MB[0], |s| s.limit_mb);
    all.retain(|s| s.id != id);
    all.push(Stored { id: id.clone(), name: name.clone(), limit_mb, url, guild_id: text("guild_id"), channel_id: text("channel_id") });
    store(core, &all)?;
    tracing::info!("added a Discord channel");
    Ok(Channel { id, name, limit_mb })
}

fn look_up(url: &str) -> Result<Value> {
    let (status, body) = request(ureq::get(url).config().http_status_as_error(false).timeout_global(Some(Duration::from_secs(20))).build().call())?;
    match status {
        200 => Ok(body),
        401 | 404 => bail!("Discord doesn't know that webhook. It may have been deleted; make a new one and copy its link."),
        _ => bail!(refusal(status, &body)),
    }
}

pub fn remove(core: &Core, id: &str) -> Result<()> {
    let mut all = load(core);
    all.retain(|s| s.id != id);
    store(core, &all)
}

pub fn set_limit(core: &Core, id: &str, limit_mb: u32) -> Result<()> {
    if !LIMITS_MB.contains(&limit_mb) {
        bail!("choose 10, 50 or 100 MB");
    }
    let mut all = load(core);
    let channel = all.iter_mut().find(|s| s.id == id).context("That channel isn't in MEGAN any more")?;
    channel.limit_mb = limit_mb;
    store(core, &all)
}

/// Makes a copy that fits the channel, then uploads it there with your message.
pub fn post(core: &Arc<Core>, clip: i64, range: Option<(f64, f64)>, channel: &str, message: &str) -> Result<Posted> {
    let target = load(core).into_iter().find(|s| s.id == channel).context("That channel isn't in MEGAN any more")?;
    let copy = discord::make(core, clip, range, target.limit_mb, false)?;
    let _ = tauri::Emitter::emit(&core.app, "discord-progress", (clip, 1.0)); // the window says "Posting…"
    let answer = upload(&target.url, message, &copy.path, &target.name)?;
    tracing::info!("posted a clip to a Discord channel");
    let link = match (&target.guild_id, answer.get("channel_id").and_then(Value::as_str), answer.get("id").and_then(Value::as_str)) {
        (Some(guild), Some(channel), Some(message)) => Some(format!("https://discord.com/channels/{guild}/{channel}/{message}")),
        _ => None,
    };
    Ok(Posted { copy, channel: target.name, link })
}

/// Sends the file and message to the webhook, and gives back Discord's message.
fn upload(url: &str, message: &str, path: &Path, name: &str) -> Result<Value> {
    let file = std::fs::read(path).context("couldn't read the copy back")?;
    let (boundary, body) = form(message, path, &file);
    // Allow for a slow connection: a quarter of a megabyte a second, and never less than two minutes.
    let allowed = Duration::from_secs((file.len() as u64 / 250_000).max(120));
    let reply = ureq::post(format!("{url}?wait=true"))
        .header("Content-Type", format!("multipart/form-data; boundary={boundary}"))
        .config()
        .http_status_as_error(false)
        .timeout_global(Some(allowed))
        .build()
        .send(&body[..]);
    let (status, answer) = request(reply)?;
    match status {
        200 | 204 => Ok(answer),
        401 | 404 => bail!("That webhook was deleted in Discord. Remove {name} in Settings and add it again."),
        413 => bail!("{name} doesn't take files this big. Choose 10 MB, unless the server is boosted."),
        429 => {
            let wait = answer.get("retry_after").and_then(Value::as_f64).unwrap_or(5.0).ceil();
            bail!("Discord asked MEGAN to slow down. Try again in {wait} seconds.");
        }
        _ => bail!(refusal(status, &answer)),
    }
}

/// Only links to a message in Discord.
pub fn is_message_link(link: &str) -> bool {
    link.strip_prefix("https://discord.com/channels/").is_some_and(|rest| {
        let parts: Vec<&str> = rest.split('/').collect();
        parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// The status, and the answer as JSON (or null).
fn request(reply: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<(u16, Value)> {
    let mut reply = reply.map_err(|e| anyhow!("couldn't reach Discord: {e}"))?;
    let status = reply.status().as_u16();
    let text = reply.body_mut().read_to_string().unwrap_or_default();
    Ok((status, serde_json::from_str(&text).unwrap_or(Value::Null)))
}

fn refusal(status: u16, body: &Value) -> String {
    match body.get("message").and_then(Value::as_str) {
        Some(m) => format!("Discord said: {m}"),
        None => format!("Discord answered {status}"),
    }
}

/// A multipart form with the message and the video, which is how Discord takes files.
fn form(message: &str, path: &Path, file: &[u8]) -> (String, Vec<u8>) {
    let boundary = format!("megan-{:x}", chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default());
    let content: String = message.trim().chars().take(2000).collect();
    // Nobody is pinged, whatever the clip's name says.
    let payload = json!({ "content": content, "allowed_mentions": { "parse": [] } });
    let name: String = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "clip.mp4".into()).chars().filter(|c| !matches!(c, '"' | '\r' | '\n' | '\\')).collect();
    let mut body = Vec::with_capacity(file.len() + 1024);
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"payload_json\"\r\nContent-Type: application/json\r\n\r\n{payload}\r\n").as_bytes());
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"files[0]\"; filename=\"{name}\"\r\nContent-Type: video/mp4\r\n\r\n").as_bytes());
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (boundary, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "abcDEF123_-abcDEF123_-abcDEF123_-abcDEF123_-abcDEF123_-abcDEF12";

    #[test]
    fn webhook_links_are_read_in_every_form_discord_gives() {
        let want = ("123456789012345678".to_owned(), TOKEN.to_owned());
        for link in [
            format!("https://discord.com/api/webhooks/123456789012345678/{TOKEN}"),
            format!("  https://discordapp.com/api/webhooks/123456789012345678/{TOKEN}/ "),
            format!("https://canary.discord.com/api/v10/webhooks/123456789012345678/{TOKEN}?thread_id=1"),
        ] {
            assert_eq!(parse(&link).unwrap(), want, "{link}");
        }
    }

    #[test]
    fn anything_that_isnt_a_discord_webhook_is_turned_down() {
        for link in [
            format!("https://evil.example/api/webhooks/1/{TOKEN}"),
            format!("http://discord.com/api/webhooks/1/{TOKEN}"),
            format!("https://discord.com.evil.example/api/webhooks/1/{TOKEN}"),
            "https://discord.com/api/webhooks/123/short".into(),
            format!("https://discord.com/api/webhooks/12a/{TOKEN}"),
            format!("https://discord.com/api/webhooks/1/{TOKEN}/slack"),
            "https://discord.com/channels/1/2".into(),
            "".into(),
        ] {
            assert!(parse(&link).is_err(), "{link}");
        }
    }

    #[test]
    fn the_form_has_the_message_and_the_whole_file() {
        let file = vec![0u8, 1, 2, 255, b'\r', b'\n'];
        let (boundary, body) = form("  4K on Ascent @everyone  ", Path::new(r#"C:\x\VALORANT "best" (Discord).mp4"#), &file);
        let text = String::from_utf8_lossy(&body);
        assert!(text.starts_with(&format!("--{boundary}\r\n")) && text.ends_with(&format!("\r\n--{boundary}--\r\n")));
        assert!(text.contains(r#"{"allowed_mentions":{"parse":[]},"content":"4K on Ascent @everyone"}"#), "{text}");
        assert!(text.contains(r#"name="files[0]"; filename="VALORANT best (Discord).mp4""#), "{text}");
        assert!(body.windows(file.len()).any(|w| w == file.as_slice()));
    }

    #[test]
    fn only_links_to_discord_messages_are_opened() {
        assert!(is_message_link("https://discord.com/channels/1/22/333"));
        for link in ["https://discord.com/channels/1/22", "https://evil.example/channels/1/2/3", "https://discord.com/channels/1/2/3/../x", "file:///c:/x"] {
            assert!(!is_message_link(link), "{link}");
        }
    }

    /// Talks to Discord. A made-up webhook must be turned down. With MEGAN_WEBHOOK set to a real webhook link, it also
    /// posts a two-second test video there.
    #[test]
    #[ignore]
    fn real_discord_webhook() {
        let made_up = format!("https://discord.com/api/webhooks/123456789012345678/{TOKEN}");
        let e = look_up(&made_up).unwrap_err().to_string();
        println!("made-up webhook: {e}");
        assert!(e.starts_with("Discord doesn't know that webhook"), "{e}");
        let Ok(link) = std::env::var("MEGAN_WEBHOOK") else { return };
        let (id, token) = parse(&link).unwrap();
        let url = format!("https://discord.com/api/webhooks/{id}/{token}");
        println!("webhook is called {:?}", look_up(&url).unwrap()["name"]);
        let video = std::env::temp_dir().join("MEGAN webhook test.mp4");
        let ffmpeg = crate::media::find_tools(None).expect("FFmpeg").ffmpeg;
        let mut c = crate::media::command(&ffmpeg);
        c.args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=640x360:r=30:d=2", "-f", "lavfi", "-i", "sine=f=440:d=2", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"]).arg(&video);
        crate::media::run(c, Duration::from_secs(60)).unwrap();
        let answer = upload(&url, "MEGAN test post: you can delete this", &video, "the test channel").unwrap();
        let _ = std::fs::remove_file(&video);
        println!("posted message {:?} with {} attachment(s)", answer["id"], answer["attachments"].as_array().map_or(0, Vec::len));
        assert_eq!(answer["attachments"].as_array().map_or(0, Vec::len), 1);
    }
}

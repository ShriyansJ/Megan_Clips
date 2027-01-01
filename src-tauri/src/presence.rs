//! Shows what MEGAN is clipping on your Discord profile (Rich Presence), when you turn it on.
//!
//! MEGAN talks to the Discord app on this PC through the pipe Discord opens for this, and Discord shows it to your
//! friends. Nothing goes from MEGAN to the internet. It shows only while a game (or your screen) is being clipped, and
//! leaves your profile as soon as it stops, the setting is turned off or MEGAN closes.
use crate::recorder::Status;
use crate::state::{lock, Core};
use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// MEGAN's application on Discord's developer site. Discord names the activity after it: "Playing MEGAN".
const APP_ID: &str = "1582371815353876664";
/// The application's icon (`assets/discord.jpg`), from Discord's own servers, so it's there whether or not the GitHub
/// repository is public. The address ends in the icon's hash: after changing the icon on the developer site, put the new
/// one here, from https://discord.com/api/v10/applications/1582371815353876664/rpc.
const PICTURE: &str = "https://cdn.discordapp.com/app-icons/1582371815353876664/d1d9b874c318db8e95dfd8834db139da.png?size=512";
const GET_MEGAN: &str = "https://megan-clips.pages.dev";
/// How long to wait before trying Discord again, when it isn't open or something went wrong.
const RETRY: Duration = Duration::from_secs(15);
/// Sent again now and then, so it comes back by itself after Discord restarts.
const REFRESH: Duration = Duration::from_secs(60);
/// Discord turns down more than five changes in 20 seconds, which switching between windows could reach.
const GAP: Duration = Duration::from_secs(5);
/// Going back to a game within this long carries on its time and its count of clips.
const AWAY: Duration = Duration::from_secs(5 * 60);

/// What's being clipped.
#[derive(Clone, PartialEq, Debug)]
pub enum Subject {
    Screen,
    /// `name` is a game's window title, or what any other program calls itself. `chosen` is whether you picked this
    /// window to be clipped, rather than it being in front on a screen that is.
    Program { name: String, exe: String, game: bool, chosen: bool },
}

impl Subject {
    /// What the time and the count of clips belong to: each game has its own, and everything else on a screen shares one.
    fn key(&self) -> &str {
        match self {
            Subject::Program { exe, game, chosen, .. } if *game || *chosen => exe,
            _ => "",
        }
    }
}

/// What your profile shows.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Activity {
    pub details: String,
    pub state: String,
    /// Seconds since 1970. Discord counts up from it.
    pub since: i64,
}

/// How it's going, for Settings.
#[derive(Clone, PartialEq, Serialize, Default, Debug)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum PresenceState {
    /// The setting is off.
    #[default]
    Off,
    /// On, with nothing being clipped.
    Idle,
    /// On your profile now.
    Shown { details: String, text: String },
    /// Discord isn't open on this PC.
    NoDiscord,
    Problem { message: String },
}

struct Session {
    /// See `Subject::key`.
    key: String,
    since: i64,
    clips: u32,
    seen: Instant,
}

/// The sessions you may still go back to, the current one last.
#[derive(Default)]
struct Sessions(Vec<Session>);

impl Sessions {
    fn now(&mut self, key: &str, at: Instant) -> &Session {
        self.0.retain(|s| at.duration_since(s.seen) < AWAY);
        let mut s = match self.0.iter().position(|s| s.key == key) {
            Some(i) => self.0.remove(i),
            None => Session { key: key.to_owned(), since: chrono::Utc::now().timestamp(), clips: 0, seen: at },
        };
        s.seen = at;
        self.0.push(s);
        &self.0[self.0.len() - 1]
    }
}

#[derive(Default)]
pub struct Presence {
    want: Mutex<Option<Activity>>,
    sessions: Mutex<Sessions>,
    state: Mutex<PresenceState>,
    wake: (Mutex<bool>, Condvar),
}

pub fn start(core: &Arc<Core>) {
    let core = core.clone();
    std::thread::Builder::new().name("discord".into()).spawn(move || run(&core)).expect("spawn discord");
}

/// Called by the recorder each time it looks around, with what it's doing.
pub fn follow(core: &Core, status: &Status, subject: Option<Subject>) {
    let p = &core.presence;
    let want = subject.and_then(|subject| {
        let mut sessions = lock(&p.sessions);
        let s = sessions.now(subject.key(), Instant::now());
        (status.state == "clipping").then(|| activity(&subject, core.settings().discord_apps, status.recording_since.map(|ms| ms / 1000), s.since, s.clips))
    });
    let mut current = lock(&p.want);
    if *current != want {
        *current = want;
        drop(current);
        wake(core);
    }
}

/// A clip was saved from what's being clipped now.
pub fn clip_saved(core: &Core) {
    if let Some(s) = lock(&core.presence.sessions).0.last_mut() {
        s.clips += 1;
    }
    crate::recorder::wake(core); // so the recorder passes the new count on
}

pub fn state(core: &Core) -> PresenceState {
    lock(&core.presence.state).clone()
}

/// The setting changed.
pub fn wake(core: &Core) {
    *lock(&core.presence.wake.0) = true;
    core.presence.wake.1.notify_all();
}

/// What your profile says about what's being clipped. Games are always named. Other programs are when `apps` is on, or
/// when you picked one to clip that isn't a browser, a chat or the like; and only ever by name, as their window's title
/// is nobody else's business.
pub(crate) fn activity(subject: &Subject, apps: bool, recording_since: Option<i64>, since: i64, clips: u32) -> Activity {
    let what = match subject {
        Subject::Program { name, exe, game, chosen } if *game || apps || (*chosen && !private(exe)) => {
            let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(100).collect();
            if name.chars().count() >= 2 { name } else if *game { "a game".to_owned() } else { "an app".to_owned() }
        }
        Subject::Program { chosen: true, .. } => "an app".to_owned(),
        _ => "the screen".to_owned(),
    };
    let details = format!("{} {what}", if recording_since.is_some() { "Recording" } else { "Clipping" });
    let state = match clips {
        0 if recording_since.is_some() => "Saving the whole match".to_owned(),
        0 => "Ready to clip".to_owned(),
        1 => "1 clip saved".to_owned(),
        n => format!("{n} clips saved"),
    };
    Activity { details, state, since: recording_since.unwrap_or(since) }
}

fn private(exe: &str) -> bool {
    let exe = exe.to_ascii_lowercase();
    let exe = exe.rsplit(['\\', '/']).next().unwrap_or(&exe).trim_end_matches(".exe");
    const APPS: &[&str] = &[
        "chrome", "msedge", "firefox", "opera", "opera_gx", "brave", "vivaldi", "arc", "iexplore", "discord", "discordptb",
        "discordcanary", "whatsapp", "telegram", "slack", "teams", "ms-teams", "zoom", "signal", "outlook", "olk",
        "thunderbird", "explorer", "notepad", "code", "winword", "excel", "powerpnt", "obsidian", "notion",
    ];
    APPS.contains(&exe)
}

fn run(core: &Arc<Core>) {
    let p = &core.presence;
    let (mut pipe, mut shown, mut sent, mut retry) = (None::<std::fs::File>, None::<Activity>, Instant::now(), Instant::now());
    loop {
        let on = core.settings().discord_presence;
        let want = lock(&p.want).clone().filter(|_| on);
        let mut wait = RETRY;
        let state = match &want {
            None => {
                pipe = None; // closing the pipe takes it off your profile
                shown = None;
                if on { PresenceState::Idle } else { PresenceState::Off }
            }
            Some(a) if pipe.is_some() && shown.as_ref() == Some(a) && sent.elapsed() < REFRESH => state(core),
            Some(_) if pipe.is_none() && Instant::now() < retry => state(core),
            Some(_) if shown.is_some() && sent.elapsed() < GAP => {
                wait = GAP.saturating_sub(sent.elapsed()); // then whatever it is by then
                state(core)
            }
            Some(a) => {
                let result = match pipe.as_mut() {
                    Some(f) => set_activity(f, a),
                    None => connect().and_then(|mut f| {
                        set_activity(&mut f, a)?;
                        pipe = Some(f);
                        Ok(())
                    }),
                };
                match result {
                    Ok(()) => {
                        (shown, sent) = (Some(a.clone()), Instant::now());
                        PresenceState::Shown { details: a.details.clone(), text: a.state.clone() }
                    }
                    Err(e) => {
                        tracing::debug!("discord: {e:#}");
                        (pipe, shown, retry) = (None, None, Instant::now() + RETRY);
                        if e.is::<NoDiscord>() { PresenceState::NoDiscord } else { PresenceState::Problem { message: format!("{e:#}") } }
                    }
                }
            }
        };
        if std::mem::replace(&mut *lock(&p.state), state.clone()) != state {
            core.app_changed();
        }
        let guard = lock(&p.wake.0);
        let (mut woken, _) = p.wake.1.wait_timeout_while(guard, wait, |w| !*w).unwrap_or_else(|e| e.into_inner());
        *woken = false;
    }
}

#[derive(Debug)]
struct NoDiscord;
impl std::fmt::Display for NoDiscord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Discord isn't open")
    }
}
impl std::error::Error for NoDiscord {}

/// Discord listens on the first free one of ten pipes.
fn connect() -> Result<std::fs::File> {
    connect_as(APP_ID)
}

fn connect_as(id: &str) -> Result<std::fs::File> {
    if id.is_empty() {
        bail!("MEGAN isn't set up with Discord yet");
    }
    let pipe = (0..10)
        .find_map(|i| std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}")).ok())
        .ok_or(NoDiscord)?;
    let mut pipe = pipe;
    handshake(&mut pipe, id)?;
    Ok(pipe)
}

// ---------------------------------------------------------------- Discord's local protocol

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;

/// Each message is its kind and length, four bytes each, then that much JSON.
fn send(pipe: &mut impl Write, op: u32, body: &Value) -> Result<()> {
    let body = serde_json::to_vec(body)?;
    let mut message = Vec::with_capacity(8 + body.len());
    message.extend_from_slice(&op.to_le_bytes());
    message.extend_from_slice(&u32::try_from(body.len())?.to_le_bytes());
    message.extend_from_slice(&body);
    pipe.write_all(&message).context("Discord stopped listening")?;
    pipe.flush()?;
    Ok(())
}

fn receive(pipe: &mut impl Read) -> Result<(u32, Value)> {
    let mut head = [0u8; 8];
    pipe.read_exact(&mut head).context("Discord stopped listening")?;
    let op = u32::from_le_bytes(head[..4].try_into()?);
    let len = u32::from_le_bytes(head[4..].try_into()?) as usize;
    if len > 1 << 20 {
        bail!("Discord sent something MEGAN doesn't understand");
    }
    let mut body = vec![0; len];
    pipe.read_exact(&mut body).context("Discord stopped listening")?;
    Ok((op, serde_json::from_slice(&body).unwrap_or(Value::Null)))
}

/// Discord's reason, when it says no.
fn refusal(op: u32, body: &Value) -> Option<String> {
    let said = |v: &Value| v.get("message").and_then(Value::as_str).map(str::to_owned);
    match op {
        CLOSE => Some(said(body).unwrap_or_else(|| "Discord closed the connection".into())),
        _ if body.get("evt").and_then(Value::as_str) == Some("ERROR") => Some(body.get("data").and_then(said).unwrap_or_else(|| "Discord said no".into())),
        _ => None,
    }
}

fn handshake(pipe: &mut (impl Read + Write), id: &str) -> Result<()> {
    send(pipe, HANDSHAKE, &json!({ "v": 1, "client_id": id }))?;
    let (op, body) = receive(pipe)?;
    if let Some(why) = refusal(op, &body) {
        bail!(why);
    }
    Ok(())
}

pub(crate) fn activity_json(a: &Activity) -> Value {
    json!({
        "details": a.details,
        "state": a.state,
        "timestamps": { "start": a.since },
        "assets": { "large_image": PICTURE, "large_text": "MEGAN, the clip library" },
        "buttons": [{ "label": "Get MEGAN", "url": GET_MEGAN }],
        "instance": false,
    })
}

fn set_activity(pipe: &mut (impl Read + Write), a: &Activity) -> Result<()> {
    let nonce = format!("{}", chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default());
    send(pipe, FRAME, &json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id(), "activity": activity_json(a) }, "nonce": nonce }))?;
    // Discord may say other things first; the answer carries the same nonce.
    for _ in 0..8 {
        let (op, body) = receive(pipe)?;
        if let Some(why) = refusal(op, &body) {
            return Err(anyhow!(why));
        }
        if body.get("nonce").and_then(Value::as_str) == Some(&nonce) {
            return Ok(());
        }
    }
    bail!("Discord didn't answer")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Plays Discord's side: answers are read from `from`, and what MEGAN sends lands in `to`.
    struct Fake {
        from: Cursor<Vec<u8>>,
        to: Vec<u8>,
    }
    impl Read for Fake {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.from.read(buf)
        }
    }
    impl Write for Fake {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.to.write(buf)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    fn fake(answers: &[(u32, Value)]) -> Fake {
        let mut from = Vec::new();
        for (op, body) in answers {
            send(&mut from, *op, body).unwrap();
        }
        Fake { from: Cursor::new(from), to: Vec::new() }
    }
    fn program(name: &str, exe: &str, game: bool, chosen: bool) -> Subject {
        Subject::Program { name: name.into(), exe: exe.into(), game, chosen }
    }
    fn sent(f: &Fake) -> Vec<(u32, Value)> {
        let mut c = Cursor::new(f.to.clone());
        std::iter::from_fn(|| receive(&mut c).ok()).collect()
    }

    #[test]
    fn messages_go_back_and_forth_unchanged() {
        let mut pipe = Vec::new();
        send(&mut pipe, FRAME, &json!({ "cmd": "SET_ACTIVITY", "x": "é" })).unwrap();
        assert_eq!(&pipe[..4], &1u32.to_le_bytes());
        assert_eq!(u32::from_le_bytes(pipe[4..8].try_into().unwrap()) as usize, pipe.len() - 8);
        assert_eq!(receive(&mut Cursor::new(pipe)).unwrap(), (FRAME, json!({ "cmd": "SET_ACTIVITY", "x": "é" })));
    }

    #[test]
    fn discord_saying_no_is_an_error_with_its_reason() {
        let mut f = fake(&[(CLOSE, json!({ "code": 4000, "message": "Invalid Client ID" }))]);
        assert_eq!(handshake(&mut f, "1").unwrap_err().to_string(), "Invalid Client ID");
        assert_eq!(sent(&f)[0].0, HANDSHAKE);

        let mut f = fake(&[(FRAME, json!({ "evt": "READY" }))]);
        handshake(&mut f, "1").unwrap();
    }

    #[test]
    fn the_activity_is_set_once_discord_answers_it() {
        let a = activity(&program("VALORANT", "VALORANT-Win64-Shipping.exe", true, true), false, None, 1_700_000_000, 2);
        // The answer has the nonce MEGAN sent, which the fake can't know, so it's checked by reading what was sent.
        let mut f = fake(&[(FRAME, json!({ "evt": null, "nonce": "other" }))]);
        assert!(set_activity(&mut f, &a).is_err()); // no answer with the right nonce
        let (op, body) = &sent(&f)[0];
        assert_eq!(*op, FRAME);
        assert_eq!(body["cmd"], "SET_ACTIVITY");
        assert_eq!(body["args"]["activity"]["details"], "Clipping VALORANT");
        assert_eq!(body["args"]["activity"]["state"], "2 clips saved");
        assert_eq!(body["args"]["activity"]["timestamps"]["start"], 1_700_000_000);
        assert_eq!(body["args"]["pid"], std::process::id());
        assert_eq!(body["args"]["activity"]["assets"]["large_image"], PICTURE);
        assert!(PICTURE.contains(APP_ID));

        let mut f = fake(&[(FRAME, json!({ "evt": "ERROR", "data": { "code": 4002, "message": "child \"activity\" fails" } }))]);
        assert_eq!(set_activity(&mut f, &a).unwrap_err().to_string(), "child \"activity\" fails");
    }

    #[test]
    fn the_profile_says_what_is_clipped() {
        let at = 1_700_000_000;
        let valorant = program("VALORANT  ", "VALORANT-Win64-Shipping.exe", true, true);
        assert_eq!(activity(&valorant, false, None, at, 0), Activity { details: "Clipping VALORANT".into(), state: "Ready to clip".into(), since: at });
        // A game in front on a clipped screen is named too, without asking for apps to be.
        let cs = program("Counter-Strike 2", "cs2.exe", true, false);
        assert_eq!(activity(&cs, false, None, at, 1), Activity { details: "Clipping Counter-Strike 2".into(), state: "1 clip saved".into(), since: at });
        // A recording counts from when it began.
        let r = activity(&cs, false, Some(at + 600), at, 0);
        assert_eq!((r.details.as_str(), r.state.as_str(), r.since), ("Recording Counter-Strike 2", "Saving the whole match", at + 600));
        assert_eq!(activity(&Subject::Screen, true, None, at, 3).details, "Clipping the screen");
        assert_eq!(activity(&program("x", "game.exe", true, true), false, None, at, 0).details, "Clipping a game");
        assert!(activity(&program(&"long ".repeat(60), "game.exe", true, true), false, None, at, 0).details.chars().count() <= 128);
    }

    #[test]
    fn apps_are_only_named_when_you_ask() {
        let says = |s: &Subject, apps: bool| activity(s, apps, None, 0, 0).details;
        let t3 = program("T3 Code", r"C:\x\T3 Code.exe", false, false);
        assert_eq!((says(&t3, false), says(&t3, true)), ("Clipping the screen".into(), "Clipping T3 Code".into()));
        // One you picked yourself, and a private one you picked.
        assert_eq!(says(&program("Paint", r"C:\x\mspaint.exe", false, true), false), "Clipping Paint");
        let discord = program("Discord", r"C:\x\Discord.exe", false, true);
        assert_eq!((says(&discord, false), says(&discord, true)), ("Clipping an app".into(), "Clipping Discord".into()));
    }

    #[test]
    fn a_game_keeps_its_count_while_you_look_away() {
        let (mut s, start) = (Sessions::default(), Instant::now());
        s.now("game.exe", start);
        s.0.last_mut().unwrap().clips = 2;
        assert_eq!(s.now("", start + Duration::from_secs(10)).clips, 0);
        assert_eq!(s.now("game.exe", start + Duration::from_secs(20)).clips, 2);
        s.now("", start + Duration::from_secs(30));
        assert_eq!(s.now("game.exe", start + Duration::from_secs(30) + AWAY).clips, 0); // gone too long: a new session
        // Every app on a screen shares one, and each game has its own.
        assert_eq!(program("Firefox", "firefox.exe", false, false).key(), Subject::Screen.key());
        assert_eq!(program("VALORANT", "v.exe", true, false).key(), "v.exe");
    }

    /// Needs Discord open on this PC. With MEGAN_DISCORD_ID set to a real application's ID, it shows on your profile
    /// for 20 seconds; without, Discord should turn the made-up one down.
    #[test]
    #[ignore]
    fn real_discord() {
        let id = std::env::var("MEGAN_DISCORD_ID").unwrap_or_else(|_| "1".into());
        match connect_as(&id) {
            Ok(mut pipe) => {
                let a = activity(&program("VALORANT", "VALORANT-Win64-Shipping.exe", true, true), false, None, chrono::Utc::now().timestamp(), 2);
                set_activity(&mut pipe, &a).unwrap();
                println!("shown: {} / {}", a.details, a.state);
                std::thread::sleep(Duration::from_secs(20));
            }
            Err(e) => {
                println!("Discord said: {e:#}");
                assert!(!e.is::<NoDiscord>(), "Discord isn't open");
                assert_eq!(id, "1", "a real ID was turned down");
            }
        }
    }
}

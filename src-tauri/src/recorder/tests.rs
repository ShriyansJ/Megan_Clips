use super::save::{file_name, is_inside};
use super::*;
use std::path::Path;

#[test]
fn titles_become_file_names() {
    assert_eq!(file_name("VALORANT  "), "VALORANT");
    assert_eq!(file_name("Who? What: \"A/B\" <3 | v1.2."), "Who What A B 3 v1.2");
    assert_eq!((file_name("..."), file_name("\u{0}")), ("Clip".into(), "Clip".into()));
}

#[test]
fn folders_are_compared_without_case() {
    assert!(is_inside(Path::new("C:\\Users\\A\\Videos\\New"), Path::new("c:\\users\\a\\videos")));
    assert!(!is_inside(Path::new("C:\\Videos2"), Path::new("C:\\Videos")));
}

#[test]
fn settings_are_kept_sensible() {
    let binds = vec![Bind::new("Alt+F9", 9999), Bind::new("banana", 1), Bind::new("Alt+F9", 137)];
    let s = ClipSettings { binds, fps: 77, quality: 0, compress: 99, ..Default::default() }.sanitise();
    assert_eq!((s.fps, s.quality, s.compress, s.longest()), (60, 4, 30, 600));
    let got: Vec<(&str, u32)> = s.binds.iter().map(|b| (b.keys.as_str(), b.seconds)).collect();
    assert_eq!(got, [("Alt+F9", 600), ("", 5), ("", 137)]); // any length, and one you removed stays gone
    assert_eq!(ClipSettings { binds: vec![], ..Default::default() }.sanitise().binds, default_binds());
    assert_eq!(ClipSettings { compress: 0, ..Default::default() }.sanitise().compress, 0); // off stays off
}

#[test]
fn the_old_single_hotkey_carries_over() {
    let old: ClipSettings = serde_json::from_str(r#"{"on":true,"seconds":45,"hotkey":"Ctrl+KeyK"}"#).unwrap();
    let s = old.sanitise();
    assert_eq!((s.binds[1].keys.as_str(), s.binds[1].seconds, s.binds.len()), ("Ctrl+KeyK", 45, 4));
    assert!(!serde_json::to_string(&s).unwrap().contains("\"hotkey\""));
    let untouched: ClipSettings = serde_json::from_str(r#"{"on":true}"#).unwrap();
    assert_eq!(untouched.sanitise().binds, default_binds());
}

#[test]
fn the_recording_hotkey_has_its_own_keys() {
    // Settings from before there was recording get the usual keys.
    let old: ClipSettings = serde_json::from_str(r#"{"on":true}"#).unwrap();
    assert_eq!(old.sanitise().record_keys, DEFAULT_RECORD_KEYS);
    // Keys a clip hotkey already has stay with the clip hotkey, and keys Windows can't take are left unset.
    let clash = ClipSettings { record_keys: "Alt+F9".into(), ..Default::default() }.sanitise();
    assert_eq!((clash.record_keys.as_str(), clash.binds[1].keys.as_str()), ("", "Alt+F9"));
    assert_eq!(ClipSettings { record_keys: "banana".into(), ..Default::default() }.sanitise().record_keys, "");
    assert_eq!(ClipSettings { record_keys: "Ctrl+Shift+KeyR".into(), ..Default::default() }.sanitise().record_keys, "Ctrl+Shift+KeyR");
}

#[test]
fn notices_when_pictures_stop_coming() {
    let (mut w, tick) = (Watch::default(), Duration::from_millis(1500));
    assert!((0..40).all(|n| !w.stuck(Some(n), tick)), "pictures are coming");
    assert!(!w.stuck(Some(39), Duration::from_secs(3600)), "the PC was asleep, which isn't the recorder's fault");
    let looks = (1..).find(|_| w.stuck(Some(39), tick)).unwrap();
    assert!((8..=10).contains(&looks), "{looks}");
    assert!(!w.stuck(Some(40), tick), "one came after all");
    let mut none = Watch::default();
    assert!((0..20).any(|_| none.stuck(None, tick)), "it never began");
}

/// A graphics card that stops answering leaves its thread stuck for good. MEGAN carries on without it, and the files go.
#[test]
fn a_stuck_recorder_is_left_behind() {
    let dir = std::env::temp_dir().join(format!("megan-stuck-{}", std::process::id()));
    let files = || std::fs::read_dir(&dir).unwrap().count();
    let make = |held: bool| {
        let mut b = Buffer::new(0, 60, 10).on_disk(&dir);
        b.push_frame(buffer::Frame { n: 0, key: true, data: vec![0; 64].into() });
        b.push_sound(0, 0, vec![0; 960]);
        if held {
            b.hold(0);
        }
        let buffer = Arc::new(Mutex::new(b));
        let (free, stuck) = std::sync::mpsc::channel::<()>();
        let keeps = buffer.clone();
        let thread = std::thread::spawn(move || {
            let _ = stuck.recv();
            drop(keeps);
        });
        let params = Params { source: video::Source::Screen(0), fps: 60, height: 0, aspect: Aspect::Game, quality: 1 };
        let plan = Plan { params, sound: None, mic: None, name: "Screen".into(), exe: None };
        (Session { plan, buffer, output: Default::default(), stop: Default::default(), ended: Default::default(), trouble: Default::default(), threads: vec![thread] }, free)
    };
    let (session, free) = make(false);
    assert_eq!(files(), 2);
    let asked = Instant::now();
    session.finish(Duration::from_millis(50));
    assert!(asked.elapsed() < Duration::from_secs(2));
    assert_eq!(files(), 0, "what it recorded is gone, though its thread isn't");
    drop(free);

    // What a recording still needs is kept for it.
    let (session, free) = make(true);
    session.finish(Duration::from_millis(50));
    assert_eq!(files(), 2);
    drop(free);
    std::thread::sleep(Duration::from_millis(200));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn recordings_say_how_long_they_are() {
    let got: Vec<String> = [45, 300, 754, 3600, 4830, 7199].into_iter().map(long_length).collect();
    assert_eq!(got, ["45 seconds", "5 minutes", "13 minutes", "1 h", "1 h 21 min", "2 h"]);
}

#[test]
fn lengths_read_naturally() {
    let got: Vec<String> = [15, 60, 90, 120, 135, 600].into_iter().map(length).collect();
    assert_eq!(got, ["15 seconds", "1 minute", "90 seconds", "2 minutes", "2 min 15 s", "10 minutes"]);
    assert_eq!((keys_label("Alt+F9"), keys_label("Ctrl+Shift+KeyK"), keys_label("Alt+Numpad1")), ("Alt + F9".into(), "Ctrl + Shift + K".into(), "Alt + Num 1".into()));
}

#[test]
fn compressing_scales_with_the_picture() {
    assert_eq!(compress::bitrate(6, 1920, 1080, 60.0), 6_000_000);
    let big = compress::bitrate(6, 2560, 1440, 60.0);
    assert!((9_000_000..9_800_000).contains(&big), "{big}");
    assert!((500_000..700_000).contains(&compress::bitrate(6, 160, 90, 30.0))); // never starved
}

/// Makes a smaller copy of MEGAN_IN at MEGAN_OUT, as saving a clip does.
#[test]
#[ignore = "needs a clip to compress"]
fn real_compress() {
    let tools = crate::media::find_tools(None).unwrap();
    let (src, dest) = (std::env::var("MEGAN_IN").unwrap(), std::env::var("MEGAN_OUT").unwrap());
    let t = Instant::now();
    compress::compress(&tools, Path::new(&src), Path::new(&dest), 6, &|| false).unwrap();
    let size = |p: &str| std::fs::metadata(p).unwrap().len() / 1024;
    println!("{} KB -> {} KB in {:?}", size(&src), size(&dest), t.elapsed());
}

/// Records a real window: MEGAN_WINDOW is part of its title, MEGAN_OUT the mp4 to write, MEGAN_ASPECT the shape
/// (stretch, fit or crop; the game's own if not set).
#[test]
#[ignore = "needs a window to record"]
fn real_window() {
    let _ = tracing_subscriber::fmt().with_env_filter("megan_lib=info").with_ansi(false).try_init();
    let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let title = std::env::var("MEGAN_WINDOW").unwrap();
    let app = apps::windows(&[], &[]).into_iter().find(|a| a.title.contains(&title)).expect("window not found");
    println!("{app:?}");
    let sound = if env("MEGAN_ALL", 0) == 1 { audio::Source::Everything } else { audio::Source::App(app.pid) };
    let aspect = match std::env::var("MEGAN_ASPECT").as_deref() {
        Ok("stretch") => super::Aspect::Stretch,
        Ok("fit") => super::Aspect::Fit,
        Ok("crop") => super::Aspect::Crop,
        _ => super::Aspect::Game,
    };
    let source = if env("MEGAN_SCREEN", 0) == 1 { video::Source::Screen(apps::screens()[0].handle) } else { video::Source::Window(app.hwnd) };
    let params = Params { source, fps: env("MEGAN_FPS", 60) as u32, height: env("MEGAN_HEIGHT", 0) as u32, aspect, quality: 20_000_000 };
    let s = Session::start(Plan { params, sound: Some(sound), mic: None, name: app.title, exe: Some(app.exe) }, env("MEGAN_KEEP", 5) as u32, &std::env::temp_dir().join("megan-real-window-recording"));
    let t = Instant::now();
    while t.elapsed().as_secs() < env("MEGAN_FOR", 9) && lock(&s.ended).is_none() {
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("ended {:?}, size {:?}, sound {:?}", lock(&s.ended), lock(&s.output.size), lock(&s.trouble[0]));
    let clip = {
        let mut b = lock(&s.buffer);
        println!("held {:.2} s, {:?} bytes in memory and on disk", b.held(), b.bytes());
        b.take(env("MEGAN_KEEP", 5) as i64).expect("nothing recorded")
    };
    let (tools, t) = (crate::media::find_tools(None).unwrap(), Instant::now());
    let out = std::env::var("MEGAN_OUT").unwrap();
    clip.save(&tools, &std::env::temp_dir().join("megan-real-window"), Path::new(&out), "Test", true, chrono::Utc::now()).unwrap();
    println!("saved {:.2} s in {:?}", clip.seconds(), t.elapsed());
    s.finish(WIND_DOWN);
}

/// Records the main screen with only 5 seconds kept for clips, starts a recording 2 seconds in and stops it 12 seconds
/// later: the recording must be all 12, picture and sound, however short the clip buffer is. Nothing is kept afterwards.
#[test]
#[ignore = "needs a screen to record"]
fn real_screen_recording() {
    let dir = std::env::temp_dir().join(format!("megan-real-recording-{}", std::process::id()));
    let params = Params { source: video::Source::Screen(apps::screens()[0].handle), fps: 60, height: 720, aspect: super::Aspect::Game, quality: 20_000_000 };
    let s = Session::start(Plan { params, sound: Some(audio::Source::Everything), mic: None, name: "Screen".into(), exe: None }, 5, &dir.join("buffer"));
    let wait_until = |secs: f64| {
        let t = Instant::now();
        while t.elapsed().as_secs_f64() < secs && lock(&s.ended).is_none() {
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    wait_until(2.0);
    let from = {
        let mut b = lock(&s.buffer);
        let from = b.last_frame().expect("nothing recorded in 2 seconds");
        b.hold(from);
        from
    };
    wait_until(12.0);
    assert!(lock(&s.ended).is_none(), "the recorder stopped: {:?}", lock(&s.ended));
    let clip = {
        let mut b = lock(&s.buffer);
        println!("held {:.2} s, {:?} bytes in memory and on disk", b.held(), b.bytes());
        let clip = b.take_since(from).unwrap();
        b.release(from);
        clip
    };
    s.finish(WIND_DOWN);
    println!("recorded {:.2} s", clip.seconds());
    assert!((11.5..12.5).contains(&clip.seconds()), "{}", clip.seconds());
    let tools = crate::media::find_tools(None).unwrap();
    let out = dir.join("recording.mp4");
    clip.save(&tools, &dir.join("scratch"), &out, "Screen", false, chrono::Utc::now()).unwrap();
    let p = crate::media::probe(&tools, &out).unwrap();
    println!("saved {:.2} s, {} × {}, {} sound tracks, {} KB", p.duration, p.width, p.height, p.audio_tracks, std::fs::metadata(&out).unwrap().len() / 1024);
    assert!((p.duration - clip.seconds()).abs() < 0.1, "{} against {}", p.duration, clip.seconds());
    assert_eq!(p.height, 720);
    drop(clip);
    let _ = std::fs::remove_dir_all(dir);
}

/// Records the default microphone for MEGAN_FOR seconds and says which one it was and how loud. Run it while the
/// test card beeps through the speakers to see whether a sound in the room reaches the clip.
#[test]
#[ignore = "needs a microphone"]
fn real_mic() {
    let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let _ = wasapi::initialize_mta();
    let device = wasapi::DeviceEnumerator::new().and_then(|e| e.get_default_device(wasapi::Direction::Capture)).and_then(|d| d.get_friendlyname());
    println!("default microphone: {device:?}");
    for m in audio::mics() {
        println!("  {} {}{}", m.id, m.name, if m.default { " (default)" } else { "" });
    }
    let buffer = Mutex::new(buffer::Buffer::new(video::now(), 60, 30));
    // The buffer only keeps sound alongside pictures, so give it a steady stream of empty frames.
    let (trouble, stop) = (Mutex::new(None), AtomicBool::new(false));
    std::thread::scope(|s| {
        s.spawn(|| audio::run(audio::Source::Microphone(std::env::var("MEGAN_MIC").ok()), 1, &buffer, &trouble, &stop));
        let start = Instant::now();
        let mut n = 0;
        while start.elapsed().as_secs() < env("MEGAN_FOR", 8) {
            lock(&buffer).push_frame(buffer::Frame { n, key: n % 60 == 0, data: vec![0; 4].into() });
            n += 1;
            std::thread::sleep(Duration::from_micros(16_667));
        }
        stop.store(true, Ordering::Relaxed);
    });
    println!("trouble: {:?}", lock(&trouble));
    let clip = lock(&buffer).take(30).expect("nothing recorded");
    // Just the sound, mixed as a clip's is, as a WAV file.
    let (wav, samples) = (std::env::var("MEGAN_OUT").unwrap(), clip.mix().unwrap());
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + samples.len() as u32 * 2).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    out.extend_from_slice(&48_000u32.to_le_bytes());
    out.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
    out.extend_from_slice(b"\x04\0\x10\0data");
    out.extend_from_slice(&(samples.len() as u32 * 2).to_le_bytes());
    samples.iter().for_each(|s| out.extend_from_slice(&s.to_le_bytes()));
    std::fs::write(&wav, out).unwrap();
    println!("saved {:.1} s to {wav}", clip.seconds());
}

#[test]
fn a_folder_windows_wont_allow_is_skipped_for_the_next() {
    let root = std::env::temp_dir().join(format!("megan-usable-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("a file");
    std::fs::write(&file, b"").unwrap();
    let blocked = file.join("MEGAN Clips"); // can't be made inside a file
    let next = root.join("home").join("MEGAN Clips");
    let (dir, why) = first_usable(&[blocked.clone(), next.clone()]).unwrap();
    assert_eq!(dir, next);
    assert!(dir.is_dir() && std::fs::read_dir(&dir).unwrap().next().is_none(), "the check leaves nothing behind");
    assert!(why.unwrap().contains(&blocked.display().to_string()), "says which folder");
    assert!(first_usable(&[blocked]).is_err());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn problems_are_explained() {
    let dir = Path::new("C:\\Users\\A\\Videos\\MEGAN Clips");
    let said = |code| why_not(dir, &std::io::Error::from_raw_os_error(code));
    assert!(said(2).contains("Controlled folder access"));
    assert!(said(5).contains("Ransomware protection"));
    assert!(said(112).contains("is full"));
    assert!(said(123).contains("Choose another folder"));
}

#[test]
fn clips_are_the_size_you_chose_whatever_the_game_runs_at() {
    use super::Aspect::*;
    use video::clip_size;
    assert_eq!(clip_size(2560.0, 1440.0, 1080, Game), (1920, 1080)); // bigger: scaled down
    assert_eq!(clip_size(1280.0, 720.0, 1080, Game), (1920, 1080)); // smaller: scaled up, not left small
    assert_eq!(clip_size(1536.0, 864.0, 720, Game), (1280, 720));
    assert_eq!(clip_size(1280.0, 960.0, 1080, Game), (1440, 1080)); // 4:3 keeps its shape
    assert_eq!(clip_size(1366.0, 768.0, 0, Game), (1366, 768)); // "Same as the game"
    for aspect in [Stretch, Fit, Crop] {
        assert_eq!(clip_size(1440.0, 1080.0, 0, aspect), (1920, 1080)); // 4:3 made 16:9, as tall as the game
        assert_eq!(clip_size(3440.0, 1440.0, 1080, aspect), (1920, 1080)); // ultrawide
        assert_eq!(clip_size(1280.0, 1024.0, 720, aspect), (1280, 720));
    }
}

#[test]
fn each_shape_places_the_picture_its_own_way() {
    use super::Aspect::*;
    use windows::Win32::Foundation::RECT;
    let rect = |left, top, right, bottom| RECT { left, top, right, bottom };
    let four_three = rect(0, 0, 1440, 1080);
    let ultrawide = rect(0, 0, 3440, 1440);
    let clip = (1920, 1080);
    let all = rect(0, 0, 1920, 1080);
    // Stretch: all of the picture, all of the clip.
    assert_eq!(video::placement(four_three, clip, Stretch), (four_three, all));
    // Fit: all of the picture, with bars at the sides or top and bottom.
    assert_eq!(video::placement(four_three, clip, Fit), (four_three, rect(240, 0, 1680, 1080)));
    assert_eq!(video::placement(ultrawide, clip, Fit), (ultrawide, rect(0, 138, 1920, 942)));
    // Crop: the middle of the picture, all of the clip.
    assert_eq!(video::placement(four_three, clip, Crop), (rect(0, 135, 1440, 945), all));
    assert_eq!(video::placement(ultrawide, clip, Crop), (rect(440, 0, 3000, 1440), all));
    // A window's border is left out first.
    assert_eq!(video::placement(rect(8, 31, 1448, 1111), clip, Crop), (rect(8, 166, 1448, 976), all));
}

#[test]
fn recordings_are_whatever_is_in_a_recordings_folder() {
    assert!(crate::db::is_recording(r"C:\Users\A\Videos\MEGAN Clips\Recordings\VALORANT 2026-12-15 20-00-00.mp4"));
    assert!(crate::db::is_recording(r"D:\OBS\recordings\match.mkv"));
    assert!(!crate::db::is_recording(r"C:\Users\A\Videos\MEGAN Clips\VALORANT 2026-12-15 20-00-00.mp4"));
    assert!(!crate::db::is_recording(r"C:\Recordings\Old\clip.mp4"), "only the folder the file is in counts");
}

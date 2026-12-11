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
    assert_eq!(got, [("Alt+F9", 600), ("", 5), ("", 137), ("Alt+F12", 120)]); // any length; the missing fourth is filled in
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
    compress::compress(&tools, Path::new(&src), Path::new(&dest), 6).unwrap();
    let size = |p: &str| std::fs::metadata(p).unwrap().len() / 1024;
    println!("{} KB -> {} KB in {:?}", size(&src), size(&dest), t.elapsed());
}

/// Records a real window: MEGAN_WINDOW is part of its title, MEGAN_OUT the mp4 to write.
#[test]
#[ignore = "needs a window to record"]
fn real_window() {
    let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let title = std::env::var("MEGAN_WINDOW").unwrap();
    let app = apps::windows(&[], &[]).into_iter().find(|a| a.title.contains(&title)).expect("window not found");
    println!("{app:?}");
    let sound = if env("MEGAN_ALL", 0) == 1 { audio::Source::Everything } else { audio::Source::App(app.pid) };
    let source = if env("MEGAN_SCREEN", 0) == 1 { video::Source::Screen(apps::screens()[0].handle) } else { video::Source::Window(app.hwnd) };
    let params = Params { source, fps: env("MEGAN_FPS", 60) as u32, height: env("MEGAN_HEIGHT", 0) as u32, quality: 20_000_000 };
    let s = Session::start(Plan { params, sound: Some(sound), mic: false, name: app.title, exe: Some(app.exe) }, env("MEGAN_KEEP", 5) as u32);
    let t = Instant::now();
    while t.elapsed().as_secs() < env("MEGAN_FOR", 9) && lock(&s.ended).is_none() {
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("ended {:?}, size {:?}, sound {:?}", lock(&s.ended), lock(&s.output.size), lock(&s.trouble[0]));
    let clip = {
        let b = lock(&s.buffer);
        println!("held {:.2} s, {} KB", b.held(), b.bytes() / 1024);
        b.take(env("MEGAN_KEEP", 5) as i64).expect("nothing recorded")
    };
    let (tools, t) = (crate::media::find_tools(None).unwrap(), Instant::now());
    let out = std::env::var("MEGAN_OUT").unwrap();
    clip.save(&tools, &std::env::temp_dir().join("megan-real-window"), Path::new(&out), "Test", true, chrono::Utc::now()).unwrap();
    println!("saved {:.2} s in {:?}", clip.seconds(), t.elapsed());
    s.finish();
}

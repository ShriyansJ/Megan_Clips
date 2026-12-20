use super::*;
use crate::db;

#[test]
fn tells_what_ffmpeg_is_complaining_about() {
    let of = |line: &str| complaint(line).map(|c| c.0);
    assert_eq!(complaint("[hevc @ 000001a5b4bad040] Could not find ref with POC 12"), Some((Part::Picture, "Could not find ref with POC 12".into())));
    assert_eq!(of("[vist#0:0/h264 @ 0] [dec:h264 @ 0] Error submitting packet to decoder: Invalid data"), Some(Part::Picture));
    assert_eq!(of("[aac @ 0] channel element 3.5 is not allocated"), Some(Part::Sound));
    assert_eq!(of("[aist#0:1/aac @ 0] [dec:aac @ 0] Error submitting packet to decoder: Invalid data"), Some(Part::Sound));
    assert_eq!(of("[mov,mp4,m4a,3gp,3g2,mj2 @ 0] stream 0, offset 0x1c2: partial file"), Some(Part::File));
    assert_eq!(of("[in#0/mov,mp4,m4a,3gp,3g2,mj2 @ 0] Error during demuxing: Invalid data"), Some(Part::File));
    assert_eq!(of("[in#0 @ 0] Error opening input: Invalid data found when processing input"), Some(Part::File));
    // Uneven timing in a healthy clip, and lines with nothing in them.
    assert_eq!(of("[null @ 0] Application provided invalid, non monotonically increasing dts to muxer in stream 0: 20 >= 20"), None);
    assert_eq!(of("    Last message repeated 3 times"), None);
    assert_eq!(of("\r"), None);
}

#[test]
fn says_what_is_wrong_with_a_clip() {
    let said = |of, at| Complaint { of, at, text: "x".into() };
    let kind = |worked, reached, c: &[Complaint]| verdict(worked, reached, 30.0, c).map(|p| (p.kind, p.at));
    assert_eq!(kind(true, 30.0, &[]), None);
    assert_eq!(kind(true, 29.4, &[]), None); // sound and picture rarely end together
    assert_eq!(kind(false, 0.0, &[said(Part::File, 0.0)]), Some(("unreadable", None)));
    assert_eq!(kind(true, 20.0, &[said(Part::File, 20.0)]), Some(("short", Some(20.0))));
    assert_eq!(kind(true, 20.0, &[said(Part::Picture, 18.5)]), Some(("short", Some(20.0)))); // half a frame at the end
    assert_eq!(kind(true, 20.0, &[said(Part::Picture, 5.0)]), Some(("picture", Some(5.0))));
    assert_eq!(kind(true, 30.0, &[said(Part::Sound, 4.0), said(Part::Picture, 12.0)]), Some(("picture", Some(12.0))));
    assert_eq!(kind(true, 30.0, &[said(Part::Sound, 4.0)]), Some(("sound", Some(4.0))));
    assert_eq!(kind(false, 30.0, &[]), Some(("unchecked", None)));
    assert!(verdict(true, 8.0, 0.0, &[]).is_none()); // a clip whose length isn't known yet
}

fn library() -> (PathBuf, db::Db) {
    static N: AtomicI64 = AtomicI64::new(0);
    let dir = std::env::temp_dir().join(format!("megan-checks-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    let db = db::Db::open(&dir.join("test.db")).unwrap();
    (dir, db)
}

fn add(conn: &Connection, name: &str, recorder: Option<&str>, recorded_at: i64, duration: f64) -> i64 {
    conn.execute("INSERT INTO clips(path,name,ext,size,mtime,added_at) VALUES(?1,?1,'mp4',100,?2,0)", params![name, recorded_at]).unwrap();
    let id = conn.last_insert_rowid();
    conn.execute("INSERT INTO clip_metadata(clip_id,duration,recorder,recorded_at) VALUES(?1,?2,?3,?4)", params![id, duration, recorder, recorded_at]).unwrap();
    id
}

#[test]
fn keeps_results_until_the_file_changes() {
    let (dir, db) = library();
    let conn = db.lock();
    let (a, b) = (add(&conn, "a", None, 1000, 30.0), add(&conn, "b", None, 2000, 30.0));
    let picture = Problem { kind: "picture", at: Some(3.0), detail: "x".into() };
    assert_eq!(queue(&conn, false).unwrap(), 2);
    assert_eq!(queue(&conn, false).unwrap(), 0); // already waiting
    let job = claim(&conn).unwrap().unwrap();
    assert_eq!(job.id, b, "newest first");
    record(&conn, &job, Some(&picture)).unwrap();
    let job = claim(&conn).unwrap().unwrap();
    assert_eq!(job.id, a);
    record(&conn, &job, None).unwrap();
    assert!(claim(&conn).unwrap().is_none());
    assert_eq!(problems(&conn).unwrap().iter().map(|p| p.id).collect::<Vec<_>>(), [b]);
    assert_eq!(queue(&conn, false).unwrap(), 0); // nothing new

    // You say it's fine: checking it again doesn't bring it back.
    conn.execute("UPDATE checks SET fine=1 WHERE clip_id=?1", [b]).unwrap();
    assert_eq!(queue(&conn, true).unwrap(), 2);
    record(&conn, &claim(&conn).unwrap().unwrap(), Some(&picture)).unwrap();
    assert!(problems(&conn).unwrap().is_empty());
    // Stopping keeps what was known about the other.
    unqueue(&conn).unwrap();
    assert_eq!(queue(&conn, false).unwrap(), 0);

    // The file changes: it counts as new, and what you said was about the old one.
    conn.execute("UPDATE clips SET size=50 WHERE id=?1", [b]).unwrap();
    assert_eq!(queue(&conn, false).unwrap(), 1);
    record(&conn, &claim(&conn).unwrap().unwrap(), Some(&picture)).unwrap();
    assert_eq!(problems(&conn).unwrap().len(), 1);

    // Stopping before a clip was ever checked forgets it, so it's still to do.
    let c = add(&conn, "c", None, 3000, 30.0);
    queue(&conn, false).unwrap();
    assert_eq!(claim(&conn).unwrap().unwrap().id, c);
    unqueue(&conn).unwrap();
    assert_eq!(queue(&conn, false).unwrap(), 1);
    drop(conn);
    drop(db);
    let _ = std::fs::remove_dir_all(dir); // this test's own library
}

#[test]
fn finds_clips_an_older_megan_may_have_spoiled() {
    let (dir, db) = library();
    let conn = db.lock();
    let t = SPOILED.0 + 3_600_000;
    let ours = Some(crate::recorder::RECORDER);
    let at = |id| glitched(&conn, id).unwrap().and_then(|p| p.at);
    let first = add(&conn, "first", ours, t, 30.0); // saved at +30 s
    let copy = add(&conn, "first trimmed", ours, t, 10.0);
    let holds_it = add(&conn, "holds it", ours, t + 15_000, 30.0);
    let just_after = add(&conn, "just after", ours, t + 50_000, 30.0); // the one before was saved 5 s before it starts
    let later = add(&conn, "later", ours, t + 95_000, 30.0);
    let other_app = add(&conn, "from another app", Some("Microsoft Game DVR"), t + 15_000, 30.0);
    assert_eq!((at(first), at(copy)), (None, None));
    assert_eq!(at(holds_it), Some(15.0));
    assert_eq!(at(just_after), Some(0.0));
    assert_eq!((at(later), at(other_app)), (None, None));
    // Screen clips are known by their names. Once fixed, saving two together is fine.
    let t = SPOILED.0 + 7_200_000;
    add(&conn, "Screen 2026-12-14 04-00-00", None, t, 30.0);
    assert_eq!(at(add(&conn, "Screen 2026-12-14 04-00-12", None, t + 12_000, 30.0)), Some(18.0));
    let t = SPOILED.1 + 60_000;
    add(&conn, "fixed", ours, t, 30.0);
    assert_eq!(at(add(&conn, "fixed too", ours, t + 10_000, 30.0)), None);
    drop(conn);
    drop(db);
    let _ = std::fs::remove_dir_all(dir); // this test's own library
}

#[test]
#[ignore = "needs FFmpeg"]
fn finds_damage_in_real_files_and_where_it_starts() {
    let tools = media::find_tools(None).expect("FFmpeg");
    let (dir, db) = library();
    drop(db);
    let check = |path: &Path| {
        let mut child = play(&tools, path).unwrap();
        let p = Play::follow(&mut child);
        let worked = child.wait().unwrap().success();
        p.progress.join().unwrap();
        verdict(worked, p.reached.load(Ordering::Relaxed) as f64 / 1e6, 20.0, &p.complaints.join().unwrap())
    };
    for codec in ["libx264", "libx265"] {
        let good = dir.join(format!("{codec}.mp4"));
        let mut c = media::command(&tools.ffmpeg);
        c.args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=1280x720:r=60:d=20,noise=alls=20:allf=t", "-f", "lavfi", "-i", "sine=d=20", "-c:v", codec]);
        c.args(["-preset", "ultrafast", "-b:v", "8M", "-g", "120", "-pix_fmt", "yuv420p", "-c:a", "aac", "-movflags", "+faststart"]).arg(&good);
        media::run(c, Duration::from_secs(120)).unwrap();
        assert_eq!(check(&good), None, "{codec}");
        let bytes = std::fs::read(&good).unwrap();
        let (n, bad) = (bytes.len(), dir.join("bad.mp4"));

        // What the old recorder did: later frames written where earlier ones belonged.
        let mut b = bytes.clone();
        b.copy_within(n / 2 + 300_000..n / 2 + 600_000, n / 2);
        std::fs::write(&bad, &b).unwrap();
        let p = check(&bad).unwrap();
        assert!(p.kind == "picture" && (7.0..11.0).contains(&p.at.unwrap()), "{codec}: {p:?}"); // FFmpeg reads a little ahead of what it's shown

        std::fs::write(&bad, &bytes[..n * 3 / 4]).unwrap();
        let p = check(&bad).unwrap();
        assert!(p.kind == "short" && (13.5..16.5).contains(&p.at.unwrap()), "{codec}: {p:?}");

        std::fs::write(&bad, &bytes[..2000]).unwrap(); // not even its index
        assert_eq!(check(&bad).unwrap().kind, "unreadable", "{codec}");
    }
    let _ = std::fs::remove_dir_all(dir); // this test's own files
}

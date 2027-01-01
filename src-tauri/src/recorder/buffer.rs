//! The last stretch of picture and sound, kept until you ask for a clip of it. It is written to a few files in MEGAN's cache
//! as it's recorded rather than held in memory, so minutes of it cost almost no memory while you play.
use crate::media::{self, Tools};
use anyhow::{bail, Context, Result};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Windows' clock in its usual unit, 100 nanoseconds. Picture and sound are both placed on it, which is what keeps them together.
pub const SECOND: i64 = 10_000_000;
pub const RATE: i64 = 48_000;
/// Written into every clip, and how the library knows its title names a window.
pub const RECORDER: &str = "MEGAN";

pub struct Frame {
    /// Position in a steady stream of `fps` frames a second since `Buffer::start`.
    pub n: i64,
    pub key: bool,
    pub data: Stored,
}

/// Recorded bytes: in one of the buffer's files, or in memory when there is no file to put them in.
pub enum Stored {
    Memory(Vec<u8>),
    File { piece: Arc<Piece>, at: u64, len: usize },
}

impl From<Vec<u8>> for Stored {
    fn from(v: Vec<u8>) -> Self {
        Self::Memory(v)
    }
}

impl Stored {
    pub fn len(&self) -> usize {
        match self {
            Self::Memory(v) => v.len(),
            Self::File { len, .. } => *len,
        }
    }

    fn in_memory(&self) -> usize {
        match self {
            Self::Memory(v) => v.len(),
            Self::File { .. } => 0,
        }
    }

    /// The bytes, read back from the file if that's where they are.
    fn read<'a>(&'a self, scratch: &'a mut Vec<u8>) -> std::io::Result<&'a [u8]> {
        let (piece, at, len) = match self {
            Self::Memory(v) => return Ok(v),
            Self::File { piece, at, len } => (piece, *at, *len),
        };
        scratch.resize(len, 0);
        let mut done = 0;
        while done < len {
            match piece.file.seek_read(&mut scratch[done..], at + done as u64)? {
                0 => return Err(std::io::ErrorKind::UnexpectedEof.into()),
                n => done += n,
            }
        }
        Ok(scratch)
    }
}

/// One file of recording. It's deleted as soon as nothing needs it: once the recording has moved past it and no clip
/// being saved still reads from it.
pub struct Piece {
    path: PathBuf,
    file: File,
}

impl Drop for Piece {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Writes one stream of the recording into files, starting a new one every so often so old ones can be deleted.
struct Spill {
    dir: Option<PathBuf>,
    kind: &'static str,
    open: Option<(Arc<Piece>, BufWriter<File>, u64)>,
}

impl Spill {
    fn new(kind: &'static str) -> Self {
        Self { dir: None, kind, open: None }
    }

    /// Bytes written to the file being filled.
    fn filled(&self) -> u64 {
        self.open.as_ref().map_or(0, |o| o.2)
    }

    fn next_piece(&mut self) {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        self.open = None;
        let Some(dir) = &self.dir else { return };
        let path = dir.join(format!("{}-{}.{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed), self.kind));
        // Opened a second time for reading, not cloned: a clone shares its position with the writer, and on Windows reading
        // moves it, so saving a clip would send what's recorded next to the wrong place in the file.
        let opened = File::options().write(true).create_new(true).open(&path).and_then(|w| Ok((File::open(&path)?, w)));
        match opened {
            Ok((file, w)) => self.open = Some((Arc::new(Piece { path, file }), BufWriter::with_capacity(256 << 10, w), 0)),
            Err(e) => {
                tracing::warn!("recording kept in memory, {} could not be written: {e}", path.display());
                self.dir = None;
            }
        }
    }

    fn store(&mut self, data: Vec<u8>) -> Stored {
        if let Some((piece, w, at)) = &mut self.open {
            match w.write_all(&data) {
                Ok(()) => {
                    let s = Stored::File { piece: piece.clone(), at: *at, len: data.len() };
                    *at += data.len() as u64;
                    return s;
                }
                Err(e) => {
                    tracing::warn!("recording kept in memory from now on: {e}");
                    (self.open, self.dir) = (None, None);
                }
            }
        }
        Stored::Memory(data)
    }

    /// Makes everything written so far readable from the file.
    fn flush(&mut self) {
        if let Some((_, w, _)) = &mut self.open {
            if let Err(e) = w.flush() {
                tracing::warn!("recording kept in memory from now on: {e}");
                (self.open, self.dir) = (None, None);
            }
        }
    }
}

/// One source of stereo sound. Silence is simply a gap between packets.
struct Track {
    /// Where each packet starts, and its samples as little-endian 16-bit pairs.
    packets: VecDeque<(i64, Arc<Stored>)>,
    next: i64,
    spill: Spill,
}

impl Default for Track {
    fn default() -> Self {
        Self { packets: VecDeque::new(), next: 0, spill: Spill::new("pcm") }
    }
}

/// Stereo pairs in a packet of sound.
fn pairs(s: &Stored) -> i64 {
    s.len() as i64 / 4
}

/// A sound file is closed at this size, about 20 seconds, so the old ones go soon after the recording moves on.
const SOUND_PIECE: u64 = 4 << 20;
/// A picture file is closed after this many seconds, at a key frame.
const PICTURE_PIECE: i64 = 10;
/// Sound is mixed this many samples at a time when a clip is saved: ten seconds of stereo.
const SOUND_STRETCH: usize = (RATE * 2 * 10) as usize;

pub struct Buffer {
    pub start: i64,
    pub fps: i64,
    pub seconds: i64,
    /// Decoder setup, needed in front of the first frame of every clip.
    pub header: Vec<u8>,
    frames: VecDeque<Arc<Frame>>,
    tracks: [Track; 2],
    spill: Spill,
    /// The first frame in the picture file being filled.
    piece_from: i64,
    /// Where each recording going on started, or that's still being saved: nothing from the earliest on is let go.
    holds: Vec<i64>,
}

pub struct Clip {
    pub began: i64,
    fps: i64,
    header: Vec<u8>,
    frames: Vec<Arc<Frame>>,
    /// Frames before the moment the clip starts. A clip has to begin on a key frame, and there's one a second, so these
    /// are written to decode from but hidden from players, which makes the clip exactly as long as you asked.
    lead: usize,
    /// What was playing, then the microphone.
    sound: [Vec<(i64, Arc<Stored>)>; 2],
    /// How loud the microphone is in the mix: 1.0 as recorded.
    pub mic_volume: f32,
    first_sample: i64,
}

impl Buffer {
    pub fn new(start: i64, fps: i64, seconds: i64) -> Self {
        Self { start, fps, seconds, header: Vec::new(), frames: VecDeque::new(), tracks: Default::default(), spill: Spill::new("h264"), piece_from: 0, holds: Vec::new() }
    }

    /// Whether what's recorded goes to files rather than memory. A recording can run for hours, so it needs them.
    pub fn is_on_disk(&self) -> bool {
        self.spill.dir.is_some()
    }

    /// The newest frame's position.
    pub fn last_frame(&self) -> Option<i64> {
        self.frames.back().map(|f| f.n)
    }

    /// Keeps everything from frame `from` on, however long it gets, until `release(from)`.
    pub fn hold(&mut self, from: i64) {
        self.holds.push(from);
    }

    /// Lets go of one `hold(from)`. What it kept goes with the next key frame, unless another hold still needs it.
    pub fn release(&mut self, from: i64) {
        if let Some(i) = self.holds.iter().position(|h| *h == from) {
            self.holds.swap_remove(i);
        }
    }

    /// Lets go of everything, and of its files, unless a recording still needs it. For a buffer nothing will use again,
    /// while a thread that's stuck may hold on to it for good.
    pub fn abandon(&mut self) {
        if self.holds.is_empty() {
            self.frames.clear();
            self.tracks = Default::default();
            self.spill = Spill::new("h264");
        }
    }

    /// Keeps the recording in files in `dir` rather than in memory. If they can't be written it stays in memory.
    pub fn on_disk(mut self, dir: &Path) -> Self {
        match std::fs::create_dir_all(dir) {
            Ok(()) => {
                let [a, b] = &mut self.tracks;
                for s in [&mut self.spill, &mut a.spill, &mut b.spill] {
                    s.dir = Some(dir.to_path_buf());
                }
            }
            Err(e) => tracing::warn!("recording kept in memory, {} could not be made: {e}", dir.display()),
        }
        self
    }

    fn sample_at(&self, n: i64) -> i64 {
        n * RATE / self.fps
    }

    pub fn push_frame(&mut self, mut frame: Frame) {
        let oldest = frame.n - self.seconds * self.fps;
        let (key, oldest) = (frame.key, self.holds.iter().fold(oldest, |o, h| o.min(*h)));
        if key && self.spill.dir.is_some() && (self.spill.open.is_none() || frame.n - self.piece_from >= PICTURE_PIECE * self.fps) {
            self.spill.next_piece();
            self.piece_from = frame.n;
        }
        if let Stored::Memory(data) = frame.data {
            frame.data = self.spill.store(data);
        }
        self.frames.push_back(Arc::new(frame));
        if !key {
            return;
        }
        // A clip can only begin on a key frame, so drop up to the last one that is already old enough.
        if let Some(cut) = self.frames.iter().rposition(|f| f.key && f.n <= oldest) {
            self.frames.drain(..cut);
        }
        let from = self.frames.front().map_or(0, |f| self.sample_at(f.n));
        for t in &mut self.tracks {
            while t.packets.front().is_some_and(|(at, s)| at + pairs(s) <= from) {
                t.packets.pop_front();
            }
        }
    }

    /// Adds interleaved stereo captured at `time`. Timestamps wobble by a few milliseconds, so packets that nearly touch are joined
    /// exactly, and only a real gap or a drifting clock moves the position.
    pub fn push_sound(&mut self, track: usize, time: i64, samples: Vec<i16>) {
        let at = (time - self.start) * (RATE / 1000) / (SECOND / 1000);
        let t = &mut self.tracks[track];
        let at = if (at - t.next).abs() < RATE / 33 { t.next } else { at.max(t.next) };
        t.next = at + samples.len() as i64 / 2;
        if at >= 0 {
            if t.spill.dir.is_some() && (t.spill.open.is_none() || t.spill.filled() >= SOUND_PIECE) {
                t.spill.next_piece();
            }
            let bytes = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
            t.packets.push_back((at, Arc::new(t.spill.store(bytes))));
        }
    }

    pub fn held(&self) -> f64 {
        match (self.frames.front(), self.frames.back()) {
            (Some(a), Some(b)) => (b.n - a.n + 1) as f64 / self.fps as f64,
            _ => 0.0,
        }
    }

    /// Bytes held in memory, then on disk.
    pub fn bytes(&self) -> (usize, usize) {
        let all = self.frames.iter().map(|f| &f.data).chain(self.tracks.iter().flat_map(|t| t.packets.iter().map(|(_, s)| &**s)));
        all.fold((0, 0), |(m, d), s| (m + s.in_memory(), d + s.len() - s.in_memory()))
    }

    /// The bytes recorded from frame `from` on, picture and sound: how big a recording that started there is so far.
    pub fn bytes_since(&self, from: i64) -> usize {
        let start = self.frames.partition_point(|f| f.n < from);
        let picture: usize = self.frames.range(start..).map(|f| f.data.len()).sum();
        let first = self.sample_at(from);
        let sound: usize = self.tracks.iter().flat_map(|t| t.packets.iter().filter(|(at, s)| at + pairs(s) > first)).map(|(_, s)| s.len()).sum();
        picture + sound
    }

    /// Exactly the last `seconds`, or everything there is. Cheap: the pictures and sound are shared, not copied.
    pub fn take(&mut self, seconds: i64) -> Option<Clip> {
        let last = self.frames.back()?.n;
        self.take_since(last + 1 - seconds.min(self.seconds) * self.fps)
    }

    /// Everything from frame `want` on, or from the oldest frame held if that's later. Starts exactly at `want`, as `take` does.
    pub fn take_since(&mut self, want: i64) -> Option<Clip> {
        self.spill.flush();
        self.tracks.iter_mut().for_each(|t| t.spill.flush());
        let keys = || self.frames.iter().enumerate().filter(|(_, f)| f.key);
        let from = keys().filter(|(_, f)| f.n <= want).last().or_else(|| keys().next())?.0;
        let frames: Vec<_> = self.frames.iter().skip(from).cloned().collect();
        let lead = frames.iter().take_while(|f| f.n < want).count();
        let shown = frames.get(lead)?.n;
        Some(Clip {
            began: self.start + shown * SECOND / self.fps,
            first_sample: self.sample_at(shown),
            lead,
            fps: self.fps,
            header: self.header.clone(),
            sound: [0, 1].map(|i| self.tracks[i].packets.iter().cloned().collect()),
            mic_volume: 1.0,
            frames,
        })
    }
}

impl Clip {
    /// How long it plays for, not counting the frames before its start.
    pub fn seconds(&self) -> f64 {
        (self.frames.len() - self.lead) as f64 / self.fps as f64
    }

    /// Writes the picture as it was recorded, frame by frame, so a long clip is never copied in memory first.
    fn write_picture(&self, out: &mut impl Write) -> std::io::Result<()> {
        out.write_all(&self.header)?;
        let mut scratch = Vec::new();
        for f in &self.frames {
            out.write_all(f.data.read(&mut scratch)?)?;
        }
        out.flush()
    }

    /// Samples, left and right counted separately, in the one stereo track that's exactly as long as the picture that plays.
    fn sound_len(&self) -> usize {
        ((self.frames.len() - self.lead) as i64 * RATE / self.fps * 2) as usize
    }

    /// Every source mixed into one stereo track that is exactly as long as the picture that plays.
    #[cfg(test)]
    pub(super) fn mix(&self) -> std::io::Result<Vec<i16>> {
        let mut out = vec![0i16; self.sound_len()];
        self.mix_into(&mut out, 0, &mut Vec::new())?;
        Ok(out)
    }

    /// Mixes the stretch of sound that starts `from` samples into the clip into `out`, which must start silent.
    fn mix_into(&self, out: &mut [i16], from: usize, scratch: &mut Vec<u8>) -> std::io::Result<()> {
        let (len, from) = (out.len() as i64, from as i64);
        for (track, packets) in self.sound.iter().enumerate() {
            let gain = if track == 1 { self.mic_volume } else { 1.0 };
            // Packets are in order and don't overlap, so the first that reaches this stretch is found by halving.
            let first = packets.partition_point(|(at, s)| (at + pairs(s) - self.first_sample) * 2 <= from);
            for (at, stored) in &packets[first..] {
                let offset = (at - self.first_sample) * 2 - from;
                if offset >= len {
                    break; // this and everything after it is past the end of the stretch
                }
                let samples = stored.read(scratch)?.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]));
                let (skip, to) = ((-offset).max(0) as usize, offset.max(0) as usize);
                for (o, s) in out.iter_mut().skip(to).zip(samples.skip(skip)) {
                    let s = if gain == 1.0 { s } else { (f32::from(s) * gain).clamp(-32768.0, 32767.0) as i16 };
                    *o = o.saturating_add(s);
                }
            }
        }
        Ok(())
    }

    /// Writes the mixed sound a stretch at a time, so an hour of it doesn't have to fit in memory at once.
    fn write_sound(&self, path: &Path, stretch: usize) -> std::io::Result<()> {
        let (total, mut scratch) = (self.sound_len(), Vec::new());
        let mut out = BufWriter::with_capacity(1 << 20, File::create(path)?);
        let mut part = vec![0i16; stretch.min(total)];
        for from in (0..total).step_by(stretch.max(1)) {
            let part = &mut part[..stretch.min(total - from)];
            part.fill(0);
            self.mix_into(part, from, &mut scratch)?;
            out.write_all(&part.iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<u8>>())?;
        }
        out.flush()
    }

    /// Writes the clip as an MP4. The picture is copied as it was recorded, so this is quick and loses nothing.
    pub fn save(&self, tools: &Tools, scratch: &Path, dest: &Path, title: &str, window: bool, began: chrono::DateTime<chrono::Utc>) -> Result<()> {
        if self.frames.is_empty() {
            bail!("nothing has been recorded yet");
        }
        std::fs::create_dir_all(scratch)?;
        let sound = scratch.join("sound.pcm");
        let part = dest.with_extension("part.mp4");
        let result = (|| {
            // The picture goes straight to FFmpeg, so a long recording isn't copied to another file on the way.
            let mut c = media::command(&tools.ffmpeg);
            c.args(["-v", "error", "-y", "-framerate", &self.fps.to_string(), "-f", "h264", "-i", "pipe:0"]);
            if self.sound.iter().any(|t| !t.is_empty()) {
                self.write_sound(&sound, SOUND_STRETCH).context("there was no room to write the clip")?;
                c.args(["-f", "s16le", "-ar", &RATE.to_string(), "-ac", "2", "-i"]).arg(&sound);
                c.args(["-c:a", "aac", "-b:a", "192k"]);
            }
            // The frames before the start go before zero, so the MP4 marks them to decode from but not to show. Then say which
            // colours these are, so every player shows them as they were on screen.
            let lead = if self.lead > 0 { format!("setts=pts=PTS-{0}/({1}*TB):dts=DTS-{0}/({1}*TB),", self.lead, self.fps) } else { String::new() };
            let filters = format!("{lead}h264_metadata=video_full_range_flag=0:colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1");
            c.args(["-c:v", "copy", "-bsf:v", &filters]);
            c.args(["-movflags", "+faststart", "-metadata", &format!("creation_time={}", began.format("%Y-%m-%dT%H:%M:%S%.3fZ"))]);
            if window {
                c.args(["-metadata", &format!("title={title}"), "-metadata", &format!("artist={RECORDER}")]);
            }
            c.arg(&part);
            // Copying, not encoding, so far faster than it plays: this only stops a stuck FFmpeg, even for hours of recording.
            let allowed = std::time::Duration::from_secs_f64(self.seconds().max(120.0));
            media::run_feeding(c, allowed, |input| self.write_picture(&mut BufWriter::with_capacity(1 << 20, input)))
                .context("the clip could not be written")?;
            std::fs::rename(&part, dest).context("the clip could not be saved in your clips folder")
        })();
        let _ = std::fs::remove_file(&sound);
        if result.is_err() {
            let _ = std::fs::remove_file(&part); // only ever our own unfinished file
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(seconds: i64, recorded: i64) -> Buffer {
        let mut b = Buffer::new(0, 60, seconds);
        (0..recorded * 60).for_each(|n| b.push_frame(Frame { n, key: n % 60 == 0, data: vec![0; 10].into() }));
        b
    }

    #[test]
    fn keeps_the_last_seconds_and_starts_on_a_key_frame() {
        let mut b = filled(5, 60);
        assert!((5.0..=7.0).contains(&b.held()), "{}", b.held());
        let c = b.take(5).unwrap();
        assert!(c.frames[0].key && c.seconds() == 5.0);
        assert_eq!(filled(30, 4).take(30).unwrap().seconds(), 4.0); // asked for more than there is
        assert!(Buffer::new(0, 60, 5).take(5).is_none());
    }

    #[test]
    fn each_hotkey_takes_its_own_length_from_the_same_recording() {
        let mut b = filled(120, 200);
        for (asked, plays) in [(15, 15.0), (30, 30.0), (60, 60.0), (120, 120.0), (300, 120.0)] {
            let c = b.take(asked).unwrap();
            assert!(c.frames[0].key && c.seconds() == plays, "{asked}: {}", c.seconds());
        }
    }

    #[test]
    fn a_clip_is_exactly_as_long_as_asked_wherever_the_key_frames_fall() {
        // Pressed 0.4 s after a key frame: the clip decodes from the key frame before, and hides what comes before its start.
        let mut b = Buffer::new(0, 60, 30);
        (0..(40 * 60 + 24)).for_each(|n| b.push_frame(Frame { n, key: n % 60 == 0, data: vec![0; 10].into() }));
        let c = b.take(30).unwrap();
        assert!(c.frames[0].key);
        assert_eq!((c.lead, c.seconds()), (24, 30.0)); // 0.4 s of frames before the start
        assert_eq!(c.began, (40 * 60 + 24 - 30 * 60) * SECOND / 60);
        assert_eq!(c.mix().unwrap().len(), 30 * 48_000 * 2);
    }

    #[test]
    fn sound_lands_where_it_was_heard() {
        let mut b = filled(5, 3);
        let ms = SECOND / 1000;
        b.push_sound(0, 1000 * ms, vec![100; 960]); // 10 ms at one second
        b.push_sound(0, 1012 * ms, vec![200; 960]); // two milliseconds late: joined on
        b.push_sound(0, 2000 * ms, vec![300; 960]); // after a silence
        b.push_sound(1, 2000 * ms, vec![i16::MAX; 960]); // the microphone, too loud to add
        let m = b.take(5).unwrap().mix().unwrap();
        assert_eq!(m.len(), 3 * 48_000 * 2);
        let at = |ms: usize| m[ms * 96 + 2];
        assert_eq!((at(999), at(1005), at(1015), at(1021), at(2005), at(2011)), (0, 100, 200, 0, i16::MAX, 0));
    }

    #[test]
    fn the_microphone_can_be_turned_up_or_down() {
        let mut b = filled(5, 3);
        b.push_sound(0, SECOND, vec![1000; 960]);
        b.push_sound(1, SECOND, vec![3000; 960]);
        let mut c = b.take(5).unwrap();
        let at_one_second = |c: &Clip| c.mix().unwrap()[48_000 * 2 + 10];
        assert_eq!(at_one_second(&c), 4000);
        c.mic_volume = 2.0;
        assert_eq!(at_one_second(&c), 7000);
        c.mic_volume = 20.0; // far too loud: held at the top rather than wrapping round
        assert_eq!(at_one_second(&c), i16::MAX);
    }

    #[test]
    fn a_recording_keeps_everything_from_where_it_started() {
        // 30 seconds kept for clips; a recording starts 10.5 s in and runs for two minutes.
        let mut b = Buffer::new(0, 60, 30);
        let push = |b: &mut Buffer, frames: std::ops::Range<i64>| frames.for_each(|n| b.push_frame(Frame { n, key: n % 60 == 0, data: vec![0; 10].into() }));
        push(&mut b, 0..630);
        b.hold(629);
        push(&mut b, 630..(630 + 120 * 60));
        assert!(b.held() > 120.0, "{}", b.held());
        let c = b.take_since(629).unwrap();
        assert!(c.frames[0].key);
        assert_eq!((c.lead, c.seconds()), (29, 120.0 + 1.0 / 60.0));
        assert_eq!(b.bytes_since(629), (120 * 60 + 1) * 10); // ten bytes a frame in this test, and no sound
        // Clips still work while it records, and once it stops the buffer goes back to its usual length.
        assert_eq!(b.take(30).unwrap().seconds(), 30.0);
        // A second recording starts before the first is let go; only once both are does the buffer shrink back.
        b.hold(630 + 60 * 60);
        b.release(629);
        push(&mut b, (630 + 120 * 60)..(630 + 121 * 60));
        assert!((61.0..63.0).contains(&b.held()), "{}", b.held());
        b.release(630 + 60 * 60);
        push(&mut b, (630 + 121 * 60)..(630 + 122 * 60));
        assert!(b.held() <= 31.0, "{}", b.held());
    }

    #[test]
    fn a_recording_that_starts_and_stops_at_once_is_one_frame_not_a_crash() {
        let mut b = filled(5, 3);
        let last = b.last_frame().unwrap();
        assert_eq!(b.take_since(last).unwrap().seconds(), 1.0 / 60.0);
        assert!(b.take_since(last + 1).is_none());
    }

    #[test]
    fn sound_written_in_stretches_is_the_same_as_mixed_at_once() {
        let mut b = filled(10, 9);
        let ms = SECOND / 1000;
        for (track, at, level) in [(0, 500, 100), (0, 1990, 200), (1, 2000, 300), (0, 4010, -400), (1, 7990, 500)] {
            b.push_sound(track, at * ms, vec![level; 4800]); // 50 ms each, some across the stretches' edges
        }
        let mut c = b.take(8).unwrap();
        c.mic_volume = 1.5;
        let whole = c.mix().unwrap();
        let path = std::env::temp_dir().join(format!("megan-sound-{}.pcm", std::process::id()));
        for stretch in [96_000, 7, whole.len(), whole.len() + 5] {
            c.write_sound(&path, stretch).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            let written: Vec<i16> = bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
            assert!(written == whole, "differs with stretches of {stretch}");
        }
        assert!(whole.iter().any(|&s| s == 450) && whole.iter().any(|&s| s == -400));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    #[ignore = "needs FFmpeg"]
    fn a_saved_clip_has_all_its_picture_and_sound() {
        let tools = media::find_tools(None).expect("FFmpeg");
        let dir = std::env::temp_dir().join(format!("megan-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Six seconds of picture at 60 frames a second with a key frame every second, the way the recorder makes it.
        let stream = dir.join("stream.h264");
        let mut c = media::command(&tools.ffmpeg);
        c.args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=320x180:r=60:d=6", "-c:v", "libx264", "-g", "60", "-sc_threshold", "0", "-f", "h264"]).arg(&stream);
        media::run(c, std::time::Duration::from_secs(60)).unwrap();
        let bytes = std::fs::read(&stream).unwrap();
        // Cut into 360 frames' worth. FFmpeg reads the stream as a whole, so where the cuts fall doesn't matter.
        let mut b = Buffer::new(0, 60, 10).on_disk(&dir.join("recording"));
        for (n, part) in bytes.chunks(bytes.len().div_ceil(360)).enumerate() {
            b.push_frame(Frame { n: n as i64, key: n % 60 == 0, data: part.to_vec().into() });
        }
        b.push_sound(0, SECOND, vec![1000; 48_000 * 2]); // a second of sound, one second in
        let clip = b.take(6).unwrap();
        assert_eq!(clip.seconds(), 6.0);
        let dest = dir.join("clip.mp4");
        clip.save(&tools, &dir.join("scratch"), &dest, "Test", true, chrono::Utc::now()).unwrap();
        let p = media::probe(&tools, &dest).unwrap();
        assert!((p.duration - 6.0).abs() < 0.05, "{}", p.duration);
        assert_eq!((p.width, p.height, p.audio_tracks), (320, 180, 1));
        assert!(!dir.join("scratch").join("sound.pcm").exists(), "the scratch sound is cleaned up");
        drop((clip, b));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn saving_a_clip_leaves_the_recording_after_it_whole() {
        let dir = std::env::temp_dir().join(format!("megan-buffer-{}", std::process::id()));
        let mut b = Buffer::new(0, 10, 100).on_disk(&dir);
        let data = |n: i64| vec![n as u8; 150_000 + n as usize]; // enough that some reaches the file between taking and reading
        let (mut wrong, mut taken) = (Vec::new(), None::<(i64, Clip)>);
        for n in 0..60 {
            b.push_frame(Frame { n, key: n % 10 == 0, data: data(n).into() });
            b.push_sound(0, n * SECOND / 10, vec![n as i16; 9600]);
            // Each clip is read back a few frames after it's taken, as the recording carries on into the same files.
            if n % 7 == 3 {
                if let Some((last, clip)) = taken.take() {
                    let mut picture = Vec::new();
                    let read = clip.write_picture(&mut picture);
                    let sound = clip.mix().map(|s| s.chunks(9600).enumerate().all(|(i, c)| c.iter().all(|v| *v == i as i16)));
                    if read.is_err() || picture != (0..=last).flat_map(data).collect::<Vec<u8>>() || !matches!(sound, Ok(true)) {
                        wrong.push(last);
                    }
                }
            }
            if n % 7 == 6 {
                taken = b.take(100).map(|c| (n, c));
            }
        }
        drop(taken);
        drop(b);
        let _ = std::fs::remove_dir_all(&dir); // only ever this test's own files
        assert!(wrong.is_empty(), "clips taken at frames {wrong:?} didn't hold what was recorded");
    }
}

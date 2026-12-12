//! The last stretch of picture and sound, kept in memory until you ask for a clip of it.
use crate::media::{self, Tools};
use anyhow::{bail, Context, Result};
use std::collections::VecDeque;
use std::path::Path;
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
    pub data: Vec<u8>,
}

/// One source of stereo sound. Silence is simply a gap between packets.
#[derive(Default)]
struct Track {
    packets: VecDeque<(i64, Arc<Vec<i16>>)>,
    next: i64,
}

pub struct Buffer {
    pub start: i64,
    pub fps: i64,
    pub seconds: i64,
    /// Decoder setup, needed in front of the first frame of every clip.
    pub header: Vec<u8>,
    frames: VecDeque<Arc<Frame>>,
    tracks: [Track; 2],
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
    sound: [Vec<(i64, Arc<Vec<i16>>)>; 2],
    /// How loud the microphone is in the mix: 1.0 as recorded.
    pub mic_volume: f32,
    first_sample: i64,
}

impl Buffer {
    pub fn new(start: i64, fps: i64, seconds: i64) -> Self {
        Self { start, fps, seconds, header: Vec::new(), frames: VecDeque::new(), tracks: Default::default() }
    }

    fn sample_at(&self, n: i64) -> i64 {
        n * RATE / self.fps
    }

    pub fn push_frame(&mut self, frame: Frame) {
        let (key, oldest) = (frame.key, frame.n - self.seconds * self.fps);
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
            while t.packets.front().is_some_and(|(at, s)| at + s.len() as i64 / 2 <= from) {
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
            t.packets.push_back((at, Arc::new(samples)));
        }
    }

    pub fn held(&self) -> f64 {
        match (self.frames.front(), self.frames.back()) {
            (Some(a), Some(b)) => (b.n - a.n + 1) as f64 / self.fps as f64,
            _ => 0.0,
        }
    }

    pub fn bytes(&self) -> usize {
        self.frames.iter().map(|f| f.data.len()).sum::<usize>()
            + self.tracks.iter().flat_map(|t| &t.packets).map(|(_, s)| s.len() * 2).sum::<usize>()
    }

    /// Exactly the last `seconds`, or everything there is. Cheap: the pictures and sound are shared, not copied.
    pub fn take(&self, seconds: i64) -> Option<Clip> {
        let last = self.frames.back()?.n;
        let want = last + 1 - seconds.min(self.seconds) * self.fps;
        let keys = || self.frames.iter().enumerate().filter(|(_, f)| f.key);
        let from = keys().filter(|(_, f)| f.n <= want).last().or_else(|| keys().next())?.0;
        let frames: Vec<_> = self.frames.iter().skip(from).cloned().collect();
        let lead = frames.iter().take_while(|f| f.n < want).count();
        let shown = frames[lead].n;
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

    /// Writes the picture straight from memory to the file, frame by frame, so a long clip isn't copied first.
    fn write_picture(&self, path: &Path) -> std::io::Result<()> {
        use std::io::Write;
        let mut out = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(path)?);
        out.write_all(&self.header)?;
        for f in &self.frames {
            out.write_all(&f.data)?;
        }
        out.flush()
    }

    /// Every source mixed into one stereo track that is exactly as long as the picture that plays.
    pub(super) fn mix(&self) -> Vec<i16> {
        let len = ((self.frames.len() - self.lead) as i64 * RATE / self.fps * 2) as usize;
        let mut out = vec![0i16; len];
        for (track, packets) in self.sound.iter().enumerate() {
            let gain = if track == 1 { self.mic_volume } else { 1.0 };
            for (at, samples) in packets {
                let offset = (at - self.first_sample) * 2;
                let (skip, to) = ((-offset).max(0) as usize, offset.max(0) as usize);
                for (o, s) in out.iter_mut().skip(to).zip(samples.iter().skip(skip)) {
                    let s = if gain == 1.0 { *s } else { (f32::from(*s) * gain).clamp(-32768.0, 32767.0) as i16 };
                    *o = o.saturating_add(s);
                }
            }
        }
        out
    }

    /// Writes the clip as an MP4. The picture is copied as it was recorded, so this is quick and loses nothing.
    pub fn save(&self, tools: &Tools, scratch: &Path, dest: &Path, title: &str, window: bool, began: chrono::DateTime<chrono::Utc>) -> Result<()> {
        if self.frames.is_empty() {
            bail!("nothing has been recorded yet");
        }
        std::fs::create_dir_all(scratch)?;
        let (video, sound) = (scratch.join("picture.h264"), scratch.join("sound.pcm"));
        let part = dest.with_extension("part.mp4");
        let result = (|| {
            self.write_picture(&video).context("there was no room to write the clip")?;
            let mut c = media::command(&tools.ffmpeg);
            c.args(["-v", "error", "-nostdin", "-y", "-framerate", &self.fps.to_string(), "-f", "h264", "-i"]).arg(&video);
            if self.sound.iter().any(|t| !t.is_empty()) {
                std::fs::write(&sound, self.mix().iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<u8>>())?;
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
            media::run(c, std::time::Duration::from_secs(120)).context("the clip could not be written")?;
            std::fs::rename(&part, dest).context("the clip could not be saved in your clips folder")
        })();
        let _ = std::fs::remove_file(&video);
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
        (0..recorded * 60).for_each(|n| b.push_frame(Frame { n, key: n % 60 == 0, data: vec![0; 10] }));
        b
    }

    #[test]
    fn keeps_the_last_seconds_and_starts_on_a_key_frame() {
        let b = filled(5, 60);
        assert!((5.0..=7.0).contains(&b.held()), "{}", b.held());
        let c = b.take(5).unwrap();
        assert!(c.frames[0].key && c.seconds() == 5.0);
        assert_eq!(filled(30, 4).take(30).unwrap().seconds(), 4.0); // asked for more than there is
        assert!(Buffer::new(0, 60, 5).take(5).is_none());
    }

    #[test]
    fn each_hotkey_takes_its_own_length_from_the_same_recording() {
        let b = filled(120, 200);
        for (asked, plays) in [(15, 15.0), (30, 30.0), (60, 60.0), (120, 120.0), (300, 120.0)] {
            let c = b.take(asked).unwrap();
            assert!(c.frames[0].key && c.seconds() == plays, "{asked}: {}", c.seconds());
        }
    }

    #[test]
    fn a_clip_is_exactly_as_long_as_asked_wherever_the_key_frames_fall() {
        // Pressed 0.4 s after a key frame: the clip decodes from the key frame before, and hides what comes before its start.
        let mut b = Buffer::new(0, 60, 30);
        (0..(40 * 60 + 24)).for_each(|n| b.push_frame(Frame { n, key: n % 60 == 0, data: vec![0; 10] }));
        let c = b.take(30).unwrap();
        assert!(c.frames[0].key);
        assert_eq!((c.lead, c.seconds()), (24, 30.0)); // 0.4 s of frames before the start
        assert_eq!(c.began, (40 * 60 + 24 - 30 * 60) * SECOND / 60);
        assert_eq!(c.mix().len(), 30 * 48_000 * 2);
    }

    #[test]
    fn sound_lands_where_it_was_heard() {
        let mut b = filled(5, 3);
        let ms = SECOND / 1000;
        b.push_sound(0, 1000 * ms, vec![100; 960]); // 10 ms at one second
        b.push_sound(0, 1012 * ms, vec![200; 960]); // two milliseconds late: joined on
        b.push_sound(0, 2000 * ms, vec![300; 960]); // after a silence
        b.push_sound(1, 2000 * ms, vec![i16::MAX; 960]); // the microphone, too loud to add
        let m = b.take(5).unwrap().mix();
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
        let at_one_second = |c: &Clip| c.mix()[48_000 * 2 + 10];
        assert_eq!(at_one_second(&c), 4000);
        c.mic_volume = 2.0;
        assert_eq!(at_one_second(&c), 7000);
        c.mic_volume = 20.0; // far too loud: held at the top rather than wrapping round
        assert_eq!(at_one_second(&c), i16::MAX);
    }
}

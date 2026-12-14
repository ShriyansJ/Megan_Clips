//! Listening for the phrase with the speech recognition built into Windows, while keeping the last few seconds of the
//! same microphone so the phrase can be checked against your voice.
use super::fbank::RATE;
use super::PHRASE;
use crate::recorder::audio;
use anyhow::{anyhow, bail, Result};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;
use windows_collections::IIterable;
use wasapi::{Direction, SampleType, StreamMode, WaveFormat};
use windows::{
    core::HSTRING,
    Foundation::{TimeSpan, TypedEventHandler},
    Globalization::Language,
    Media::SpeechRecognition::{
        SpeechContinuousRecognitionCompletedEventArgs, SpeechContinuousRecognitionResultGeneratedEventArgs, SpeechContinuousRecognitionSession,
        SpeechRecognitionConfidence, SpeechRecognitionListConstraint, SpeechRecognitionResultStatus, SpeechRecognizer,
    },
};

/// Seconds of microphone kept, more than any phrase takes.
const KEEP: usize = 8;
/// FILETIME ticks: 100 ns.
const TICK: i64 = 10_000_000;

/// The phrase was heard: when it began and how long it took, in FILETIME ticks.
pub enum Heard {
    Phrase { start: i64, duration: i64 },
    /// Windows stopped listening by itself.
    Ended,
}

pub struct Ears {
    recognizer: SpeechRecognizer,
    session: SpeechContinuousRecognitionSession,
    pub heard: Receiver<Heard>,
}

/// English speech recognition, listening only for the phrase.
pub fn ears() -> Result<Ears> {
    let supported = SpeechRecognizer::SupportedGrammarLanguages()?;
    let tags: Vec<String> = (0..supported.Size()?).filter_map(|i| supported.GetAt(i).and_then(|l| l.LanguageTag()).ok()).map(|t| t.to_string()).collect();
    let preferred = ["en-US", "en-GB", "en-AU", "en-CA", "en-IN"];
    let tag = preferred.iter().map(|p| p.to_string()).find(|p| tags.iter().any(|t| t.eq_ignore_ascii_case(p)));
    let tag = tag.or_else(|| tags.iter().find(|t| t.to_lowercase().starts_with("en-")).cloned());
    let Some(tag) = tag else {
        bail!("Windows' English speech recognition isn't installed. Add English in Windows Settings > Time & language > Language & region, with Speech recognition ticked");
    };
    let recognizer = SpeechRecognizer::Create(&Language::CreateLanguage(&HSTRING::from(tag))?)?;
    let phrases = IIterable::<HSTRING>::from(vec![HSTRING::from(PHRASE)]);
    recognizer.Constraints()?.Append(&SpeechRecognitionListConstraint::Create(&phrases)?)?;
    let compiled = recognizer.CompileConstraintsAsync()?.join()?;
    if compiled.Status()? != SpeechRecognitionResultStatus::Success {
        bail!("Windows' speech recognition couldn't be set up ({:?})", compiled.Status()?);
    }
    let session = recognizer.ContinuousRecognitionSession()?;
    // Otherwise it stops after a while with nothing said.
    session.SetAutoStopSilenceTimeout(TimeSpan { Duration: 24 * 3600 * TICK })?;
    let (tx, heard) = mpsc::channel();
    let send = tx.clone();
    session.ResultGenerated(&TypedEventHandler::<SpeechContinuousRecognitionSession, SpeechContinuousRecognitionResultGeneratedEventArgs>::new(move |_, args| {
        let result = args.ok()?.Result()?;
        let sure = matches!(result.Confidence()?, SpeechRecognitionConfidence::High | SpeechRecognitionConfidence::Medium);
        tracing::debug!("voice: heard {:?} ({:?}, {:.2})", result.Text()?.to_string(), result.Confidence()?, result.RawConfidence().unwrap_or(0.0));
        if result.Status()? == SpeechRecognitionResultStatus::Success && sure {
            let _ = send.send(Heard::Phrase { start: result.PhraseStartTime()?.UniversalTime, duration: result.PhraseDuration()?.Duration });
        }
        Ok(())
    }))?;
    session.Completed(&TypedEventHandler::<SpeechContinuousRecognitionSession, SpeechContinuousRecognitionCompletedEventArgs>::new(move |_, args| {
        tracing::info!("voice: Windows stopped listening ({:?})", args.ok()?.Status()?);
        let _ = tx.send(Heard::Ended);
        Ok(())
    }))?;
    session.StartAsync()?.join().map_err(|e| match e.code().0 as u32 {
        0x8004_5509 => anyhow!("Windows' speech privacy setting is off. Turn on Online speech recognition in Windows Settings > Privacy & security > Speech"),
        _ => anyhow!("Windows' speech recognition couldn't start: {}", e.message()),
    })?;
    Ok(Ears { recognizer, session, heard })
}

impl Drop for Ears {
    fn drop(&mut self) {
        let _ = self.session.StopAsync().and_then(|a| a.join());
        let _ = &self.recognizer;
    }
}

/// Now, as Windows' speech recognition gives times: 100 ns ticks since 1601.
pub fn ticks_now() -> i64 {
    let since_1970 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    (since_1970.as_nanos() / 100) as i64 + 116_444_736_000_000_000
}

/// The last few seconds of Windows' default microphone, the one its speech recognition listens to, at 16 kHz.
pub struct Mic {
    client: wasapi::AudioClient,
    capture: wasapi::AudioCaptureClient,
    event: wasapi::Handle,
    samples: VecDeque<f32>,
    /// When the newest sample was heard.
    end: i64,
}

impl Mic {
    pub fn open() -> Result<Self> {
        let fail = |e: wasapi::WasapiError| anyhow!("{e}");
        let (mut client, _) = audio::client(&audio::Source::Microphone(None))?;
        let format = WaveFormat::new(16, 16, SampleType::Int, RATE, 1, None);
        client.initialize_client(&format, Direction::Capture, StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 2_000_000 }, None).map_err(fail)?;
        let event = client.set_get_eventhandle().map_err(fail)?;
        let capture = client.get_audiocaptureclient().map_err(fail)?;
        client.start_stream().map_err(fail)?;
        Ok(Self { client, capture, event, samples: VecDeque::with_capacity(KEEP * RATE), end: ticks_now() })
    }

    /// Takes in whatever has arrived, waiting up to `wait` for it.
    pub fn pump(&mut self, wait: Duration) -> Result<()> {
        let fail = |e: wasapi::WasapiError| anyhow!("{e}");
        let _ = self.event.wait_for_event(wait.as_millis() as u32);
        let mut bytes = VecDeque::new();
        while self.capture.get_next_packet_size().map_err(fail)?.unwrap_or(0) > 0 {
            bytes.clear();
            let info = self.capture.read_from_device_to_deque(&mut bytes).map_err(fail)?;
            let n = bytes.len() / 2;
            if info.flags.silent {
                self.samples.extend(std::iter::repeat_n(0.0, n));
            } else {
                self.samples.extend(bytes.make_contiguous().chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]]))));
            }
            self.end = ticks_now();
        }
        let extra = self.samples.len().saturating_sub(KEEP * RATE);
        self.samples.drain(..extra);
        Ok(())
    }

    /// What the microphone heard from `start` for `duration`, with a little either side.
    pub fn phrase(&self, start: i64, duration: i64) -> Vec<f32> {
        let len = self.samples.len() as i64;
        let at = |t: i64| len - (self.end - t) * RATE as i64 / TICK;
        let pad = TICK / 4;
        let (mut a, b) = (at(start - pad).clamp(0, len), at(start + duration + pad).clamp(0, len));
        if b - a < RATE as i64 / 2 {
            // Times that make no sense: the phrase has only just ended, so take its length from the end.
            a = (len - (duration + 3 * pad) * RATE as i64 / TICK).clamp(0, len);
            return self.samples.range(a as usize..).copied().collect();
        }
        self.samples.range(a as usize..b as usize).copied().collect()
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        let _ = self.client.stop_stream();
    }
}

/// Loud enough to be someone speaking, not a muted or unplugged microphone.
pub fn audible(samples: &[f32]) -> bool {
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt();
    rms > 60.0
}

/// Keeps going until `stop`, calling `started` once it's listening and `heard` with the audio of each time the phrase is
/// heard.
pub fn run(stop: &AtomicBool, started: impl FnOnce(), mut heard: impl FnMut(Vec<f32>)) -> Result<()> {
    let _ = wasapi::initialize_mta();
    let ears = ears()?;
    let mut mic = Mic::open()?;
    started();
    while !stop.load(Ordering::Relaxed) {
        mic.pump(Duration::from_millis(100))?;
        match ears.heard.try_recv() {
            Ok(Heard::Phrase { start, duration }) => {
                mic.pump(Duration::ZERO)?; // the very end of it
                heard(mic.phrase(start, duration));
            }
            Ok(Heard::Ended) => bail!("Windows stopped listening"),
            Err(_) => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uses this PC's microphone and speech recognition for a couple of seconds.
    #[test]
    #[ignore]
    fn windows_starts_listening() {
        let _ = wasapi::initialize_mta();
        let ears = ears().unwrap();
        let mut mic = Mic::open().unwrap();
        let until = std::time::Instant::now() + Duration::from_secs(2);
        while std::time::Instant::now() < until {
            mic.pump(Duration::from_millis(100)).unwrap();
        }
        assert!(mic.samples.len() > RATE, "{} samples", mic.samples.len());
        assert!(matches!(ears.heard.try_recv(), Err(_) | Ok(Heard::Phrase { .. })));
        let end = mic.end;
        assert_eq!(mic.phrase(end - TICK, TICK / 2).len(), RATE / 2 + RATE / 2, "a phrase half a second long, a quarter either side");
    }
}

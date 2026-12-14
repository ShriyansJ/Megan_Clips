//! Telling voices apart: WeSpeaker's ResNet34, trained on VoxCeleb, turns a phrase into 256 numbers that are close
//! together for the same person and far apart for different people. It runs on the processor in a few hundredths of a
//! second, and is downloaded once (about 26 MB) the first time voice clipping is turned on.
use super::fbank::{fbank, BANDS};
use crate::ai::{clip::environment, model::fetch};
use anyhow::{anyhow, bail, Context, Result};
use ort::{session::Session, value::Tensor};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const FILE: &str = "wespeaker_en_voxceleb_resnet34_LM.onnx";
const URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/wespeaker_en_voxceleb_resnet34_LM.onnx";
pub const SIZE: u64 = 26_530_589;
const SHA: &str = "ce2c5db3fb2c438f1d58de35577c951bc27ea0d41ef74968de4a480a1a59e39b";

/// How alike a phrase must be to the voice it learned. Tried on five synthetic voices saying the same words: the same
/// voice, faster or slower and with noise added, scored 0.83 or more; other voices 0.62 at most, 0.45 on average.
/// Real people differ more than voices from one synthesiser do, so this leans towards letting you through.
pub const MATCH: f32 = 0.7;

pub fn path(data: &Path) -> PathBuf {
    data.join("models").join("voice").join(FILE)
}

pub fn installed(data: &Path) -> bool {
    path(data).metadata().is_ok_and(|m| m.len() == SIZE)
}

pub fn download(data: &Path, cancel: &AtomicBool, progress: impl FnMut(u64)) -> Result<()> {
    let dest = path(data);
    std::fs::create_dir_all(dest.parent().unwrap())?;
    fetch(URL, &dest, SIZE, SHA, cancel, progress)
}

pub struct Model(Session);

impl Model {
    pub fn load(data: &Path) -> Result<Self> {
        let e = |err: ort::Error<_>| anyhow!("{err}");
        let session = Session::builder(&environment()?)
            .map_err(|err| anyhow!("{err}"))?
            .with_intra_threads(1)
            .map_err(e)?
            .commit_from_file(path(data))
            .map_err(|err| anyhow!("{err}"))
            .context("load the voice model")?;
        Ok(Self(session))
    }

    /// `samples` at 16 kHz on the scale of 16-bit audio. The result has a length of one.
    pub fn embed(&mut self, samples: &[f32]) -> Result<Vec<f32>> {
        let feats = fbank(samples);
        let frames = feats.len() / BANDS;
        if frames < 20 {
            bail!("too short to tell whose voice it is");
        }
        let input = Tensor::from_array(([1usize, frames, BANDS], feats)).map_err(|e| anyhow!("{e}"))?;
        let out = self.0.run(ort::inputs![input]).map_err(|e| anyhow!("{e}"))?;
        let (_, v) = out[0].try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
        Ok(unit(v.to_vec()))
    }
}

pub fn unit(mut v: Vec<f32>) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    v.iter_mut().for_each(|x| *x /= n);
    v
}

pub fn similarity(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs the model and some recordings: set MEGAN_VOICE_TEST to a folder holding the model file and WAVs named
    /// `<voice>_<words>_<speed>.wav` (16 kHz, mono, 16-bit), with "clip" as the words for "Megan, clip that".
    #[test]
    #[ignore]
    fn tells_voices_apart() {
        let dir = PathBuf::from(std::env::var("MEGAN_VOICE_TEST").expect("MEGAN_VOICE_TEST"));
        let data = dir.join("data");
        std::fs::create_dir_all(path(&data).parent().unwrap()).unwrap();
        if !installed(&data) {
            std::fs::copy(dir.join(FILE), path(&data)).unwrap();
        }
        let mut model = Model::load(&data).unwrap();
        let read = |name: &str| -> Vec<f32> {
            let bytes = std::fs::read(dir.join(name)).unwrap();
            let at = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
            bytes[at..].chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]]))).collect()
        };
        let voices = ["David", "Zira", "Hazel", "Hedda", "Helena"];
        let mut embed = |v: &str, speed: i32| model.embed(&read(&format!("{v}_clip_{speed}.wav"))).unwrap();
        let learned: Vec<Vec<f32>> = voices.iter().map(|v| unit(embed(v, -2).iter().zip(embed(v, 2)).map(|(a, b)| a + b).collect())).collect();
        let heard: Vec<Vec<f32>> = voices.iter().map(|v| embed(v, 0)).collect();
        for (i, l) in learned.iter().enumerate() {
            for (j, h) in heard.iter().enumerate() {
                let s = similarity(l, h);
                println!("{} heard as {}: {s:.2}", voices[i], voices[j]);
                assert_eq!(s >= MATCH, i == j, "{} vs {}: {s:.2}", voices[i], voices[j]);
            }
        }
    }
}

//! OpenCLIP inference through ONNX Runtime, on the GPU via DirectML when available.
use super::model;
use anyhow::{anyhow, Context, Result};
use image::{imageops::FilterType, DynamicImage};
use ort::{environment::Environment, session::Session, value::Tensor};
use std::path::{Path, PathBuf};
use tokenizers::Tokenizer;

const SIDE: usize = 224;
const CONTEXT: usize = 77;
const MEAN: [f32; 3] = [0.481_454_66, 0.457_827_5, 0.408_210_73];
const STD: [f32; 3] = [0.268_629_54, 0.261_302_58, 0.275_777_11];

pub struct Clip {
    env: Environment,
    dir: PathBuf,
    visual: Session,
    /// Loaded on first use: only new prompts and searches need it.
    textual: Option<(Session, Tokenizer)>,
    pub device: String,
}

fn e(err: impl std::fmt::Display) -> anyhow::Error {
    anyhow!("{err}")
}

impl Clip {
    pub fn load(data: &Path) -> Result<Self> {
        let dir = model::dir(data);
        let env = environment()?;
        let visual_path = dir.join("visual.onnx");
        let (visual, device) = match gpu_session(&env, &visual_path) {
            Ok(s) => (s, "GPU (DirectML)"),
            Err(err) => {
                tracing::warn!("DirectML unavailable, using the CPU: {err}");
                (cpu_session(&env, &visual_path).context("load the OpenCLIP vision model")?, "CPU")
            }
        };
        let mut clip = Self { env, dir, visual, textual: None, device: device.into() };
        // Prove the session really runs before reporting it ready.
        clip.run_visual(vec![0.0; 3 * SIDE * SIDE]).context("test run of the vision model")?;
        Ok(clip)
    }

    fn run_visual(&mut self, pixels: Vec<f32>) -> Result<Vec<f32>> {
        let input = Tensor::from_array(([1usize, 3, SIDE, SIDE], pixels)).map_err(e)?;
        let out = self.visual.run(ort::inputs![input]).map_err(e)?;
        let (_, v) = out[0].try_extract_tensor::<f32>().map_err(e)?;
        Ok(normalise(v.to_vec()))
    }

    pub fn embed_image(&mut self, pixels: Vec<f32>) -> Result<Vec<f32>> {
        self.run_visual(pixels)
    }

    pub fn embed_text(&mut self, text: &str) -> Result<Vec<f32>> {
        if self.textual.is_none() {
            let session = cpu_session(&self.env, &self.dir.join("textual.onnx")).context("load the OpenCLIP text model")?;
            let tok = Tokenizer::from_file(self.dir.join("tokenizer.json")).map_err(e)?;
            self.textual = Some((session, tok));
        }
        let (session, tok) = self.textual.as_mut().unwrap();
        let enc = tok.encode(text, true).map_err(e)?;
        let mut ids: Vec<i32> = enc.get_ids().iter().map(|i| *i as i32).collect();
        if ids.len() > CONTEXT {
            let end = *ids.last().unwrap();
            ids.truncate(CONTEXT);
            ids[CONTEXT - 1] = end; // the model reads its summary from the end-of-text token
        }
        ids.resize(CONTEXT, 0);
        let input = Tensor::from_array(([1usize, CONTEXT], ids)).map_err(e)?;
        let out = session.run(ort::inputs![input]).map_err(e)?;
        let (_, v) = out[0].try_extract_tensor::<f32>().map_err(e)?;
        Ok(normalise(v.to_vec()))
    }
}

/// ONNX Runtime allows one environment per process, ever: making another, even after the first is dropped, fails with
/// "only one environment is allowed per process". The model is unloaded when idle and loaded again later, so the
/// environment is made once and kept.
pub(crate) fn environment() -> Result<Environment> {
    static ENV: std::sync::Mutex<Option<Environment>> = std::sync::Mutex::new(None);
    let mut env = ENV.lock().unwrap_or_else(|p| p.into_inner());
    if env.is_none() {
        *env = Some(ort::init().with_name("megan").with_telemetry(false).build().map_err(e)?);
    }
    Ok(env.clone().unwrap())
}

fn gpu_session(env: &Environment, path: &Path) -> Result<Session> {
    Session::builder(env)
        .map_err(e)?
        .with_execution_providers([ort::ep::DirectML::default().build().error_on_failure()])
        .map_err(e)?
        .with_memory_pattern(false) // required by DirectML
        .map_err(e)?
        .commit_from_file(path)
        .map_err(e)
}

fn cpu_session(env: &Environment, path: &Path) -> Result<Session> {
    // A quarter of the processor at most, so the PC stays quick while clips are sorted.
    let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 4).clamp(1, 4));
    Session::builder(env).map_err(e)?.with_intra_threads(threads).map_err(e)?.commit_from_file(path).map_err(e)
}

/// The whole frame is squashed to the model's square input rather than centre-cropped: HUD elements at
/// the edges are the best evidence of which game it is, and this measured more accurate on real clips.
pub fn preprocess(img: &DynamicImage) -> Vec<f32> {
    let small = img.resize_exact(SIDE as u32, SIDE as u32, FilterType::CatmullRom).to_rgb8();
    let mut out = vec![0.0; 3 * SIDE * SIDE];
    for (i, p) in small.pixels().enumerate() {
        for c in 0..3 {
            out[c * SIDE * SIDE + i] = (p[c] as f32 / 255.0 - MEAN[c]) / STD[c];
        }
    }
    out
}

pub fn normalise(mut v: Vec<f32>) -> Vec<f32> {
    let n = dot(&v, &v).sqrt().max(1e-9);
    v.iter_mut().for_each(|x| *x /= n);
    v
}

pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

pub fn to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

pub fn from_blob(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the model: MEGAN_DATA=the library folder"]
    fn the_model_loads_again_after_being_unloaded() {
        let data = PathBuf::from(std::env::var("MEGAN_DATA").unwrap());
        for round in 1..=3 {
            let mut clip = Clip::load(&data).unwrap_or_else(|e| panic!("load {round}: {e:#}"));
            assert_eq!(clip.embed_image(vec![0.1; 3 * SIDE * SIDE]).unwrap().len(), 512);
            println!("load {round} on {}", clip.device);
        } // each one dropped, as when MEGAN unloads it after being idle
    }
}

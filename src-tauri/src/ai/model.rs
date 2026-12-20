//! The OpenCLIP model files: where they live, how they are fetched and checked.
//! The download is the only time MEGAN uses the network, and nothing about the library is sent.
use anyhow::{bail, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const MODEL_ID: &str = "ViT-B-32__laion2b-s34b-b79k";
pub const MODEL_NAME: &str = "OpenCLIP ViT-B/32 (LAION-2B)";
const REVISION: &str = "19a057a0fb927cf239541300e74237cd56c7ffe2";
/// (repository path, local name, bytes, sha256)
const FILES: [(&str, &str, u64, &str); 3] = [
    ("visual/model.onnx", "visual.onnx", 351_613_724, "b9ce24b91a8c62ef8d40ea786051709c93140104cbf2b6b4a2cc270df3838f9c"),
    ("textual/model.onnx", "textual.onnx", 254_193_396, "48c25be37b352398f2533c9426dab6f9340535e14e46f884cc894236a5060722"),
    ("textual/tokenizer.json", "tokenizer.json", 3_642_073, "6d9109cc838977f3ca94a379eec36aecc7c807e1785cd729660ca2fc0171fb35"),
];

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum ModelState {
    Missing,
    Downloading { done: u64, total: u64 },
    /// Files are installed. `device` is filled in once the model has actually been loaded.
    Ready { device: Option<String> },
    Failed { message: String },
}

pub fn dir(data: &Path) -> PathBuf {
    data.join("models").join(MODEL_ID)
}

pub fn installed(data: &Path) -> bool {
    let d = dir(data);
    FILES.iter().all(|(_, name, size, _)| d.join(name).metadata().is_ok_and(|m| m.len() == *size))
}

pub fn download(data: &Path, cancel: &AtomicBool, mut progress: impl FnMut(u64, u64)) -> Result<()> {
    let d = dir(data);
    std::fs::create_dir_all(&d)?;
    let total: u64 = FILES.iter().map(|f| f.2).sum();
    let mut done = 0;
    for (remote, name, size, sha) in FILES {
        let dest = d.join(name);
        if dest.metadata().is_ok_and(|m| m.len() == size) {
            done += size;
            progress(done, total);
            continue;
        }
        let url = format!("https://huggingface.co/immich-app/{MODEL_ID}/resolve/{REVISION}/{remote}");
        let before = done;
        fetch(&url, &dest, size, sha, cancel, |got| progress(before + got, total))?;
        done += size;
    }
    Ok(())
}

/// Downloads one file to `dest`, checking its size and SHA-256 before it takes the file's place. `progress` is told the
/// bytes so far.
pub fn fetch(url: &str, dest: &Path, size: u64, sha: &str, cancel: &AtomicBool, mut progress: impl FnMut(u64)) -> Result<()> {
    let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let host = url.split('/').nth(2).unwrap_or(url);
    let mut res = ureq::get(url).call().with_context(|| format!("could not reach {host}, so check your internet connection"))?;
    let mut body = res.body_mut().with_config().limit(size + 1).reader();
    let part = dest.with_file_name(format!("{name}.part"));
    let mut file = std::fs::File::create(&part)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 18];
    let mut done = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = std::fs::remove_file(&part);
            bail!("cancelled");
        }
        let n = body.read(&mut buf).context("the download was interrupted")?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).context("could not write the download")?;
        hash.update(&buf[..n]);
        done += n as u64;
        progress(done);
    }
    file.sync_all()?;
    drop(file);
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != sha {
        let _ = std::fs::remove_file(&part);
        bail!("{name} failed its integrity check; please try again");
    }
    std::fs::rename(&part, dest)?;
    Ok(())
}

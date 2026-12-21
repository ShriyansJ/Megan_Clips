//! Everything the interface can ask for. All commands run off the main thread.
use crate::ai::{clip, model, model::ModelState};
use crate::db::{self, now_ms, Clip, Folder, Settings};
use crate::state::{lock, Core, ScanState};
use crate::{account, ffmpeg, games, identity, library, media, queue, recorder, tray, updates};
use anyhow::{anyhow, Context};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{Emitter, State};
use tauri_plugin_opener::OpenerExt;

type Ctx<'a> = State<'a, Arc<Core>>;
type Reply<T = ()> = Result<T, Failure>;

/// Errors reach the interface as a readable sentence.
pub struct Failure(anyhow::Error);
impl<E: Into<anyhow::Error>> From<E> for Failure {
    fn from(e: E) -> Self {
        Self(e.into())
    }
}
impl Serialize for Failure {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        tracing::warn!("command failed: {:#}", self.0);
        s.serialize_str(&format!("{:#}", self.0))
    }
}

mod login;
mod updating;
mod sharing;
mod app;
mod clipping;
mod copies;
mod folders;
mod clips;
mod game;
mod appearance;
mod collections;
mod jobs;
mod search;
mod showdown;
mod storage;

pub use login::*;
pub use updating::*;
pub use sharing::*;
pub use app::*;
pub use clipping::*;
pub use copies::*;
pub use folders::*;
pub use clips::*;
pub use game::*;
pub use appearance::*;
pub use collections::*;
pub use jobs::*;
pub use search::*;
pub use showdown::*;
pub use storage::*;

fn bail_reply(msg: &str) -> anyhow::Result<()> {
    Err(anyhow!("{msg}"))
}

//! Sees fullscreen games that Windows' usual capture shows as black, or as the desktop behind them.
//! It reads the picture going to the screen instead (Desktop Duplication). Nothing is injected into the game.
//! It shows whatever is on that screen, so for a window it only looks while that window is in front and fills it.
//!
//! The oldest kind of exclusive fullscreen (DirectX 11 and before, with Windows' fullscreen optimisations turned off)
//! can't be read this way either: Windows drops the feed many times a second, and slips in pictures of the desktop.
//! That is `Look::Unsteady`, and must never be recorded.
use super::apps;
use super::buffer::SECOND;
use super::video::{now, Source};
use anyhow::{Context, Result};
use windows::core::Interface;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D, D3D11_TEXTURE2D_DESC};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::HMONITOR;

/// How long a window must be back in front before its screen is read, so the desktop it covers is never in a clip.
const SETTLE: i64 = SECOND / 2;
/// How long before giving up on this and going back to the usual capture.
const PATIENCE: i64 = SECOND;
/// Pictures this soon after the feed was dropped may still be of the desktop.
const DOUBTFUL: i64 = SECOND / 10;
/// Drops in a second. Going in and out of fullscreen takes a few; an unsteady feed has 15 or more.
const DROPS: usize = 8;

#[derive(Debug, PartialEq)]
pub enum Look {
    Picture,
    /// Nothing new, or it's not this window's turn on the screen.
    Nothing,
    /// The game isn't fullscreen any more, or its screen can't be read: use the usual capture again.
    Done,
    /// The feed keeps dropping, so its pictures can't be trusted.
    Unsteady,
}

pub struct Direct {
    source: Source,
    screen: HMONITOR,
    device: ID3D11Device,
    output: IDXGIOutput1,
    feed: Option<IDXGIOutputDuplication>,
    /// Milliseconds to wait for a picture: less than one frame of the clip.
    wait: u32,
    front_since: Option<i64>,
    trouble_since: Option<i64>,
    /// When the feed was dropped, in the last second.
    drops: Vec<i64>,
}

/// The screen that fullscreen content of `source` is on now, if there is any.
fn fullscreen(source: Source) -> Option<HMONITOR> {
    let front = HWND(apps::foreground() as _);
    let on = apps::fills_screen(front)?;
    match source {
        Source::Window(h) => apps::same_program(HWND(h as _), front).then_some(on),
        Source::Screen(m) => (on.0 as isize == m).then_some(on),
    }
}

impl Direct {
    /// Ready to look at the screen `source` is fullscreen on. None when it isn't, or another graphics card drives it.
    pub fn open(source: Source, device: &ID3D11Device, fps: u32) -> Option<Self> {
        let screen = fullscreen(source)?;
        let adapter = unsafe { device.cast::<IDXGIDevice>().ok()?.GetAdapter().ok()? };
        let output = (0..).map_while(|i| unsafe { adapter.EnumOutputs(i) }.ok()).find(|o| unsafe { o.GetDesc() }.is_ok_and(|d| d.Monitor == screen))?;
        Some(Self { source, screen, device: device.clone(), output: output.cast().ok()?, feed: None, wait: (500 / fps.max(1)).clamp(2, 8), front_since: Some(now() - SETTLE), trouble_since: None, drops: vec![] })
    }

    /// Hands `each` the newest picture, if there is one. It's only valid until `each` returns.
    pub fn look(&mut self, mut each: impl FnMut(&ID3D11Texture2D, RECT) -> Result<()>) -> Result<Look> {
        let t = now();
        if fullscreen(self.source) != Some(self.screen) {
            (self.feed, self.front_since) = (None, None);
            // A window you've switched away from may come back. One in front that no longer fills the screen is done.
            let gone = match self.source {
                Source::Window(h) => apps::same_program(HWND(h as _), HWND(apps::foreground() as _)),
                Source::Screen(_) => true,
            };
            return Ok(self.trouble(gone, t));
        }
        if t - *self.front_since.get_or_insert(t) < SETTLE {
            return Ok(Look::Nothing);
        }
        // The feed is dropped whenever the screen changes mode. Opening it again takes half a millisecond.
        for _ in 0..4 {
            if self.feed.is_none() {
                match unsafe { self.output.DuplicateOutput(&self.device) } {
                    Ok(f) if matches!(unsafe { f.GetDesc() }.Rotation, Common::DXGI_MODE_ROTATION_UNSPECIFIED | Common::DXGI_MODE_ROTATION_IDENTITY) => self.feed = Some(f),
                    _ => return Ok(self.trouble(true, t)),
                }
            }
            let feed = self.feed.as_ref().context("no feed")?;
            let (mut info, mut found) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            match unsafe { feed.AcquireNextFrame(self.wait, &mut info, &mut found) } {
                Ok(()) => {
                    self.trouble_since = None;
                    // Zero means only the mouse moved. Look again at who's in front: this picture is newer than the check above.
                    let sure = self.drops.last().is_none_or(|d| now() - d > DOUBTFUL);
                    let ours = sure && info.LastPresentTime != 0 && fullscreen(self.source) == Some(self.screen);
                    let used = match found.filter(|_| ours) {
                        Some(f) => f.cast::<ID3D11Texture2D>().map_err(Into::into).and_then(|texture| {
                            let mut d = D3D11_TEXTURE2D_DESC::default();
                            unsafe { texture.GetDesc(&mut d) };
                            each(&texture, RECT { left: 0, top: 0, right: d.Width as i32, bottom: d.Height as i32 }).map(|_| true)
                        }),
                        None => Ok(false),
                    };
                    let _ = unsafe { feed.ReleaseFrame() };
                    if used? {
                        return Ok(Look::Picture);
                    }
                }
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {
                    self.trouble_since = None;
                    return Ok(Look::Nothing);
                }
                Err(_) => {
                    self.feed = None;
                    self.drops.retain(|d| t - d < SECOND);
                    self.drops.push(now());
                    if self.drops.len() > DROPS {
                        return Ok(Look::Unsteady);
                    }
                }
            }
        }
        Ok(Look::Nothing)
    }

    fn trouble(&mut self, bad: bool, t: i64) -> Look {
        if !bad {
            self.trouble_since = None;
        } else if t - *self.trouble_since.get_or_insert(t) > PATIENCE {
            return Look::Done;
        }
        Look::Nothing
    }
}

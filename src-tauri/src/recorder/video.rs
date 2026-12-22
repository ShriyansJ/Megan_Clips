//! Captures one window or screen with Windows' own capture service, the one Game Bar uses. Nothing is injected into the game.
use super::buffer::{Buffer, SECOND};
use super::direct::{Direct, Look};
use super::encoder::{Encoder, Format};
use super::Aspect;
use crate::state::lock;
use anyhow::{bail, Context, Result};
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use windows::core::Interface;
use windows::Graphics::Capture::{Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::SizeInt32;
use windows::Graphics::DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat};
use windows::Win32::Foundation::{HWND, HMODULE, POINT, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Dxgi::{Common::*, IDXGIDevice};
use windows::Win32::Graphics::Gdi::{ClientToScreen, HMONITOR};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, IsIconic, IsWindow};

const TEXTURES: usize = 8; // more than any encoder holds on to at once
const PREVIEW_W: usize = 640;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Source {
    Window(isize),
    Screen(isize),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Params {
    pub source: Source,
    pub fps: u32,
    /// How tall the clip is, whatever size the game runs at; 0 keeps the game's own size.
    pub height: u32,
    pub aspect: Aspect,
    /// Bits per second for 1080p at 60 frames; other sizes scale from it.
    pub quality: u32,
}

/// What the capture thread tells everyone else.
#[derive(Default)]
pub struct Output {
    pub size: Mutex<Option<(u32, u32, String)>>,
    pub preview_wanted: AtomicBool,
    pub preview: Mutex<Option<Vec<u8>>>,
    /// Every picture for several seconds has been black.
    pub black: AtomicBool,
}

#[derive(Debug, PartialEq)]
pub enum End {
    Stopped,
    /// The window changed size or the PC slept: start again with a fresh recording.
    Restart,
    Closed,
}

pub fn now() -> i64 {
    let (mut t, mut f) = (0, 0);
    unsafe {
        let _ = QueryPerformanceCounter(&mut t);
        let _ = QueryPerformanceFrequency(&mut f);
    }
    (i128::from(t) * i128::from(SECOND) / i128::from(f.max(1))) as i64
}

pub fn bitrate(width: u32, height: u32, fps: u32, quality: u32) -> u32 {
    let load = f64::from(width) * f64::from(height) * f64::from(fps) / (1920.0 * 1080.0 * 60.0);
    (f64::from(quality) * load.powf(0.75)).max(1_000_000.0) as u32
}

/// The part of a window that is its content, without the title bar and borders.
fn content(hwnd: HWND, whole: (i32, i32)) -> RECT {
    let full = RECT { left: 0, top: 0, right: whole.0, bottom: whole.1 };
    unsafe {
        let (mut frame, mut client, mut corner) = (RECT::default(), RECT::default(), POINT::default());
        let size = std::mem::size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut frame as *mut _ as _, size).is_err()
            || GetClientRect(hwnd, &mut client).is_err()
            || !ClientToScreen(hwnd, &mut corner).as_bool()
        {
            return full;
        }
        let (left, top) = ((corner.x - frame.left).clamp(0, whole.0), (corner.y - frame.top).clamp(0, whole.1));
        let r = RECT { left, top, right: (left + client.right).min(whole.0), bottom: (top + client.bottom).min(whole.1) };
        if r.right - r.left < 64 || r.bottom - r.top < 64 { full } else { r }
    }
}

fn even(v: f64) -> u32 {
    ((v / 2.0).round() as u32 * 2).max(64)
}

/// The clip's size for a picture `w` × `h`: exactly `height` tall, or as tall as the picture for 0, scaled down or up.
/// It's the picture's own shape, or 16:9 for every other choice. A game running below the screen's resolution still
/// gives the size you chose, not a smaller clip.
pub fn clip_size(w: f64, h: f64, height: u32, aspect: Aspect) -> (u32, u32) {
    let tall = if height > 0 { f64::from(height) } else { h };
    let wide = if aspect == Aspect::Game { w * tall / h } else { tall * 16.0 / 9.0 };
    (even(wide), even(tall))
}

/// Where the picture `crop` goes in a clip `w` × `h`: the part of it that's used, and the rectangle it fills.
pub(super) fn placement(crop: RECT, (w, h): (u32, u32), aspect: Aspect) -> (RECT, RECT) {
    let (cw, ch, w, h) = (f64::from(crop.right - crop.left), f64::from(crop.bottom - crop.top), f64::from(w), f64::from(h));
    let all = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
    match aspect {
        Aspect::Stretch => (crop, all),
        Aspect::Crop => {
            // The largest piece of the middle in the clip's shape.
            let k = (cw / w).min(ch / h);
            let (pw, ph) = ((w * k).round().min(cw), (h * k).round().min(ch));
            let (x, y) = (crop.left + ((cw - pw) / 2.0) as i32, crop.top + ((ch - ph) / 2.0) as i32);
            (RECT { left: x, top: y, right: x + pw as i32, bottom: y + ph as i32 }, all)
        }
        // A game's own shape fills the clip already, but while its window is being resized the old shape is
        // letterboxed, so nothing is ever stretched.
        Aspect::Fit | Aspect::Game => {
            let k = (w / cw).min(h / ch);
            let (iw, ih) = ((cw * k).round().min(w), (ch * k).round().min(h));
            let (iw, ih) = (if w - iw < 4.0 { w } else { iw }, if h - ih < 4.0 { h } else { ih });
            let (x, y) = (((w - iw) / 2.0) as i32 & !1, ((h - ih) / 2.0) as i32 & !1);
            (crop, RECT { left: x, top: y, right: x + iw as i32, bottom: y + ih as i32 })
        }
    }
}

/// Turns captured pictures into the NV12 the encoder wants, scaled and in the right colours, without leaving the graphics card.
struct Converter {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    video: ID3D11VideoDevice,
    blit: ID3D11VideoContext1,
    ring: Vec<(ID3D11Texture2D, Option<ID3D11VideoProcessorOutputView>)>,
    at: usize,
    processor: Option<(ID3D11VideoProcessorEnumerator, ID3D11VideoProcessor, (u32, u32))>,
    readback: Option<ID3D11Texture2D>,
    size: (u32, u32),
    aspect: Aspect,
}

impl Converter {
    fn new(device: ID3D11Device, context: ID3D11DeviceContext, size: (u32, u32), aspect: Aspect) -> Result<Self> {
        let ring = (0..TEXTURES).map(|_| Ok((Self::texture(&device, size, false)?, None))).collect::<Result<_>>()?;
        Ok(Self { video: device.cast()?, blit: context.cast()?, device, context, ring, at: 0, processor: None, readback: None, size, aspect })
    }

    fn texture(device: &ID3D11Device, (w, h): (u32, u32), readable: bool) -> Result<ID3D11Texture2D> {
        let d = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_NV12,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: if readable { D3D11_USAGE_STAGING } else { D3D11_USAGE_DEFAULT },
            BindFlags: if readable { 0 } else { D3D11_BIND_RENDER_TARGET.0 as u32 },
            CPUAccessFlags: if readable { D3D11_CPU_ACCESS_READ.0 as u32 } else { 0 },
            MiscFlags: 0,
        };
        let mut t = None;
        unsafe { device.CreateTexture2D(&d, None, Some(&mut t))? };
        t.context("no texture")
    }

    fn convert(&mut self, source: &ID3D11Texture2D, crop: RECT) -> Result<()> {
        unsafe {
            let mut d = D3D11_TEXTURE2D_DESC::default();
            source.GetDesc(&mut d);
            if self.processor.as_ref().is_none_or(|p| p.2 != (d.Width, d.Height)) {
                let rate = DXGI_RATIONAL { Numerator: 60, Denominator: 1 };
                let list = self.video.CreateVideoProcessorEnumerator(&D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                    InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                    InputFrameRate: rate,
                    InputWidth: d.Width,
                    InputHeight: d.Height,
                    OutputFrameRate: rate,
                    OutputWidth: self.size.0,
                    OutputHeight: self.size.1,
                    Usage: D3D11_VIDEO_USAGE_OPTIMAL_QUALITY,
                })?;
                let p = self.video.CreateVideoProcessor(&list, 0)?;
                self.blit.VideoProcessorSetStreamFrameFormat(&p, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
                self.blit.VideoProcessorSetStreamAutoProcessingMode(&p, 0, false); // no driver "enhancements"
                self.blit.VideoProcessorSetStreamColorSpace1(&p, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
                self.blit.VideoProcessorSetOutputColorSpace1(&p, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);
                // What isn't covered by the picture: the black bars.
                let black = D3D11_VIDEO_COLOR { Anonymous: D3D11_VIDEO_COLOR_0 { RGBA: D3D11_VIDEO_COLOR_RGBA { R: 0.0, G: 0.0, B: 0.0, A: 1.0 } } };
                self.blit.VideoProcessorSetOutputBackgroundColor(&p, false, &black);
                for (t, view) in &mut self.ring {
                    let desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D, ..Default::default() };
                    *view = None;
                    self.video.CreateVideoProcessorOutputView(&*t, &list, &desc, Some(view))?;
                }
                self.processor = Some((list, p, (d.Width, d.Height)));
            }
            let (list, p, _) = self.processor.as_ref().unwrap();
            let crop = RECT { right: crop.right.min(d.Width as i32), bottom: crop.bottom.min(d.Height as i32), ..crop };
            let (from, to) = placement(crop, self.size, self.aspect);
            self.blit.VideoProcessorSetStreamSourceRect(p, 0, true, Some(&from));
            self.blit.VideoProcessorSetStreamDestRect(p, 0, true, Some(&to));

            let mut view = None;
            let desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, ..Default::default() };
            self.video.CreateVideoProcessorInputView(source, list, &desc, Some(&mut view))?;
            let next = (self.at + 1) % TEXTURES;
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: ManuallyDrop::new(view), ..Default::default() };
            let done = self.blit.VideoProcessorBlt(p, self.ring[next].1.as_ref().context("no view")?, 0, std::slice::from_ref(&stream));
            ManuallyDrop::drop(&mut stream.pInputSurface);
            done?;
            self.at = next;
        }
        Ok(())
    }

    fn current(&self) -> &ID3D11Texture2D {
        &self.ring[self.at].0
    }

    /// The brightness of a few hundred points spread over the picture, from 16 (black) to 235 (white).
    fn points(&mut self) -> Result<Vec<u8>> {
        if self.readback.is_none() {
            self.readback = Some(Self::texture(&self.device, self.size, true)?);
        }
        let staging = self.readback.as_ref().unwrap();
        let (w, h) = (self.size.0 as usize, self.size.1 as usize);
        let mut points = Vec::with_capacity(24 * 32);
        unsafe {
            self.context.CopyResource(staging, self.current());
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let (pitch, data) = (m.RowPitch as usize, m.pData as *const u8);
            for y in (0..24).map(|i| (2 * i + 1) * h / 48) {
                for x in (0..32).map(|i| (2 * i + 1) * w / 64) {
                    points.push(*data.add(y * pitch + x));
                }
            }
            self.context.Unmap(staging, 0);
        }
        Ok(points)
    }

    /// The same points of what's really on the screen, leaving the picture being recorded as it is.
    fn points_on_screen(&mut self, screen: &mut Direct) -> Result<Option<Vec<u8>>> {
        let at = self.at;
        let give_up = now() + SECOND / 15; // a game at 30 fps draws twice in this time
        let points = loop {
            match screen.look(|texture, all| self.convert(texture, all)) {
                Ok(Look::Picture) => break self.points().map(Some),
                Ok(Look::Nothing) if now() < give_up => std::thread::sleep(Duration::from_millis(1)),
                Ok(_) => break Ok(None),
                Err(e) => break Err(e),
            }
        };
        self.at = at;
        points
    }

    /// A small JPEG of exactly what is being recorded.
    fn preview(&mut self) -> Result<Vec<u8>> {
        if self.readback.is_none() {
            self.readback = Some(Self::texture(&self.device, self.size, true)?);
        }
        let staging = self.readback.as_ref().unwrap();
        let (w, h) = (self.size.0 as usize, self.size.1 as usize);
        let (pw, ph) = (PREVIEW_W.min(w), (PREVIEW_W.min(w) * h / w).max(1));
        let mut img = image::RgbImage::new(pw as u32, ph as u32);
        unsafe {
            self.context.CopyResource(staging, self.current());
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let (pitch, data) = (m.RowPitch as usize, m.pData as *const u8);
            for (x, y, p) in img.enumerate_pixels_mut() {
                let (sx, sy) = (x as usize * w / pw, y as usize * h / ph);
                let chroma = data.add(pitch * h + sy / 2 * pitch + (sx & !1));
                let luma = (f32::from(*data.add(sy * pitch + sx)) - 16.0) * 1.164;
                let (u, v) = (f32::from(*chroma) - 128.0, f32::from(*chroma.add(1)) - 128.0);
                *p = image::Rgb([luma + 1.793 * v, luma - 0.213 * u - 0.533 * v, luma + 2.112 * u].map(|c| c.clamp(0.0, 255.0) as u8));
            }
            self.context.Unmap(staging, 0);
        }
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80).encode_image(&img)?;
        Ok(out)
    }
}

/// Black, apart from a mouse pointer: Windows still draws that over a game it can't see.
fn is_dark(points: &[u8]) -> bool {
    points.iter().filter(|p| **p >= 24).count() <= 4
}

/// Whether two pictures are of different things, not just a message popping up over one of them.
fn differ(a: &[u8], b: &[u8]) -> bool {
    a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 12).count() * 4 > a.len()
}

/// Windows' usual capture of a window or screen, which can be stopped and started again.
struct Usual {
    rt: IDirect3DDevice,
    item: GraphicsCaptureItem,
    whole: SizeInt32,
    fps: u32,
    running: Option<(GraphicsCaptureSession, Direct3D11CaptureFramePool)>,
}

impl Usual {
    fn start(&mut self) -> Result<()> {
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&self.rt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, self.whole)?;
        let session = pool.CreateCaptureSession(&self.item)?;
        allow_borderless();
        let _ = session.SetIsBorderRequired(false);
        // Just under one frame: a 240 Hz game is copied about as often as it's recorded, not 240 times a second.
        let _ = session.SetMinUpdateInterval(windows::Foundation::TimeSpan { Duration: SECOND / i64::from(self.fps) * 9 / 10 });
        session.StartCapture().context("Windows would not start recording this")?;
        self.running = Some((session, pool));
        Ok(())
    }

    fn newest(&self) -> Option<Direct3D11CaptureFrame> {
        let (_, pool) = self.running.as_ref()?;
        std::iter::from_fn(|| pool.TryGetNextFrame().ok()).last()
    }

    fn stop(&mut self) {
        if let Some((session, pool)) = self.running.take() {
            let _ = session.Close();
            let _ = pool.Close();
        }
    }
}

impl Drop for Usual {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Borders around captured windows are optional on Windows 11, once the app has asked.
fn allow_borderless() {
    use windows::Security::Authorization::AppCapabilityAccess::AppCapabilityAccessStatus;
    let asked = windows::Graphics::Capture::GraphicsCaptureAccess::RequestAccessAsync(windows::Graphics::Capture::GraphicsCaptureAccessKind::Borderless)
        .and_then(|a| a.join());
    if asked != Ok(AppCapabilityAccessStatus::Allowed) {
        tracing::debug!("borderless capture: {asked:?}");
    }
}

/// Records until told to stop. Runs on its own thread.
pub fn run(p: &Params, buffer: &Mutex<Buffer>, out: &Output, stop: &AtomicBool) -> Result<End> {
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
        let (mut device, mut context) = (None, None);
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))
            .context("the graphics card could not be used")?;
        let (device, context) = (device.context("no device")?, context.context("no context")?);
        let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
        let dxgi: IDXGIDevice = device.cast()?; // normal graphics priority: the game you're playing comes first

        let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = match p.source {
            Source::Window(h) => interop.CreateForWindow(HWND(h as _)),
            Source::Screen(m) => interop.CreateForMonitor(HMONITOR(m as _)),
        }
        .context("Windows would not allow this to be recorded")?;
        let whole = item.Size()?;
        let crop = match p.source {
            Source::Window(h) => content(HWND(h as _), (whole.Width, whole.Height)),
            Source::Screen(_) => RECT { left: 0, top: 0, right: whole.Width, bottom: whole.Height },
        };
        let (w, h) = (f64::from(crop.right - crop.left), f64::from(crop.bottom - crop.top));
        if w < 64.0 || h < 64.0 {
            bail!("this window is too small to record");
        }
        let size = clip_size(w, h, p.height, p.aspect);
        let format = Format { width: size.0, height: size.1, fps: p.fps, bitrate: bitrate(size.0, size.1, p.fps, p.quality) };

        let mut encoder = Encoder::new(&device, &format)?;
        let mut converter = Converter::new(device.clone(), context, size, p.aspect)?;
        *lock(&out.size) = Some((size.0, size.1, encoder.name.clone()));
        tracing::info!("clipping {:?} at {}x{} {} fps, {} kb/s, {}", p.source, size.0, size.1, p.fps, format.bitrate / 1000, encoder.name);

        let rt: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?;
        let mut usual = Usual { rt, item, whole, fps: p.fps, running: None };
        usual.start()?;
        record(p, buffer, out, stop, &device, &mut usual, &mut converter, &mut encoder, crop)
    }
}

#[allow(clippy::too_many_arguments)]
fn record(
    p: &Params, buffer: &Mutex<Buffer>, out: &Output, stop: &AtomicBool, device: &ID3D11Device, usual: &mut Usual, converter: &mut Converter,
    encoder: &mut Encoder, crop: RECT,
) -> Result<End> {
    let (start, fps) = { let b = lock(buffer); (b.start, b.fps) };
    let (mut n, mut resized, mut previewed, opened) = (None::<i64>, None::<i64>, 0, now());
    let (mut checked, mut dark_since) = (now(), None::<i64>);
    // A fullscreen game can be hidden from the usual capture, so then the screen itself is recorded. See `direct`.
    // It's on trial first, for a second in which nothing of it is recorded, and isn't tried again if it's unsteady.
    let (mut direct, mut trial, mut arrived, mut unsteady) = (None::<Direct>, None::<(Direct, i64)>, now(), false);
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(End::Stopped);
        }
        let t = now();
        if let Source::Window(h) = p.source {
            if !unsafe { IsWindow(Some(HWND(h as _))) }.as_bool() {
                return Ok(End::Closed);
            }
        }
        if let Some(d) = &mut direct {
            match d.look(|texture, all| converter.convert(texture, all)) {
                Ok(Look::Picture) => _ = n.get_or_insert((t - start) * fps / SECOND),
                Ok(Look::Nothing) => {}
                other => {
                    tracing::info!("back to the usual capture: {other:?}");
                    unsteady |= matches!(other, Ok(Look::Unsteady));
                    (direct, arrived) = (None, t);
                    usual.start()?;
                }
            }
        }
        if let Some((d, _)) = &mut trial {
            match d.look(|_, _| Ok(())) {
                Ok(Look::Picture | Look::Nothing) => {}
                other => {
                    tracing::info!("the screen can't be recorded directly: {other:?}");
                    unsteady |= matches!(other, Ok(Look::Unsteady));
                    trial = None;
                }
            }
        }
        if let Some(f) = usual.newest() {
            arrived = t;
            let (s, whole) = (f.ContentSize()?, (usual.whole.Width, usual.whole.Height));
            let minimised = matches!(p.source, Source::Window(h) if unsafe { IsIconic(HWND(h as _)) }.as_bool());
            if !minimised {
                resized = if (s.Width, s.Height) == whole { None } else { resized.or(Some(t)) };
                let texture = unsafe { f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()? };
                converter.convert(&texture, crop)?;
                n.get_or_insert((t - start) * fps / SECOND);
            }
            let _ = f.Close();
        }
        // Games jump through a few sizes while loading; wait until one settles.
        if resized.is_some_and(|since| t - since > SECOND * 7 / 10) {
            return Ok(End::Restart);
        }
        let Some(next) = n.as_mut() else {
            if direct.is_none() && !unsteady && t - opened > SECOND * 2 {
                match trial.take() {
                    None => trial = Direct::open(p.source, device, p.fps).map(|d| (d, t)),
                    Some((d, since)) if t - since > SECOND => {
                        tracing::info!("nothing came from the usual capture, so the screen is recorded directly");
                        usual.stop();
                        direct = Some(d);
                    }
                    waiting => trial = waiting,
                }
            }
            if t - opened > SECOND * 8 {
                bail!("Windows isn't sending a picture of this window. Try clipping the whole screen instead.");
            }
            std::thread::sleep(Duration::from_millis(10));
            continue;
        };
        // One picture per tick, repeating the last when nothing moved, so the clip always plays at a steady speed.
        let due = (t - start) * fps / SECOND;
        if due - *next > fps * 3 {
            return Ok(End::Restart); // the PC slept, or the graphics card fell far behind
        }
        while *next <= due {
            let gave_up = now() + SECOND / 4;
            loop {
                encoder.pump(|h| lock(buffer).header = h, |f| lock(buffer).push_frame(f))?;
                if encoder.ready() || now() > gave_up {
                    break;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            if !encoder.ready() {
                break;
            }
            encoder.push(converter.current(), *next)?;
            *next += 1;
        }
        // Looked at more often once something seems wrong.
        if t - checked > if dark_since.is_some() || trial.is_some() { SECOND / 2 } else { SECOND * 2 } {
            checked = t;
            if let Ok(points) = converter.points() {
                dark_since = is_dark(&points).then(|| dark_since.unwrap_or(t));
                // Still black, so say so rather than save dark clips.
                let black = dark_since.is_some_and(|since| t - since > SECOND * 5);
                if black && !out.black.swap(black, Ordering::Relaxed) {
                    tracing::warn!("the picture has been black for a while");
                }
                out.black.store(black, Ordering::Relaxed);
                // Black or standing still is fine if that's what the game shows. If the screen shows something else,
                // before and after the trial, the game is hidden from the usual capture.
                if direct.is_none() && !unsteady && (dark_since.is_some() || t - arrived > SECOND) {
                    let (mut screen, since) = match trial.take() {
                        Some((d, since)) => (Some(d), since),
                        None => (Direct::open(p.source, device, p.fps), t),
                    };
                    let seen = screen.as_mut().and_then(|s| converter.points_on_screen(s).ok().flatten());
                    if let Some(screen) = screen.filter(|_| seen.is_some_and(|seen| differ(&points, &seen))) {
                        if t - since > SECOND {
                            tracing::info!("the usual capture can't see this in fullscreen, so the screen is recorded directly");
                            usual.stop();
                            direct = Some(screen);
                        } else {
                            trial = Some((screen, since));
                        }
                    }
                } else {
                    trial = None;
                }
            }
        }
        if out.preview_wanted.load(Ordering::Relaxed) && t - previewed > SECOND / 2 {
            previewed = t;
            out.preview_wanted.store(false, Ordering::Relaxed);
            match converter.preview() {
                Ok(jpeg) => *lock(&out.preview) = Some(jpeg),
                Err(e) => tracing::warn!("preview: {e:#}"),
            }
        }
        let wait = start + *next * SECOND / fps - now();
        if wait > 0 {
            std::thread::sleep(Duration::from_nanos(wait as u64 * 100));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bitrate_follows_the_picture() {
        assert_eq!(bitrate(1920, 1080, 60, 20_000_000), 20_000_000);
        let (half, large) = (bitrate(1920, 1080, 30, 20_000_000), bitrate(2560, 1440, 60, 20_000_000));
        assert!(half > 10_000_000 && half < 14_000_000 && large > 28_000_000 && large < 34_000_000);
    }

    #[test]
    fn a_hidden_game_is_told_from_a_dark_one() {
        let black = vec![16u8; 768];
        let mut pointer = black.clone();
        pointer[300..303].fill(235);
        assert!(is_dark(&black) && is_dark(&pointer), "the mouse pointer over a hidden game is still dark");
        let mut torch = black.clone();
        torch[300..320].fill(90);
        assert!(!is_dark(&torch), "a dark cave with a light in it is a picture");
        // A message popping up over a still game isn't a different picture; a game over black is.
        let mut popup = black.clone();
        popup[..40].fill(200);
        assert!(!differ(&black, &popup) && !differ(&black, &pointer) && differ(&black, &[120; 768]));
    }

    /// Feeds the encoder a busy picture with no window or screen involved, and says how much memory the recording takes.
    /// MEGAN_NOISE is how much of each picture changes at random, 0 to 255; MEGAN_FOR how many seconds.
    #[test]
    #[ignore = "needs a graphics card"]
    fn busy_picture_memory() {
        let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        let (noise, seconds, quality) = (env("MEGAN_NOISE", 40) as u32, env("MEGAN_FOR", 30) as i64, env("MEGAN_QUALITY", 20) as u32 * 1_000_000);
        let (w, h, fps) = (1920u32, 1080u32, 60u32);
        unsafe {
            let (mut device, mut context) = (None, None);
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context)).unwrap();
            let (device, context) = (device.unwrap(), context.unwrap());
            let _ = device.cast::<ID3D11Multithread>().unwrap().SetMultithreadProtected(true);
            let format = Format { width: w, height: h, fps, bitrate: bitrate(w, h, fps, quality) };
            let mut encoder = Encoder::new(&device, &format).unwrap();
            let texture = Converter::texture(&device, (w, h), false).unwrap();
            // A detailed scene twice as wide as the picture, panned across like a camera, with grain on top.
            let (sw, mut seed) = (w as usize * 2, 0x9E37_79B9u32);
            let mut rnd = || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed };
            let scene: Vec<u8> = (0..sw * h as usize).map(|i| { let (x, y) = (i % sw, i / sw); ((x * 7 ^ y * 13) as u32 % 200 + rnd() % 56) as u8 }).collect();
            let mut picture = vec![128u8; w as usize * h as usize * 3 / 2];
            let dir = std::env::temp_dir().join(format!("megan-busy-{}", std::process::id()));
            let buffer = Mutex::new(Buffer::new(now(), i64::from(fps), env("MEGAN_KEEP", 120) as i64).on_disk(&dir));
            let start = lock(&buffer).start;
            let mut n = 0i64;
            while n < seconds * i64::from(fps) {
                let pan = (n as usize * 9) % (sw - w as usize);
                for y in 0..h as usize {
                    let row = &mut picture[y * w as usize..(y + 1) * w as usize];
                    row.copy_from_slice(&scene[y * sw + pan..y * sw + pan + w as usize]);
                    if noise > 0 {
                        for p in row.iter_mut() { *p = p.wrapping_add((rnd() % (noise + 1)) as u8); }
                    }
                }
                context.UpdateSubresource(&texture, 0, None, picture.as_ptr() as _, w, 0);
                let gave_up = now() + SECOND / 4;
                loop {
                    encoder.pump(|hd| lock(&buffer).header = hd, |f| lock(&buffer).push_frame(f)).unwrap();
                    if encoder.ready() || now() > gave_up { break; }
                    std::thread::sleep(Duration::from_millis(1));
                }
                if encoder.ready() {
                    encoder.push(&texture, n).unwrap();
                }
                n += 1;
                if n % (i64::from(fps) * 10) == 0 {
                    let buffer = lock(&buffer);
                    let ((memory, disk), files) = (buffer.bytes(), std::fs::read_dir(&dir).map_or(0, |d| d.count()));
                    let all = memory + disk;
                    println!("{:>3} s: holding {:.1} s, {:.1} MB, {:.1} Mb/s; {:.1} MB in memory, {files} files", n / i64::from(fps), buffer.held(), all as f64 / 1048576.0, all as f64 * 8.0 / 1e6 / buffer.held(), memory as f64 / 1048576.0);
                }
                let wait = start + n * SECOND / i64::from(fps) - now();
                if wait > 0 { std::thread::sleep(Duration::from_nanos(wait as u64 * 100)); }
            }
            drop(encoder);
            if let Ok(out) = std::env::var("MEGAN_OUT") {
                let clip = lock(&buffer).take(seconds).unwrap();
                let tools = crate::media::find_tools(None).unwrap();
                clip.save(&tools, &dir.join("scratch"), std::path::Path::new(&out), "Test", false, chrono::Utc::now()).unwrap();
                println!("saved {:.1} s, {} KB", clip.seconds(), std::fs::metadata(&out).unwrap().len() / 1024);
            }
            drop(buffer);
            let left: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).filter(|e| e.path().is_file()).collect();
            println!("files left after the recording ends: {}", left.len());
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

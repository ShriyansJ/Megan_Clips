//! The app's own name and picture, which anyone can change in Settings.
use crate::state::Core;
use anyhow::{Context, Result};
use image::{imageops::FilterType, DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use tauri::Manager;

const DEFAULT_PICTURE: &[u8] = include_bytes!("../icons/icon.png");

/// The part of a picture to keep. `x` and `y` are the corner as a share of the width and height; `size` is the square's side
/// as a share of the shorter one.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
pub struct Crop {
    x: f64,
    y: f64,
    size: f64,
}

impl Default for Crop {
    fn default() -> Self {
        Self { x: 0.0, y: 0.0, size: 1.0 }
    }
}

/// Opens an image by what it contains rather than its extension, turned the way the camera was held.
pub fn read_image(path: &str) -> Result<DynamicImage> {
    let open = || -> Result<DynamicImage> {
        let mut decoder = ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
        let turn = decoder.orientation()?;
        let mut img = DynamicImage::from_decoder(decoder)?;
        img.apply_orientation(turn);
        Ok(img)
    };
    open().context("that image could not be read (use JPG, PNG or WebP)")
}

/// Cuts out a square and rounds its corners like the built-in picture.
pub fn square(img: DynamicImage, crop: Crop) -> RgbaImage {
    const SIDE: u32 = 512;
    let (w, h) = (f64::from(img.width()), f64::from(img.height()));
    let side = (w.min(h) * crop.size.clamp(0.05, 1.0)).round().max(1.0);
    let at = |share: f64, whole: f64| (share * whole).round().clamp(0.0, whole - side) as u32;
    let mut out = img.crop_imm(at(crop.x, w), at(crop.y, h), side as u32, side as u32).resize_exact(SIDE, SIDE, FilterType::Lanczos3).to_rgba8();
    let (half, radius) = (SIDE as f32 / 2.0, SIDE as f32 * 0.22);
    for (x, y, p) in out.enumerate_pixels_mut() {
        let past = |v: u32| ((v as f32 + 0.5 - half).abs() - (half - radius)).max(0.0);
        let inside = (radius - past(x).hypot(past(y)) + 0.5).clamp(0.0, 1.0);
        p[3] = (f32::from(p[3]) * inside).round() as u8;
    }
    out
}

/// For a window that has just been made. The built-in picture needs nothing doing.
pub fn apply(core: &Core) {
    apply_name(core);
    if core.settings().logo_image.is_some() {
        apply_picture(core);
    }
}

pub fn apply_name(core: &Core) {
    if let Some(w) = core.app.get_webview_window("main") {
        let _ = w.set_title(&core.settings().app_name);
    }
}

/// Shows the chosen picture on the taskbar. One that has gone missing falls back to the built-in picture.
pub fn apply_picture(core: &Core) {
    crate::tray::refresh(core, &crate::recorder::status(core));
    if core.app.get_webview_window("main").is_none() {
        return;
    }
    if let Err(e) = picture(core).and_then(|img| set_window_icon(core, &img)) {
        tracing::warn!("the taskbar picture was not changed: {e:#}");
    }
}

fn picture(core: &Core) -> Result<DynamicImage> {
    let own = core.settings().logo_image.and_then(|p| read_image(&p).inspect_err(|e| tracing::warn!("app picture: {e:#}")).ok());
    own.map_or_else(|| image::load_from_memory(DEFAULT_PICTURE).context("built-in picture"), Ok)
}

pub fn tray_icon(core: &Core) -> Option<tauri::image::Image<'static>> {
    let img = picture(core).ok()?.resize_exact(32, 32, FilterType::Lanczos3).to_rgba8();
    Some(tauri::image::Image::new_owned(img.into_raw(), 32, 32))
}

/// Tauri only sets the small icon, and the taskbar uses the big one, so this sets both.
fn set_window_icon(core: &Core, img: &DynamicImage) -> Result<()> {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, SendMessageW, ICON_BIG, ICON_SMALL, LR_DEFAULTCOLOR, WM_SETICON};
    let hwnd = HWND(core.app.get_webview_window("main").context("no window")?.hwnd()?.0);
    for (kind, side) in [(ICON_SMALL, 32), (ICON_BIG, 64)] {
        let mut png = std::io::Cursor::new(Vec::new());
        img.resize_exact(side, side, FilterType::Lanczos3).to_rgba8().write_to(&mut png, image::ImageFormat::Png)?;
        // SAFETY: the icon is built from a PNG we just wrote, and the window lives as long as the app. Windows keeps using the
        // icon after this, so it is left for the process to clean up: a few KB each time the picture is changed.
        unsafe {
            let icon = CreateIconFromResourceEx(png.get_ref(), true, 0x0003_0000, side as i32, side as i32, LR_DEFAULTCOLOR)?;
            SendMessageW(hwnd, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(icon.0 as isize)));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crops_the_chosen_square_and_rounds_it() {
        // Left half red, right half blue, twice as wide as it is tall.
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(200, 100, |x, _| image::Rgb(if x < 100 { [255, 0, 0] } else { [0, 0, 255] })));
        let left = square(img.clone(), Crop::default());
        let right = square(img.clone(), Crop { x: 0.5, y: 0.0, size: 1.0 });
        assert_eq!((left.dimensions(), left[(256, 256)].0, right[(256, 256)].0), ((512, 512), [255, 0, 0, 255], [0, 0, 255, 255]));
        assert_eq!((left[(0, 0)][3], left[(256, 0)][3]), (0, 255));
        // Nonsense from outside the picture is pulled back inside it.
        for crop in [Crop { x: 9.0, y: -3.0, size: 40.0 }, Crop { x: f64::NAN, y: 0.9, size: 0.0 }] {
            assert_eq!(square(img.clone(), crop).dimensions(), (512, 512));
        }
        assert_eq!(square(DynamicImage::new_rgb8(1, 1), Crop::default()).dimensions(), (512, 512));
    }
}

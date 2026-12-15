//! Pictures for the app, the opening and the background, and the screensaver's idle check.
use super::*;

/// Copies an image into MEGAN's artwork folder so the original can move or be deleted freely.
pub(super) fn import_artwork(core: &Core, src: &str, name: &str) -> anyhow::Result<PathBuf> {
    let img = identity::read_image(src)?;
    let dest = core.data.join("artwork").join(format!("{name}-{}.jpg", now_ms()));
    let img = if img.width() > 2560 { img.resize(2560, 2560, image::imageops::FilterType::Triangle) } else { img };
    img.to_rgb8().save_with_format(&dest, image::ImageFormat::Jpeg)?;
    Ok(dest)
}

#[tauri::command(async)]
pub fn set_hero_image(core: Ctx, image: Option<String>) -> Reply {
    let dest = image.map(|s| import_artwork(&core, &s, "hero")).transpose()?;
    swap_picture(&core, dest, |s| &mut s.hero_image)
}

/// For the screensaver: seconds since the last key press or mouse movement anywhere on the PC, and whether a game (or
/// anything fullscreen) is in front, in which case it never starts.
#[tauri::command]
pub fn idle(core: Ctx) -> Reply<(f64, bool)> {
    Ok((idle_seconds(), crate::recorder::in_a_game(&core)))
}

fn idle_seconds() -> f64 {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: fills in a struct we own and sized.
    if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        return 0.0;
    }
    // Both count milliseconds since Windows started and wrap together every 49 days, so the difference stays right.
    (unsafe { GetTickCount() }.wrapping_sub(info.dwTime)) as f64 / 1000.0
}

/// Copies your own picture for the opening into MEGAN's artwork folder and says where it went; no picture just deletes
/// the copy it replaces. Which photo the opening shows is kept with the window's preferences, so it's known the moment
/// the window opens, before the library has loaded.
#[tauri::command(async)]
pub fn set_intro_image(core: Ctx, image: Option<String>, old: Option<String>) -> Reply<Option<String>> {
    let dest = image.map(|s| import_artwork(&core, &s, "intro")).transpose()?;
    if let Some(old) = old.map(PathBuf::from).filter(|o| is_intro_copy(&core.data.join("artwork"), o)) {
        let _ = std::fs::remove_file(old);
    }
    Ok(dest.map(|d| d.to_string_lossy().into_owned()))
}

/// Only MEGAN's own copies of opening pictures are ever deleted, never a file somewhere else.
fn is_intro_copy(artwork: &std::path::Path, file: &std::path::Path) -> bool {
    let (Ok(dir), Ok(file)) = (std::fs::canonicalize(artwork), std::fs::canonicalize(file)) else { return false };
    file.parent() == Some(dir.as_path()) && file.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("intro-") && n.ends_with(".jpg"))
}

#[cfg(test)]
#[test]
fn only_intro_copies_are_deleted() {
    let dir = std::env::temp_dir().join(format!("megan-intro-{}", std::process::id()));
    let art = dir.join("artwork");
    std::fs::create_dir_all(&art).unwrap();
    for name in ["intro-1.jpg", "hero-1.jpg"] { std::fs::write(art.join(name), b"x").unwrap(); }
    std::fs::write(dir.join("intro-2.jpg"), b"x").unwrap();
    assert!(is_intro_copy(&art, &art.join("intro-1.jpg")));
    assert!(!is_intro_copy(&art, &art.join("hero-1.jpg")), "another picture's copy");
    assert!(!is_intro_copy(&art, &dir.join("intro-2.jpg")), "outside the artwork folder");
    assert!(!is_intro_copy(&art, &art.join("../intro-2.jpg")), "climbing out of it");
    assert!(!is_intro_copy(&art, &art.join("intro-9.jpg")), "not there at all");
    let _ = std::fs::remove_dir_all(dir);
}

/// Sets the app's own picture from part of an image; no image goes back to the built-in one.
#[tauri::command(async)]
pub fn set_logo_image(core: Ctx, image: Option<String>, crop: Option<identity::Crop>) -> Reply {
    let dest = match image {
        Some(src) => {
            let dest = core.data.join("artwork").join(format!("logo-{}.png", now_ms()));
            identity::square(identity::read_image(&src)?, crop.unwrap_or_default()).save(&dest).context("the picture could not be saved")?;
            Some(dest)
        }
        None => None,
    };
    swap_picture(&core, dest, |s| &mut s.logo_image)?;
    identity::apply_picture(&core);
    Ok(())
}

/// Points a setting at a new picture and deletes the copy it used before.
fn swap_picture(core: &Core, dest: Option<PathBuf>, field: fn(&mut Settings) -> &mut Option<String>) -> Reply {
    let mut s = core.settings();
    let old = std::mem::replace(field(&mut s), dest.map(|d| d.to_string_lossy().into_owned()));
    s.save(&core.db.lock())?;
    *core.settings.write().unwrap_or_else(|e| e.into_inner()) = s;
    if let Some(old) = old {
        let _ = std::fs::remove_file(old); // always a copy inside MEGAN's artwork folder
    }
    core.app_changed();
    Ok(())
}

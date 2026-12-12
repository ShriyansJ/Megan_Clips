//! Sending clips to the Recycle Bin, and only ever there. A drive without a Recycle Bin is refused, and if a file is too
//! big for the Recycle Bin, Windows asks before deleting it for good instead of doing it quietly.
use anyhow::{bail, Result};
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING, FO_DELETE, SHFILEOPSTRUCTW};

const DRIVE_FIXED: u32 = 3;

fn wide(s: &std::ffi::OsStr, nulls: usize) -> Vec<u16> {
    s.encode_wide().chain(std::iter::repeat_n(0, nulls)).collect()
}

/// Whether `path` is on a drive with a Recycle Bin: the PC's own drives, not network shares, USB sticks or memory cards.
pub fn has_recycle_bin(path: &Path) -> bool {
    let Some(Component::Prefix(p)) = path.components().next() else { return false };
    let mut root = p.as_os_str().to_owned();
    root.push("\\");
    unsafe { GetDriveTypeW(PCWSTR(wide(&root, 1).as_ptr())) == DRIVE_FIXED }
}

/// Moves the file at `path` to the Recycle Bin, so it can be put back from there.
pub fn recycle(path: &Path, owner: Option<HWND>) -> Result<()> {
    if !path.is_absolute() || !path.is_file() {
        bail!("it isn't there any more");
    }
    if !has_recycle_bin(path) {
        bail!("its drive has no Recycle Bin, so MEGAN won't delete it");
    }
    let from = wide(path.as_os_str(), 2); // a list of names, ended by an empty one
    let mut op = SHFILEOPSTRUCTW {
        hwnd: owner.unwrap_or_default(),
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_WANTNUKEWARNING).0 as u16,
        ..Default::default()
    };
    // SAFETY: `from` outlives the call and ends with two nulls, as the list needs.
    let code = unsafe { SHFileOperationW(&mut op) };
    match code {
        0 if !op.fAnyOperationsAborted.as_bool() && !path.exists() => Ok(()),
        0 | 1223 => bail!("it was kept, as you chose"),
        5 => bail!("Windows didn't allow it to be moved"),
        32 => bail!("another program is using it"),
        _ => bail!("Windows couldn't move it to the Recycle Bin (code {code})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "puts a small test file in the Recycle Bin"]
    fn a_file_goes_to_the_recycle_bin_and_nothing_else_is_touched() {
        let dir = std::env::temp_dir().join(format!("megan-recycle-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (clip, beside) = (dir.join("megan recycle test.mp4"), dir.join("keep.mp4"));
        std::fs::write(&clip, b"not really a video").unwrap();
        std::fs::write(&beside, b"stays").unwrap();
        assert!(has_recycle_bin(&clip), "the temp folder should be on a fixed drive");
        recycle(&clip, None).unwrap();
        assert!(!clip.exists() && beside.exists());
        assert!(recycle(&clip, None).is_err()); // already gone
        assert!(!has_recycle_bin(Path::new(r"\\server\share\clip.mp4")));
        let _ = std::fs::remove_file(&beside); // our own test file
        let _ = std::fs::remove_dir(&dir);
    }
}

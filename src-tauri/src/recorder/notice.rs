//! A small "Clip saved" card in the corner of the screen you're playing on. Windows draws it directly, so it costs
//! nothing while hidden, never takes the keyboard or mouse from the game, and is left out of every recording.
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::OnceLock;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

/// The one showing now, so a newer one replaces it instead of piling up.
static SHOWING: AtomicIsize = AtomicIsize::new(0);
const CLASS: PCWSTR = w!("MeganClipNotice");
const TICK_MS: u32 = 16;
/// Fade in, stay, fade out, in milliseconds.
const IN: u32 = 140;
const STAY: u32 = 2300;
const OUT: u32 = 320;

struct Card {
    title: Vec<u16>,
    detail: Vec<u16>,
    good: bool,
    scale: f32,
    elapsed: u32,
    /// How solid it is now. Setting this makes Windows draw the whole screen again, game and all, so only when it changes.
    alpha: u8,
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

/// Shows the card on its own thread and returns at once.
pub fn show(title: &str, detail: &str, good: bool) {
    let card = Card { title: title.encode_utf16().collect(), detail: detail.encode_utf16().collect(), good, scale: 1.0, elapsed: 0, alpha: 0 };
    std::thread::spawn(move || {
        // SAFETY: plain Win32 calls on a window this thread creates and owns until its message loop ends.
        if let Err(e) = unsafe { run(card) } {
            tracing::warn!("clip notice: {e}");
        }
    });
}

unsafe fn run(mut card: Card) -> windows::core::Result<()> {
    let instance = GetModuleHandleW(None)?;
    static REGISTERED: OnceLock<u16> = OnceLock::new();
    REGISTERED.get_or_init(|| {
        let class = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(proc), hInstance: instance.into(), lpszClassName: CLASS, ..Default::default() };
        RegisterClassExW(&class)
    });

    // The screen with the game on it, measured in its own pixels.
    let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(monitor, &mut info);
    let (mut dpi, mut _y) = (96, 96);
    let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut _y);
    card.scale = dpi as f32 / 96.0;
    let scale = card.scale;
    let px = |v: f32| (v * scale).round() as i32;
    let (width, height, margin) = (px(330.0), px(64.0), px(22.0));
    let area = info.rcMonitor;

    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        CLASS,
        w!(""),
        WS_POPUP,
        area.right - width - margin,
        area.top + margin,
        width,
        height,
        None,
        None,
        Some(instance.into()),
        None,
    )?;
    let previous = SHOWING.swap(hwnd.0 as isize, Ordering::SeqCst);
    if previous != 0 {
        let _ = PostMessageW(Some(HWND(previous as _)), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(card)) as isize);
    let _ = SetWindowRgn(hwnd, Some(CreateRoundRectRgn(0, 0, width + 1, height + 1, px(16.0), px(16.0))), false);
    // Never in a clip, even of the whole screen. MEGAN_NOTICE_IN_SCREENSHOTS=1 lets a screenshot show how it looks.
    if std::env::var_os("MEGAN_NOTICE_IN_SCREENSHOTS").is_none() {
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
    }
    SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA)?;
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    SetTimer(Some(hwnd), 1, TICK_MS, None);

    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    Ok(())
}

unsafe fn card<'a>(hwnd: HWND) -> Option<&'a mut Card> {
    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Card).as_mut()
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_TIMER => {
            if let Some(c) = card(hwnd) {
                c.elapsed += TICK_MS;
                let t = c.elapsed;
                let shown = if t < IN { t as f32 / IN as f32 } else if t < IN + STAY { 1.0 } else { 1.0 - (t - IN - STAY) as f32 / OUT as f32 };
                if shown <= 0.0 {
                    let _ = DestroyWindow(hwnd);
                } else {
                    let alpha = (shown.clamp(0.0, 1.0) * 242.0) as u8;
                    if alpha != c.alpha {
                        c.alpha = alpha;
                        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
                    }
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            if let Some(c) = card(hwnd) {
                paint(hwnd, dc, c);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_DESTROY => {
            let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Card;
            if !raw.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(raw));
            }
            let _ = SHOWING.compare_exchange(hwnd.0 as isize, 0, Ordering::SeqCst, Ordering::SeqCst);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Dark card in the app's colours: a dot, the title, and one line of detail.
unsafe fn paint(hwnd: HWND, dc: HDC, c: &mut Card) {
    let px = |v: f32| (v * c.scale).round() as i32;
    let mut area = RECT::default();
    let _ = GetClientRect(hwnd, &mut area);
    let background = CreateSolidBrush(rgb(24, 13, 17));
    FillRect(dc, &area, background);
    let edge = CreateSolidBrush(rgb(74, 38, 48));
    let outline = CreateRoundRectRgn(0, 0, area.right, area.bottom, px(16.0), px(16.0));
    let _ = FrameRgn(dc, outline, edge, 1, 1);

    let dot = CreateSolidBrush(if c.good { rgb(232, 46, 92) } else { rgb(242, 181, 102) });
    let old_brush = SelectObject(dc, dot.into());
    let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
    let (cx, cy, r) = (px(22.0), area.bottom / 2, px(5.0));
    let _ = Ellipse(dc, cx - r, cy - r, cx + r + 1, cy + r + 1);

    let font = |size: f32, weight: i32| {
        CreateFontW(-px(size), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"))
    };
    let (bold, plain) = (font(15.0, 600), font(13.0, 400));
    let _ = SetBkMode(dc, TRANSPARENT);
    let flags = DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX | DT_LEFT;
    let old_font = SelectObject(dc, bold.into());
    let _ = SetTextColor(dc, rgb(246, 236, 239));
    let mut line = RECT { left: px(40.0), top: px(12.0), right: area.right - px(16.0), bottom: px(34.0) };
    DrawTextW(dc, &mut c.title, &mut line, flags);
    SelectObject(dc, plain.into());
    let _ = SetTextColor(dc, rgb(196, 170, 178));
    let mut line = RECT { left: px(40.0), top: px(33.0), right: area.right - px(16.0), bottom: px(54.0) };
    DrawTextW(dc, &mut c.detail, &mut line, flags);

    SelectObject(dc, old_font);
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    for object in [background.into(), edge.into(), dot.into(), bold.into(), plain.into(), HGDIOBJ::from(outline)] {
        let _ = DeleteObject(object);
    }
}

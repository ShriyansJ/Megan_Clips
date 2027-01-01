//! Which windows are open, and which of them are games.
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{w, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Stores and helpers that live beside games, or that Windows itself mistakes for one.
const NOT_GAMES: &[&str] = &[
    "robloxstudio", "\\play games\\", "wallpaper_engine", "\\riot client\\", "epicgameslauncher", "steamvr", "steamwebhelper", "crashreport", "crashhandler",
    "easyanticheat", "\\launcher.exe", "unins",
];
const GAME_FOLDERS: &[&str] = &["\\steamapps\\common\\"];

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct App {
    #[serde(skip)]
    pub hwnd: isize,
    #[serde(skip)]
    pub pid: u32,
    pub title: String,
    pub exe: String,
    pub game: bool,
    #[serde(skip)]
    pub minimised: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    #[serde(skip)]
    pub handle: isize,
    pub id: String,
    pub width: i32,
    pub height: i32,
    pub primary: bool,
}

fn exe_of(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?; // allowed even for games with anti-cheat
        let (mut buf, mut len) = ([0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        ok.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

unsafe extern "system" fn collect_window(h: HWND, list: LPARAM) -> BOOL {
    (*(list.0 as *mut Vec<HWND>)).push(h);
    true.into()
}

unsafe extern "system" fn collect_screen(m: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    (*(list.0 as *mut Vec<HMONITOR>)).push(m);
    true.into()
}

fn describe(h: HWND) -> Option<App> {
    unsafe {
        if !IsWindowVisible(h).as_bool() || GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_TOOLWINDOW.0 as isize != 0 {
            return None;
        }
        let mut cloaked = 0u32; // store apps keep invisible windows around
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        let minimised = IsIconic(h).as_bool();
        let mut r = RECT::default();
        if cloaked != 0 || GetWindowRect(h, &mut r).is_err() || (!minimised && (r.right - r.left < 200 || r.bottom - r.top < 150)) {
            return None;
        }
        let mut text = [0u16; 300];
        let len = GetWindowTextW(h, &mut text).max(0) as usize;
        let title = String::from_utf16_lossy(&text[..len]).trim().to_string();
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if title.is_empty() || pid == std::process::id() {
            return None;
        }
        let mut exe = exe_of(pid)?;
        if exe.to_lowercase().ends_with("\\applicationframehost.exe") {
            // Store apps are drawn inside a frame that belongs to Windows; the app is the child.
            let mut children: Vec<HWND> = Vec::new();
            let _ = EnumChildWindows(Some(h), Some(collect_window), LPARAM(&mut children as *mut _ as isize));
            pid = children.into_iter().find_map(|c| {
                let mut p = 0;
                GetWindowThreadProcessId(c, Some(&mut p));
                (p != 0 && p != pid).then_some(p)
            })?;
            exe = exe_of(pid)?;
        }
        let path = exe.to_lowercase();
        if path.contains("\\windows\\systemapps\\") || path.ends_with("\\windows\\explorer.exe") && title == "Program Manager" {
            return None;
        }
        Some(App { hwnd: h.0 as isize, pid, title, exe, game: false, minimised })
    }
}

/// Every window you could want to clip, frontmost first.
pub fn windows(always: &[String], never: &[String]) -> Vec<App> {
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect_window), LPARAM(&mut all as *mut _ as isize));
    }
    let known = windows_games();
    let mut apps: Vec<App> = all.into_iter().filter_map(describe).collect();
    for a in &mut apps {
        a.game = is_game(&a.exe, &known, always, never);
    }
    apps
}

/// What's in front on a screen: the window you're using if it's there, otherwise the one on top.
pub fn on_screen(screen: isize, always: &[String], never: &[String]) -> Option<App> {
    let on_it = |a: &App| unsafe { MonitorFromWindow(HWND(a.hwnd as _), MONITOR_DEFAULTTONEAREST) }.0 as isize == screen;
    let open: Vec<App> = windows(always, never).into_iter().filter(|a| !a.minimised && on_it(a)).collect();
    in_front(open, foreground(), |a| floats(HWND(a.hwnd as _)))
}

/// `open` is frontmost first. Overlays float above everything without being what you're using, unless it's a game.
fn in_front(open: Vec<App>, front: isize, floats: impl Fn(&App) -> bool) -> Option<App> {
    let at = open.iter().position(|a| a.hwnd == front).or_else(|| open.iter().position(|a| a.game || !floats(a)))?;
    open.into_iter().nth(at)
}

fn floats(h: HWND) -> bool {
    let style = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) };
    style & (WS_EX_TOPMOST.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0) as isize != 0
}

/// What a program calls itself, such as "Firefox": never its window's title, which says what you're doing in it.
pub fn program_name(exe: &str) -> String {
    static CACHE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    let mut cache = crate::state::lock(&CACHE);
    let names = cache.get_or_insert_with(HashMap::new);
    if let Some(name) = names.get(exe) {
        return name.clone();
    }
    let file = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
    let name = description(exe).unwrap_or_else(|| file.strip_suffix(".exe").unwrap_or(file).to_owned());
    names.insert(exe.to_owned(), name.clone());
    name
}

/// The description in a program's file, which is what Task Manager calls it.
fn description(exe: &str) -> Option<String> {
    let path = HSTRING::from(exe);
    unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return None;
        }
        let mut info = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, info.as_mut_ptr() as _).ok()?;
        // What's found points into `info`.
        let find = |what: PCWSTR| {
            let (mut at, mut len) = (std::ptr::null_mut(), 0u32);
            (VerQueryValueW(info.as_ptr() as _, what, &mut at, &mut len).as_bool() && !at.is_null() && len > 0).then_some((at, len as usize))
        };
        let (at, len) = find(w!("\\VarFileInfo\\Translation"))?;
        if len < 4 {
            return None;
        }
        let (language, page) = ((at as *const u16).read_unaligned(), (at as *const u16).add(1).read_unaligned());
        let (at, len) = find(PCWSTR(HSTRING::from(format!("\\StringFileInfo\\{language:04x}{page:04x}\\FileDescription")).as_ptr()))?;
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(at as *const u16, len));
        let text = text.split('\0').next().unwrap_or_default().trim();
        (!text.is_empty()).then(|| text.to_owned())
    }
}

pub fn foreground() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// Whether the window in front is a game, or fills its whole screen like a fullscreen game or film does.
pub fn game_in_front(always: &[String], never: &[String]) -> bool {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == std::process::id() {
            return false;
        }
        if describe(h).is_some_and(|a| is_game(&a.exe, &windows_games(), always, never)) {
            return true;
        }
        fills_screen(h).is_some() && !only_maximised(h)
    }
}

/// The screen a window covers from edge to edge, if it does.
fn covers_screen(h: HWND) -> Option<HMONITOR> {
    unsafe {
        let (mut r, mut m) = (RECT::default(), MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() });
        let screen = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let covers = GetWindowRect(h, &mut r).is_ok()
            && GetMonitorInfoW(screen, &mut m).as_bool()
            && r.left <= m.rcMonitor.left
            && r.top <= m.rcMonitor.top
            && r.right >= m.rcMonitor.right
            && r.bottom >= m.rcMonitor.bottom;
        covers.then_some(screen)
    }
}

/// The screen an app's window fills, as a fullscreen game does. Not the desktop, which fills it too.
pub fn fills_screen(h: HWND) -> Option<HMONITOR> {
    if h.is_invalid() || is_desktop(h) || unsafe { IsIconic(h) }.as_bool() {
        return None;
    }
    covers_screen(h)
}

/// Whether a window is just maximised. With a taskbar that hides itself, that covers the whole screen as a fullscreen game
/// does, but Windows puts the window's frame past every edge, and a fullscreen window has no frame.
fn only_maximised(h: HWND) -> bool {
    unsafe {
        let (mut r, mut m) = (RECT::default(), MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() });
        IsZoomed(h).as_bool()
            && GetWindowRect(h, &mut r).is_ok()
            && GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool()
            && past_every_edge(&r, &m.rcMonitor)
    }
}

fn past_every_edge(r: &RECT, screen: &RECT) -> bool {
    r.left < screen.left && r.top < screen.top && r.right > screen.right && r.bottom > screen.bottom
}

/// The desktop and taskbar fill the screen too, and aren't in the way of anything.
fn is_desktop(h: HWND) -> bool {
    let mut class = [0u16; 64];
    let len = unsafe { GetClassNameW(h, &mut class) }.max(0) as usize;
    matches!(String::from_utf16_lossy(&class[..len]).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")
}

pub fn same_program(a: HWND, b: HWND) -> bool {
    let pid = |h: HWND| {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        pid
    };
    a == b || (pid(a) != 0 && pid(a) == pid(b))
}

pub fn known_game(exe: &str, always: &[String], never: &[String]) -> bool {
    is_game(exe, &windows_games(), always, never)
}

fn is_game(exe: &str, known: &HashSet<String>, always: &[String], never: &[String]) -> bool {
    let listed = |l: &[String]| l.iter().any(|e| e.to_lowercase() == exe.to_lowercase());
    if listed(never) {
        return false;
    }
    let exe = exe.to_lowercase();
    listed(always) || (!NOT_GAMES.iter().any(|n| exe.contains(n)) && (known.contains(&exe) || GAME_FOLDERS.iter().any(|f| exe.contains(f))))
}

/// The games Windows has seen on this PC: the same list Game Mode uses, whatever store they came from.
fn windows_games() -> HashSet<String> {
    static CACHE: Mutex<Option<(Instant, HashSet<String>)>> = Mutex::new(None);
    let mut cache = crate::state::lock(&CACHE);
    if let Some((at, games)) = cache.as_ref() {
        if at.elapsed() < Duration::from_secs(30) {
            return games.clone();
        }
    }
    let read = || -> windows_registry::Result<HashSet<String>> {
        let root = windows_registry::CURRENT_USER.open("System\\GameConfigStore\\Children")?;
        let paths = root.keys()?.filter_map(|k| root.open(&k).ok()?.get_string("MatchedExeFullPath").ok());
        Ok(paths.map(|p| p.to_lowercase()).collect())
    };
    let games = read().unwrap_or_default();
    *cache = Some((Instant::now(), games.clone()));
    games
}

pub fn screens() -> Vec<Screen> {
    let mut all: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect_screen), LPARAM(&mut all as *mut _ as isize));
    }
    all.into_iter()
        .filter_map(|m| {
            let mut info = MONITORINFOEXW { monitorInfo: MONITORINFO { cbSize: std::mem::size_of::<MONITORINFOEXW>() as u32, ..Default::default() }, ..Default::default() };
            unsafe { GetMonitorInfoW(m, &mut info as *mut _ as _).ok().ok()? };
            let r = info.monitorInfo.rcMonitor;
            let end = info.szDevice.iter().position(|c| *c == 0).unwrap_or(info.szDevice.len());
            Some(Screen {
                handle: m.0 as isize,
                id: String::from_utf16_lossy(&info.szDevice[..end]),
                width: r.right - r.left,
                height: r.bottom - r.top,
                primary: info.monitorInfo.dwFlags & 1 != 0,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_maximised_window_isnt_a_fullscreen_game() {
        let rect = |left, top, right, bottom| RECT { left, top, right, bottom };
        let screen = rect(0, 0, 1920, 1080);
        assert!(past_every_edge(&rect(-8, -8, 1928, 1088), &screen)); // Discord, maximised, with a taskbar that hides itself
        assert!(!past_every_edge(&screen, &screen)); // a borderless game, or a film in fullscreen
        assert!(past_every_edge(&rect(1912, -8, 3848, 1088), &rect(1920, 0, 3840, 1080))); // on a second screen
    }

    #[test]
    fn finds_whats_in_front_on_a_screen() {
        let app = |hwnd: isize, game: bool| App { hwnd, pid: 1, title: String::new(), exe: String::new(), game, minimised: false };
        let pick = |open: &[(isize, bool)], front: isize, floating: &[isize]| {
            in_front(open.iter().map(|(h, g)| app(*h, *g)).collect(), front, |a| floating.contains(&a.hwnd)).map(|a| a.hwnd)
        };
        assert_eq!(pick(&[(1, false), (2, true)], 2, &[]), Some(2)); // the one you're using
        assert_eq!(pick(&[(1, false), (2, false)], 9, &[1]), Some(2)); // you're on another screen: overlays don't count
        assert_eq!(pick(&[(1, true), (2, false)], 9, &[1]), Some(1)); // a fullscreen game can be on top of everything
        assert_eq!(pick(&[(1, false)], 9, &[1]), None);
        assert_eq!(pick(&[], 9, &[]), None);
    }

    /// Says what's in front on each screen now.
    #[test]
    #[ignore]
    fn real_screens() {
        for s in screens() {
            let a = on_screen(s.handle, &[], &[]);
            println!("{}: {:?}", s.id, a.map(|a| (program_name(&a.exe), a.game)));
        }
    }

    #[test]
    fn programs_are_called_what_they_call_themselves() {
        assert_eq!(program_name("C:\\Windows\\explorer.exe"), "Windows Explorer");
        assert_eq!(program_name("C:\\nowhere\\Some Tool.exe"), "Some Tool");
    }

    #[test]
    fn knows_games_from_everything_else() {
        let known: HashSet<String> = ["c:\\riot games\\valorant\\live\\valorant-win64-shipping.exe", "c:\\roblox\\robloxstudiobeta.exe"].map(String::from).into();
        let game = |exe: &str, always: &[&str], never: &[&str]| {
            let own = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            is_game(exe, &known, &own(always), &own(never))
        };
        assert!(game("C:\\Riot Games\\VALORANT\\live\\VALORANT-Win64-Shipping.exe", &[], &[]));
        assert!(game("D:\\SteamLibrary\\steamapps\\common\\PEAK\\PEAK.exe", &[], &[]));
        assert!(!game("D:\\SteamLibrary\\steamapps\\common\\wallpaper_engine\\wallpaper64.exe", &[], &[]));
        assert!(!game("C:\\Roblox\\RobloxStudioBeta.exe", &[], &[]) && game("C:\\Roblox\\RobloxStudioBeta.exe", &["c:\\roblox\\robloxstudiobeta.exe"], &[]));
        assert!(!game("C:\\Apps\\Discord.exe", &[], &[]) && !game("D:\\steamapps\\common\\PEAK\\PEAK.exe", &[], &["d:\\steamapps\\common\\peak\\peak.exe"]));
    }
}

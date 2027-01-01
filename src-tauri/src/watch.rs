//! Read-only view of Windows: monitors, window positions, media playback, running game.
//! Games are only noticed by name or Steam's own "running" flag; they are never opened or touched.
use crate::brain::{Monitor, Rect, Win};
use windows::{core::*, Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, System::{Diagnostics::ToolHelp::*, Registry::*, SystemInformation::GetTickCount},
    UI::{HiDpi::*, Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO}, WindowsAndMessaging::*}}, Media::Control::*};

fn rect(r: RECT) -> Rect { Rect { l: r.left, t: r.top, r: r.right, b: r.bottom } }

pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn cb(h: HMONITOR, _: HDC, _: *mut RECT, p: LPARAM) -> BOOL {
        let out = &mut *(p.0 as *mut Vec<Monitor>);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(h, &mut i).as_bool() {
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            out.push(Monitor { r: rect(i.rcWork), scale: x as f64 / 96.0, primary: i.dwFlags & 1 != 0 });
        }
        true.into()
    }
    let mut v: Vec<Monitor> = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut v as *mut _ as isize)); }
    v
}

pub fn win_rect(id: isize) -> Option<Rect> {
    let h = HWND(id as *mut _);
    let mut r = RECT::default();
    unsafe {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() { return None; }
        DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut _, size_of::<RECT>() as u32).ok()?;
    }
    Some(rect(r))
}

/// Ordinary visible windows, front to back, without our own. Titles are never read.
pub fn windows() -> Vec<Win> {
    unsafe extern "system" fn cb(h: HWND, p: LPARAM) -> BOOL {
        let out = &mut *(p.0 as *mut Vec<Win>);
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == std::process::id() { return true.into(); }
        let Some(r) = win_rect(h.0 as isize) else { return true.into() };
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
        let ex = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
        let skip = ex & (WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE) != WINDOW_EX_STYLE(0);
        if cloaked != 0 || skip || GetWindowTextLengthW(h) == 0 || r.r - r.l < 120 || r.b - r.t < 60 { return true.into(); }
        let mut c = [0u16; 32];
        let n = GetClassNameW(h, &mut c) as usize;
        if matches!(String::from_utf16_lossy(&c[..n]).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") { return true.into(); }
        out.push(Win { id: h.0 as isize, r });
        true.into()
    }
    let mut v: Vec<Win> = vec![];
    unsafe { let _ = EnumWindows(Some(cb), LPARAM(&mut v as *mut _ as isize)); }
    v
}

pub fn game_running() -> bool {
    let mut id = 0u32;
    let mut n = 4u32;
    let steam = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Valve\\Steam"), w!("RunningAppID"), RRF_RT_REG_DWORD,
        None, Some(&mut id as *mut _ as *mut _), Some(&mut n)) };
    (steam.is_ok() && id != 0) || process_exists("VALORANT-Win64-Shipping.exe")
}

pub fn process_exists(name: &str) -> bool { process_id(name).is_some() }

pub fn process_id(name: &str) -> Option<u32> {
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return None };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        let mut found = None;
        while ok && found.is_none() {
            let end = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            if String::from_utf16_lossy(&e.szExeFile[..end]).eq_ignore_ascii_case(name) { found = Some(e.th32ProcessID); }
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        found
    }
}

pub fn local() -> std::path::PathBuf { std::env::var("LOCALAPPDATA").unwrap_or_default().into() }

/// Seconds since the keyboard or mouse was last used.
pub fn idle_secs() -> u32 {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, ..Default::default() };
    unsafe { if GetLastInputInfo(&mut i).as_bool() { GetTickCount().wrapping_sub(i.dwTime) / 1000 } else { 0 } }
}

/// Screen area of the window in front, if it belongs to `pid`.
pub fn front_window(pid: u32) -> Option<Rect> {
    unsafe {
        let h = GetForegroundWindow();
        let mut p = 0;
        GetWindowThreadProcessId(h, Some(&mut p));
        if h.is_invalid() || p != pid || IsIconic(h).as_bool() { return None; }
        let (mut r, mut o) = (RECT::default(), POINT::default());
        GetClientRect(h, &mut r).ok()?;
        if !ClientToScreen(h, &mut o).as_bool() { return None; }
        Some(Rect { l: o.x, t: o.y, r: o.x + r.right, b: o.y + r.bottom })
    }
}

pub fn is_browser(app: &str) -> bool {
    let a = app.to_lowercase();
    // Firefox reports a hash instead of its name
    ["chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "zen", "308046b0af4a39cb"].iter().any(|b| a.contains(b))
}

#[derive(Default)]
pub struct Media(Option<GlobalSystemMediaTransportControlsSessionManager>);
impl Media {
    pub fn playing(&mut self, browsers: bool) -> bool {
        if self.0.is_none() {
            self.0 = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|o| o.join()).ok();
        }
        let Some(m) = &self.0 else { return false };
        let Ok(list) = m.GetSessions() else { self.0 = None; return false };
        list.into_iter().any(|s| {
            let on = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus())
                .is_ok_and(|p| p == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
            on && (browsers || !is_browser(&s.SourceAppUserModelId().unwrap_or_default().to_string()))
        })
    }
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("ClaudeBuddy");
pub fn set_autostart(on: bool) {
    unsafe {
        if on {
            let Ok(exe) = std::env::current_exe() else { return };
            let v: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(v.as_ptr() as *const _), (v.len() * 2) as u32);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn sees_this_pc() {
        assert!(monitors().iter().any(|m| m.primary));
        windows();
        assert!(process_exists("explorer.exe"));
        assert!(!process_exists("no-such-game.exe"));
    }
    #[test] fn browsers() { assert!(is_browser("MSEdge") && !is_browser("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify")); }
}

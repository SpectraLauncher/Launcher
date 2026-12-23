//! Remembers where the game window was (place, size, maximized, fullscreen and
//! on which monitor) and puts the next game of that instance back there.
//!
//! The game never stores its window position, and its fullscreen always starts
//! on the primary monitor. So the launcher watches the window from outside while
//! the game runs, and on the next start moves it back. A game that ended in
//! fullscreen starts windowed on its monitor and is switched with the game's own
//! fullscreen key, so it goes fullscreen on that monitor. Windows only for now.

use crate::{models::{Instance, Settings}, paths};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    /// The window's normal (not maximized, not fullscreen) frame.
    pub window: Rect,
    pub maximized: bool,
    /// The monitor the game was fullscreen on, or none when it was windowed.
    pub fullscreen: Option<Rect>,
}

fn file(id: &str) -> std::path::PathBuf { paths::instance_dir(id).join("window.json") }

fn load(id: &str) -> Option<Placement> {
    serde_json::from_slice(&std::fs::read(file(id)).ok()?).ok()
}

#[cfg(windows)]
fn save(id: &str, placement: &Placement) {
    if let Ok(bytes) = serde_json::to_vec(placement) {
        let _ = std::fs::write(file(id), bytes);
    }
}

/// The placement to restore, when remembering applies to this launch. Window
/// settings made for this instance alone win over what was remembered.
pub fn remembered(id: &str, settings: &Settings, instance: &Instance) -> Option<Placement> {
    if !cfg!(windows) || !settings.remember_game_window || instance.override_window { return None; }
    load(id)
}

/// A game that ended fullscreen must start windowed, or the game puts it on the
/// primary monitor before the launcher can move it.
pub fn start_windowed(id: &str) {
    let path = paths::instance_game_dir(id).join("options.txt");
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    if text.lines().any(|line| line == "fullscreen:true") {
        let text: Vec<&str> = text.lines().map(|line| if line == "fullscreen:true" { "fullscreen:false" } else { line }).collect();
        let _ = std::fs::write(&path, text.join("\n") + "\n");
    }
}

/// Whether the player kept F11 as the fullscreen key; the launcher can only press that one.
fn fullscreen_key_is_f11(id: &str) -> bool {
    let text = std::fs::read_to_string(paths::instance_game_dir(id).join("options.txt")).unwrap_or_default();
    text.lines().find_map(|line| line.strip_prefix("key_key.fullscreen:"))
        .is_none_or(|key| key == "key.keyboard.f11" || key == "87")
}

/// Follows the game's window until the game exits: restores `restore` once the
/// window appears, then records every change. Runs on its own thread.
pub fn track(id: String, pid: u32, restore: Option<Placement>, remember: bool) {
    if !remember || !cfg!(windows) { return; }
    let press_f11 = restore.is_some_and(|p| p.fullscreen.is_some()) && fullscreen_key_is_f11(&id);
    std::thread::spawn(move || imp::track(&id, pid, restore, press_f11));
}

#[cfg(windows)]
mod imp {
    use super::{Placement, Rect};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromRect, MonitorFromWindow, MONITORINFO,
        MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::BOOL;

    fn rect(r: RECT) -> Rect { Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom } }
    fn win32(r: Rect) -> RECT { RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom } }

    pub(super) fn alive(pid: u32) -> bool {
        use sysinfo::{Pid, ProcessesToUpdate, System};
        let mut system = System::new();
        system.refresh_processes(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), true);
        system.process(Pid::from_u32(pid)).is_some()
    }

    /// The game and anything it started, so a wrapper command still finds the game.
    pub(super) fn family(root: u32) -> Vec<u32> {
        use sysinfo::{ProcessesToUpdate, System};
        let mut system = System::new();
        system.refresh_processes(ProcessesToUpdate::All, true);
        let mut found = vec![root];
        let mut grew = true;
        while grew {
            grew = false;
            for (pid, process) in system.processes() {
                let pid = pid.as_u32();
                if !found.contains(&pid) && process.parent().is_some_and(|parent| found.contains(&parent.as_u32())) {
                    found.push(pid);
                    grew = true;
                }
            }
        }
        found
    }

    /// The game's visible top-level GLFW (or LWJGL 2) window.
    pub(super) fn find(pids: &[u32]) -> Option<HWND> {
        struct Search<'a> { pids: &'a [u32], found: Option<HWND> }
        unsafe extern "system" fn each(hwnd: HWND, data: LPARAM) -> BOOL {
            let search = unsafe { &mut *(data.0 as *mut Search) };
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            if search.pids.contains(&pid) && unsafe { IsWindowVisible(hwnd) }.as_bool() {
                let mut class = [0u16; 32];
                let len = unsafe { GetClassNameW(hwnd, &mut class) } as usize;
                let class = String::from_utf16_lossy(&class[..len]);
                if class.starts_with("GLFW") || class == "LWJGL" {
                    search.found = Some(hwnd);
                    return false.into();
                }
            }
            true.into()
        }
        let mut search = Search { pids, found: None };
        let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut search as *mut Search as isize)) };
        search.found
    }

    pub(super) fn monitor_of(hwnd: HWND) -> Rect {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) };
        rect(info.rcMonitor)
    }

    /// Fullscreen is a borderless window covering its whole monitor.
    pub(super) fn is_fullscreen(hwnd: HWND) -> bool {
        let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
        let mut frame = RECT::default();
        let _ = unsafe { GetWindowRect(hwnd, &mut frame) };
        style & WS_CAPTION.0 != WS_CAPTION.0 && rect(frame) == monitor_of(hwnd)
    }

    pub(super) fn placement(hwnd: HWND) -> Option<WINDOWPLACEMENT> {
        let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        unsafe { GetWindowPlacement(hwnd, &mut placement) }.ok().map(|_| placement)
    }

    /// The window now, keeping the last normal frame while it is fullscreen.
    pub(super) fn read(hwnd: HWND, last: Option<Placement>) -> Option<Placement> {
        let now = placement(hwnd)?;
        if unsafe { IsIconic(hwnd) }.as_bool() { return last; }
        if is_fullscreen(hwnd) {
            let window = last.map(|l| l.window).unwrap_or_else(|| rect(now.rcNormalPosition));
            return Some(Placement { window, maximized: last.is_some_and(|l| l.maximized), fullscreen: Some(monitor_of(hwnd)) });
        }
        let maximized = now.showCmd == SW_SHOWMAXIMIZED.0 as u32;
        Some(Placement { window: rect(now.rcNormalPosition), maximized, fullscreen: None })
    }

    pub(super) fn restore(hwnd: HWND, target: &Placement) {
        let Some(mut placement) = placement(hwnd) else { return };
        let mut window = target.window;
        // Fullscreen goes to the monitor the window is on: centre it there first.
        if let Some(monitor) = target.fullscreen {
            if !unsafe { MonitorFromRect(&win32(monitor), MONITOR_DEFAULTTONULL) }.is_invalid() {
                let (width, height) = (window.right - window.left, window.bottom - window.top);
                let left = monitor.left + ((monitor.right - monitor.left) - width).max(0) / 2;
                let top = monitor.top + ((monitor.bottom - monitor.top) - height).max(0) / 2;
                window = Rect { left, top, right: left + width, bottom: top + height };
            }
        }
        placement.rcNormalPosition = win32(window);
        placement.showCmd = if target.maximized && target.fullscreen.is_none() { SW_SHOWMAXIMIZED.0 } else { SW_SHOWNORMAL.0 } as u32;
        // Windows pulls a frame that ended up on a missing monitor back on screen.
        let _ = unsafe { SetWindowPlacement(hwnd, &placement) };
    }

    /// Press F11 in the game window. GLFW reads the key from the scancode.
    pub(super) fn press_f11(hwnd: HWND) {
        let scancode = 0x57isize << 16;
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_KEYDOWN, WPARAM(0x7A), LPARAM(1 | scancode));
            let _ = PostMessageW(Some(hwnd), WM_KEYUP, WPARAM(0x7A), LPARAM(1 | scancode | 0xC000_0000u32 as isize));
        }
    }

    /// How often a running game's window is recorded. A change made in the
    /// last half minute before the game closes is not kept.
    const RECORD_EVERY: Duration = Duration::from_secs(30);

    pub fn track(id: &str, pid: u32, target: Option<Placement>, mut want_fullscreen: bool) {
        let started = Instant::now();
        let mut hwnd = None;
        let mut pids = vec![pid];
        let mut next_family = Instant::now();
        let mut last = super::load(id);
        let mut presses = 0;
        loop {
            let window = match hwnd.filter(|h| unsafe { IsWindow(Some(*h)) }.as_bool()) {
                Some(window) => window,
                None => {
                    // The game is gone, or never opened a window.
                    if !alive(pid) || started.elapsed() > Duration::from_secs(600) { return; }
                    // Watch closely until the window opens, so it moves at once.
                    if hwnd.is_none() && Instant::now() >= next_family {
                        pids = family(pid);
                        next_family = Instant::now() + Duration::from_secs(5);
                    }
                    let Some(found) = find(&pids) else {
                        std::thread::sleep(Duration::from_millis(250));
                        continue;
                    };
                    if hwnd.is_none() {
                        if let Some(target) = &target { restore(found, target); }
                    }
                    hwnd = Some(found);
                    found
                }
            };
            if want_fullscreen {
                // Pressed too early, the game drops the key; a late one may still
                // be queued, so wait before pressing again.
                if is_fullscreen(window) || presses >= 40 {
                    want_fullscreen = false;
                } else {
                    press_f11(window);
                    presses += 1;
                    std::thread::sleep(Duration::from_secs(3));
                    continue;
                }
            }
            if let Some(now) = read(window, last) {
                if Some(now) != last {
                    super::save(id, &now);
                    last = Some(now);
                }
            }
            std::thread::sleep(RECORD_EVERY);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn track(_: &str, _: u32, _: Option<super::Placement>, _: bool) {}
}

#[cfg(all(test, windows))]
mod tests {
    use super::{imp::*, Placement, Rect};

    /// Moves, maximizes and fullscreens a running game. Start one, then set
    /// SPECTRA_WINDOW_PID to its Java process.
    #[test]
    #[ignore = "needs a running game; set SPECTRA_WINDOW_PID"]
    fn restores_a_running_game_window() {
        let pid: u32 = std::env::var("SPECTRA_WINDOW_PID").expect("game pid").parse().unwrap();
        let hwnd = find(&family(pid)).expect("the game's window");
        let pause = || std::thread::sleep(std::time::Duration::from_secs(2));
        let target = Placement { window: Rect { left: 100, top: 80, right: 1100, bottom: 700 }, maximized: false, fullscreen: None };
        restore(hwnd, &target); pause();
        assert_eq!(read(hwnd, None), Some(target));
        let maximized = Placement { maximized: true, ..target };
        restore(hwnd, &maximized); pause();
        assert_eq!(read(hwnd, None), Some(maximized));
        restore(hwnd, &target); pause();
        press_f11(hwnd); pause(); pause();
        let full = read(hwnd, Some(target)).unwrap();
        assert!(full.fullscreen.is_some(), "F11 did not reach the game: {full:?}");
        assert_eq!(full.window, target.window, "the windowed frame is kept while fullscreen");
        press_f11(hwnd); pause(); pause();
        assert_eq!(read(hwnd, Some(full)), Some(target), "back to the same window");
        println!("WINDOW_TEST_PASS");
    }

    /// A game that ended fullscreen on another monitor starts there again.
    /// Set SPECTRA_WINDOW_PID as soon as the game process starts, and
    /// SPECTRA_WINDOW_MONITOR to "left,top,right,bottom" of a non-primary monitor.
    #[test]
    #[ignore = "needs a game that is starting; set SPECTRA_WINDOW_PID and SPECTRA_WINDOW_MONITOR"]
    fn a_starting_game_goes_fullscreen_on_its_last_monitor() {
        let pid: u32 = std::env::var("SPECTRA_WINDOW_PID").expect("game pid").parse().unwrap();
        let m: Vec<i32> = std::env::var("SPECTRA_WINDOW_MONITOR").expect("monitor").split(',').map(|v| v.parse().unwrap()).collect();
        let monitor = Rect { left: m[0], top: m[1], right: m[2], bottom: m[3] };
        let target = Placement { window: Rect { left: 100, top: 80, right: 1100, bottom: 700 }, maximized: false, fullscreen: Some(monitor) };
        std::thread::spawn(move || track("window-test", pid, Some(target), true));
        let started = std::time::Instant::now();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            if let Some(hwnd) = find(&family(pid)) {
                if is_fullscreen(hwnd) {
                    assert_eq!(monitor_of(hwnd), monitor, "fullscreen on the wrong monitor");
                    break;
                }
            }
            assert!(started.elapsed().as_secs() < 300, "the game never went fullscreen");
        }
        println!("FULLSCREEN_TEST_PASS after {}s", started.elapsed().as_secs());
    }
}

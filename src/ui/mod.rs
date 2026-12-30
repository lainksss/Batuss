//! All HWND and GDI resources stay on the message thread. Workers only post wakeups.
#![allow(unsafe_op_in_unsafe_fn)]
mod notifications;
mod releases;
const RELEASE: u32 = WM_APP + 10;
mod panel;
pub enum Update {
    Read(Inventory, bool),
    Invalidate(bool),
}
mod settings;
mod sound;
mod tray;
use crate::{
    app::Event,
    config::{Config, Device},
    i18n::Text,
    inventory::Inventory,
};
use batuss::Battery;
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, Sender},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
const ICON: u32 = WM_APP + 1;
const UPDATE: u32 = WM_APP + 2;
const OPEN: u32 = WM_APP + 3;
const DRAW: u32 = WM_APP + 4;
const REBUILD: u32 = WM_APP + 5;

static TASKBAR: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub struct Bridge {
    pub channel: RefCell<Option<(Sender<Event>, Receiver<Event>)>>,
    hwnd: usize,
    out: Sender<Update>,
}
impl Bridge {
    pub fn push(&self, i: Update) {
        if self.out.send(i).is_ok() {
            unsafe {
                PostMessageW(self.hwnd as HWND, UPDATE, 0, 0);
            }
        }
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
struct Ui {
    h: HWND,
    c: Config,
    l: Text,
    settings: bool,
    loading: bool,
    offset: usize,
    focus: usize,
    anchor: POINT,
    moved: Option<POINT>,
    scale: f32,
    rows: usize,
    icons: Vec<u32>,
    tx: Sender<Event>,
    rx: Receiver<Update>,
    edit: HWND,
    editing: usize,
    releases: releases::Checks,
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        ICON if l as u32 == NIN_BALLOONSHOW => {
            notifications::shown(w as u32);
            0
        }
        ICON | OPEN => {
            if InSendMessage() != 0 {
                PostMessageW(h, m, w, l);
            }
            0
        }
        WM_PAINT => {
            ValidateRect(h, null());
            PostMessageW(h, DRAW, 0, 0);
            0
        }
        WM_ERASEBKGND => 1,
        WM_SIZE if w == SIZE_RESTORED as usize => {
            PostMessageW(h, DRAW, 0, 0);
            0
        }
        WM_CLOSE => {
            EndMenu();
            PostQuitMessage(0);
            0
        }
        WM_SETTINGCHANGE | WM_DPICHANGED | WM_THEMECHANGED => {
            PostMessageW(h, REBUILD, 0, 0);
            0
        }
        _ if m != 0 && m == TASKBAR.load(std::sync::atomic::Ordering::Relaxed) => {
            PostMessageW(h, REBUILD, 1, 0);
            0
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}
const CLASS: &str = if crate::DEV {
    "Batuss-Dev.Tray.1"
} else {
    "Batuss.Tray.1"
};
pub fn quit() -> Result<(), Box<dyn std::error::Error>> {
    // SAFETY: address only this edition’s top-level window, even while hidden.
    unsafe {
        let h = FindWindowW(wide(CLASS).as_ptr(), null());
        if !h.is_null() && PostMessageW(h, WM_CLOSE, 0, 0) == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    Ok(())
}
pub fn run(silent: bool) -> Result<(), Box<dyn std::error::Error>> {
    if crate::DEV && cfg!(feature = "simulator") {
        return Err("Use a DEV build without simulator".into());
    }
    // SAFETY: handles are created and released on this UI thread, no callbacks borrow Ui.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = wide(CLASS);
        let old = FindWindowW(class.as_ptr(), null());
        if !old.is_null() {
            if !silent {
                PostMessageW(old, OPEN, 0, 0);
            }
            return Ok(());
        }
        TASKBAR.store(
            RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            std::sync::atomic::Ordering::Relaxed,
        );
        let h = create_panel(&class);
        if h.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let (tx, worker) = mpsc::channel();
        let (out, rx) = mpsc::channel();
        let bridge = Bridge {
            channel: RefCell::new(Some((tx.clone(), worker))),
            hwnd: h as usize,
            out,
        };
        let c = Config::load();
        c.filters();
        let mut u = Ui {
            h,
            l: Text::new(c.language),
            c,
            settings: false,
            loading: true,
            offset: 0,
            focus: usize::MAX,
            anchor: POINT::default(),
            moved: None,
            scale: 1.,
            rows: 5,
            icons: vec![],
            tx,
            rx,
            edit: null_mut(),
            editing: 0,
            releases: Default::default(),
        };
        u.sync();
        if u.icons.is_empty() {
            return Err("Could not register tray icon".into());
        }
        std::thread::spawn(move || {
            let id = bridge.hwnd;
            if let Err(e) = crate::app::monitor(Some(bridge)) {
                eprintln!("{e}");
                PostMessageW(id as HWND, WM_APP + 9, 0, 0);
            }
        });
        if !silent {
            u.open(false);
        }
        u.check_release(false);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            match msg.message {
                ICON if msg.lParam as u32 == WM_LBUTTONUP => {
                    if IsIconic(h) != 0 {
                        ShowWindow(h, SW_RESTORE);
                        SetForegroundWindow(h);
                    } else if IsWindowVisible(h) != 0 {
                        u.hide();
                    } else {
                        u.open(false)
                    }
                }
                ICON if msg.lParam as u32 == WM_RBUTTONUP => u.tray_menu(msg.wParam),
                ICON if msg.lParam as u32 == NIN_BALLOONSHOW => {
                    notifications::shown(msg.wParam as u32)
                }
                ICON => {}
                OPEN => u.open(true),

                RELEASE => u.receive_release(),
                UPDATE => {
                    u.receive_release();
                    u.check_release(false);
                    while let Ok(data) = u.rx.try_recv() {
                        match data {
                            Update::Invalidate(power) => {
                                u.loading = true;
                                if power {
                                    for d in &mut u.c.devices {
                                        d.alert_state.interrupt();
                                    }
                                }
                            }
                            Update::Read(inv, retry) => {
                                u.loading = false;
                                u.apply_readings(inv, retry);
                            }
                        }
                    }
                    u.sync();
                    if IsWindowVisible(h) != 0 && IsIconic(h) == 0 {
                        u.layout();
                    }
                    u.paint();
                }
                REBUILD | WM_THEMECHANGED => {
                    if msg.wParam == 1 {
                        u.icons.clear();
                    }
                    u.sync();
                    if IsWindowVisible(h) != 0 && IsIconic(h) == 0 {
                        u.layout();
                    }
                    u.paint();
                }
                DRAW => u.paint(),
                WM_MOUSEWHEEL => u.scroll(if (msg.wParam as i32) < 0 { 1 } else { -1 }),
                WM_KEYDOWN if !u.edit.is_null() && [13, 27].contains(&msg.wParam) => {
                    u.finish(msg.wParam == 13)
                }
                WM_KEYDOWN if u.edit.is_null() => u.key(msg.wParam),
                WM_CLOSE => break,
                WM_LBUTTONDOWN
                    if msg.hwnd == h
                        && (msg.lParam as i16 as f32) < 236. * u.scale
                        && ((msg.lParam >> 16) as i16 as f32) < 44. * u.scale =>
                {
                    let mut before = RECT::default();
                    GetWindowRect(h, &mut before);
                    let pos = GetMessagePos();
                    ReleaseCapture();
                    SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, pos as isize);
                    let mut r = RECT::default();
                    GetWindowRect(h, &mut r);
                    if r.left != before.left || r.top != before.top {
                        u.moved = Some(POINT {
                            x: r.left,
                            y: r.top,
                        });
                        u.layout();
                        u.remember_position();
                        u.paint();
                    }
                }
                WM_MOUSEMOVE if msg.hwnd == h => {
                    let mut event = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut event);
                    let next = u.hit(msg.lParam).unwrap_or(usize::MAX);
                    if next != u.focus {
                        u.focus = next;
                        u.paint();
                    }
                }
                0x02a3 if msg.hwnd == h => {
                    u.focus = usize::MAX;
                    u.paint();
                }
                WM_LBUTTONUP if msg.hwnd == h => {
                    if let Some(i) = u.hit(msg.lParam) {
                        u.focus = i;
                        if u.edit.is_null() {
                            u.key(13)
                        } else {
                            u.finish(i == u.rows);
                            if i == u.rows + 2 {
                                u.hide();
                            }
                        }
                    }
                }
                m if m == WM_APP + 9 => {
                    u.alert("unknown");
                    break;
                }
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        u.remember_position();
        u.remove_icons();
        DestroyWindow(h);
    }
    Ok(())
}
impl Ui {
    fn visible(&self) -> Vec<usize> {
        self.c
            .devices
            .iter()
            .enumerate()
            .filter(|(_, d)| self.settings || (!self.loading && !d.hidden && d.reading.is_some()))
            .map(|(i, _)| i)
            .collect()
    }
    unsafe fn alert(&self, k: &str) {
        MessageBoxW(
            self.h,
            wide(self.l.t(k)).as_ptr(),
            wide(crate::NAME).as_ptr(),
            MB_ICONWARNING,
        );
    }
    unsafe fn save(&self) {
        if self.c.filters() {
            let _ = self.tx.send(Event::Change);
        }
        if self.c.save().is_err() {
            self.alert("save")
        }
    }
    unsafe fn remember_position(&mut self) {
        if IsWindowVisible(self.h) == 0 || IsIconic(self.h) != 0 {
            return;
        }
        let mut r = RECT::default();
        if GetWindowRect(self.h, &mut r) == 0 {
            return;
        }
        let position = Some([r.left, r.top]);
        if self.c.window_position != position {
            self.c.window_position = position;
            self.save();
        }
    }
    unsafe fn hide(&mut self) {
        self.remember_position();
        ShowWindow(self.h, SW_HIDE);
    }
    unsafe fn open(&mut self, settings: bool) {
        if !self.edit.is_null() {
            self.finish(false);
        }
        if IsIconic(self.h) != 0 {
            ShowWindow(self.h, SW_RESTORE);
        }
        self.settings = settings;
        self.offset = 0;
        self.focus = usize::MAX;
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        if IsWindowVisible(self.h) == 0 {
            self.moved = self.c.window_position.map(|[x, y]| POINT { x, y });
        }
        if self.moved.is_none() {
            self.anchor = p;
        }
        self.layout();
        ShowWindow(self.h, SW_SHOW);
        SetForegroundWindow(self.h);
        SetFocus(self.h);
        self.paint();
    }
    unsafe fn layout(&mut self) {
        use windows_sys::Win32::Graphics::Dwm::*;
        let radius = DWMWCP_ROUND;
        let dark = panel::dark(self.c.theme) as i32;
        DwmSetWindowAttribute(
            self.h,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&radius as *const i32).cast(),
            4,
        );
        DwmSetWindowAttribute(
            self.h,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark as *const i32).cast(),
            4,
        );
        let p = self.moved.unwrap_or(self.anchor);
        let mon = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(mon, &mut info);
        let r = info.rcWork;
        let mut dpi = 96;
        let mut y = 96;
        GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dpi, &mut y);
        self.scale = dpi as f32 / 96.;
        let banner = if self.releases.tag.is_some() { 38 } else { 0 };
        let capacity = (((r.bottom - r.top - 24) as f32 / self.scale - 56. - banner as f32) / 42.)
            .clamp(1., 7.) as usize;
        self.rows = self.visible().len().clamp(1, 7).min(capacity);
        let w = self.px(350).min(r.right - r.left);
        let ht = self.px(56 + banner + 42 * self.rows as i32);
        let x = self
            .moved
            .map_or_else(|| p.x - w / 2, |pt| pt.x)
            .min(r.right - w - 6)
            .max(r.left);
        let yy = self
            .moved
            .map_or_else(|| p.y - ht - 12, |pt| pt.y)
            .min(r.bottom - ht - 6)
            .max(r.top);
        SetWindowPos(
            self.h,
            null_mut(),
            x,
            yy,
            w,
            ht,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
}
unsafe fn create_panel(class: &[u16]) -> HWND {
    let inst = GetModuleHandleW(null());
    let wc = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: inst,
        hIcon: tray::brand(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..Default::default()
    };
    RegisterClassW(&wc);
    CreateWindowExW(
        WS_EX_APPWINDOW,
        class.as_ptr(),
        wide(crate::NAME).as_ptr(),
        WS_POPUP | WS_BORDER | WS_CLIPCHILDREN | WS_MINIMIZEBOX,
        0,
        0,
        390,
        300,
        null_mut(),
        null_mut(),
        inst,
        null(),
    )
}

#[test]
#[ignore = "Requires an interactive Windows desktop"]
fn panel_survives_deactivation() {
    // SAFETY: the test owns this window and its class on the test thread.
    unsafe {
        let class = wide("Batuss-Dev.PanelTest");
        let h = create_panel(&class);
        assert!(!h.is_null());
        let styles = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        assert_ne!(styles & WS_EX_APPWINDOW, 0);
        assert_eq!(styles & (WS_EX_TOPMOST | WS_EX_TOOLWINDOW), 0);
        SetWindowPos(
            h,
            null_mut(),
            -32000,
            -32000,
            350,
            140,
            SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW,
        );
        SendMessageW(h, WM_ACTIVATE, WA_INACTIVE as usize, 0);
        let visible = IsWindowVisible(h);
        DestroyWindow(h);
        UnregisterClassW(class.as_ptr(), GetModuleHandleW(null()));
        assert_ne!(visible, 0);
    }
}

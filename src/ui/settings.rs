use super::*;
use windows_sys::Win32::UI::Controls::Dialogs::*;
unsafe fn item(m: HMENU, id: usize, name: &str, on: bool) {
    AppendMenuW(
        m,
        if on { MF_CHECKED } else { 0 },
        id,
        wide(&name.replace('&', "&&")).as_ptr(),
    );
}
unsafe fn popup(m: HMENU, h: HWND) -> usize {
    let mut p = POINT::default();
    GetCursorPos(&mut p);
    SetForegroundWindow(h);
    let id = TrackPopupMenu(
        m,
        TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
        p.x,
        p.y,
        0,
        h,
        null(),
    );
    DestroyMenu(m);
    PostMessageW(h, WM_NULL, 0, 0);
    id as usize
}
unsafe fn group(m: HMENU, title: &str, items: &[&str], base: usize, current: usize) {
    let sub = CreatePopupMenu();
    for (i, label) in items.iter().enumerate() {
        item(sub, base + i, label, current == i);
    }
    AppendMenuW(m, MF_POPUP, sub as usize, wide(title).as_ptr());
}
impl Ui {
    pub(super) unsafe fn general(&mut self) {
        let m = CreatePopupMenu();
        let t = |k| self.l.t(k);
        group(
            m,
            t("language"),
            &[t("system"), "Français", "English"],
            10,
            self.c.language,
        );
        group(
            m,
            t("theme"),
            &[t("system"), t("light"), t("dark")],
            20,
            self.c.theme,
        );
        item(m, 30, t("main"), !self.c.hide_main);
        item(m, 31, t("quit"), false);
        match popup(m, self.h) {
            31 => {
                SendMessageW(self.h, WM_CLOSE, 0, 0);
                return;
            }
            v @ 10..=12 => {
                self.c.language = v - 10;
                self.l = Text::new(self.c.language);
            }
            v @ 20..=22 => self.c.theme = v - 20,
            30 => self.c.hide_main = !self.c.hide_main,
            _ => return,
        }
        self.save();
        self.sync();
        self.paint()
    }
    pub(super) unsafe fn tray_menu(&mut self, id: usize) {
        let m = CreatePopupMenu();
        let t = |k| self.l.t(k);
        let index = pinned_device(&self.c.devices, id);
        if let Some(i) = index {
            item(
                m,
                4,
                &format!("{} · {}", t("unpin"), self.c.devices[i].name()),
                false,
            );
            AppendMenuW(m, MF_SEPARATOR, 0, null());
        }
        item(m, 1, t("refresh"), false);
        item(m, 2, t("settings"), false);
        item(m, 3, t("quit"), false);
        match popup(m, self.h) {
            1 => {
                let _ = self.tx.send(Event::Change);
            }
            4 => {
                if let Some(i) = index {
                    self.c.devices[i].pin = false;
                    self.save();
                    self.sync();
                    self.paint();
                }
            }
            2 => self.open(true),
            3 => {
                SendMessageW(self.h, WM_CLOSE, 0, 0);
            }
            _ => {}
        }
    }
    pub(super) unsafe fn menu(&mut self, index: Option<usize>) {
        let Some(i) = index else { return };
        let m = CreatePopupMenu();
        let t = |k| self.l.t(k);
        let d = &self.c.devices[i];
        item(m, 8, t("pin_percent"), d.pin && d.mode == 1);
        item(m, 1, t("show"), !d.hidden);
        item(m, 2, t("pin"), d.pin);
        item(m, 3, t("rename"), false);
        group(
            m,
            t("icon"),
            &[
                t("auto"),
                t("mouse"),
                t("keyboard"),
                t("headset"),
                t("controller"),
                t("device"),
            ],
            10,
            d.kind,
        );
        group(
            m,
            t("mode"),
            &[
                t("icon"),
                t("number"),
                t("gauge"),
                t("colored"),
                t("combined"),
            ],
            20,
            d.mode,
        );
        item(m, 4, t("import"), false);
        item(m, 5, t("up"), false);
        item(m, 6, t("down"), false);
        item(m, 7, t("reset"), false);
        let count = self.c.devices.len();
        let d = &mut self.c.devices[i];
        match popup(m, self.h) {
            8 => toggle_number(d),
            1 => d.hidden = !d.hidden,
            2 => d.pin = !d.pin,
            3 => {
                self.editing = i;
                self.edit = CreateWindowExW(
                    WS_EX_CLIENTEDGE,
                    wide("EDIT").as_ptr(),
                    wide(d.name()).as_ptr(),
                    WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
                    self.px(16),
                    self.px(54 + self.focus as i32 * 42),
                    self.px(312),
                    self.px(32),
                    self.h,
                    null_mut(),
                    GetModuleHandleW(null()),
                    null(),
                );
                SendMessageW(self.edit, 0xc5, 64, 0);
                SendMessageW(self.edit, 0xb1, 0, -1);
                SetFocus(self.edit);
                return;
            }
            4 => {
                let mut buf = [0u16; 1024];
                let filter = wide("PNG / ICO\0*.png;*.ico\0");
                let mut of = OPENFILENAMEW {
                    lStructSize: size_of::<OPENFILENAMEW>() as u32,
                    hwndOwner: self.h,
                    lpstrFile: buf.as_mut_ptr(),
                    nMaxFile: 1024,
                    lpstrFilter: filter.as_ptr(),
                    Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT,
                    ..Default::default()
                };
                let ok = GetOpenFileNameW(&mut of) != 0;
                ShowWindow(self.h, SW_SHOW);
                if !ok {
                    return;
                }
                let path = String::from_utf16_lossy(
                    &buf[..buf.iter().position(|v| *v == 0).unwrap_or(1024)],
                );
                let id = std::time::UNIX_EPOCH
                    .elapsed()
                    .unwrap_or_default()
                    .as_nanos() as u64;
                if tray::load(std::path::Path::new(&path))
                    .and_then(|img| {
                        std::fs::create_dir_all(crate::config::dir().join("icons"))
                            .map_err(|_| ())?;
                        img.save(tray::path(id)).map_err(|_| ())
                    })
                    .is_err()
                {
                    self.alert("invalid");
                    return;
                }
                d.icon = id;
            }
            5 if i > 0 => self.c.devices.swap(i, i - 1),
            6 if i + 1 < count => self.c.devices.swap(i, i + 1),
            7 => {
                d.kind = 0;
                d.mode = 0;
                d.alias.clear();
                d.icon = 0;
                d.hidden = false;
                d.pin = false;
            }
            v @ 10..=15 => {
                d.kind = v - 10;
                d.icon = 0;
            }
            v @ 20..=24 => {
                d.mode = v - 20;
                d.pin = true;
            }
            _ => return,
        }
        self.save();
        self.sync();
        self.layout();
        self.paint();
    }
    pub(super) unsafe fn finish(&mut self, apply: bool) {
        if self.edit.is_null() {
            return;
        }
        if apply {
            let mut b = [0u16; 128];
            let n = GetWindowTextW(self.edit, b.as_mut_ptr(), 128);
            self.c.devices[self.editing].alias = String::from_utf16_lossy(&b[..n as usize])
                .trim()
                .chars()
                .take(64)
                .collect();
            self.save();
            self.sync();
        }
        DestroyWindow(self.edit);
        self.edit = null_mut();
        SetFocus(self.h);
        self.paint();
    }
}
fn toggle_number(d: &mut Device) {
    d.pin = !(d.pin && d.mode == 1);
    d.mode = 1;
}
#[test]
fn pin_numbers_independently() {
    let mut a = Device::default();
    let mut b = Device::default();
    toggle_number(&mut a);
    toggle_number(&mut b);
    assert!(a.pin && b.pin && a.mode == 1 && b.mode == 1);
    toggle_number(&mut a);
    assert!(!a.pin && b.pin);
}
fn pinned_device(devices: &[Device], id: usize) -> Option<usize> {
    id.checked_sub(2)
        .filter(|&i| devices.get(i).is_some_and(|d| d.pin))
}

#[test]
fn tray_menu_targets_only_the_selected_device() {
    let mut devices = [Device::default(), Device::default()];
    for d in &mut devices {
        d.pin = true;
        d.mode = 4;
    }
    assert_eq!(pinned_device(&devices, 1), None);
    let index = pinned_device(&devices, 3).unwrap();
    devices[index].pin = false;
    assert!(devices[0].pin);
    assert!(!devices[1].hidden);
    assert_eq!(pinned_device(&devices, 3), None);
    assert_eq!(pinned_device(&devices, 2), Some(0));
}

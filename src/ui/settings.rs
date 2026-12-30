use super::*;
use windows_sys::Win32::UI::Controls::Dialogs::*;
pub(super) unsafe fn item(m: HMENU, id: usize, name: &str, on: bool) {
    AppendMenuW(
        m,
        if on { MF_CHECKED } else { 0 },
        id,
        wide(&name.replace('&', "&&")).as_ptr(),
    );
}
pub(super) unsafe fn popup(m: HMENU, h: HWND) -> usize {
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
        self.notification_menu(m, None);
        if !crate::DEV {
            item(m, 32, t("startup"), crate::startup::enabled());
        }
        self.release_menu(m);
        item(m, 30, t("main"), !self.c.hide_main);
        item(m, 31, t("quit"), false);
        match popup(m, self.h) {
            cmd @ 90..=520 => {
                self.apply_rule(None, cmd);
                return;
            }
            32 if !crate::DEV => {
                if !crate::startup::set(!crate::startup::enabled()) {
                    self.alert("startup_error");
                }
                return;
            }
            id @ 33..=37 => {
                self.release_command(id);
                return;
            }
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
        self.notification_menu(m, Some(i));
        item(m, 4, t("import"), false);
        item(m, 5, t("up"), false);
        item(m, 6, t("down"), false);
        item(m, 7, t("reset"), false);
        let count = self.c.devices.len();
        let d = &mut self.c.devices[i];
        match popup(m, self.h) {
            cmd @ 90..=520 => {
                self.apply_rule(Some(i), cmd);
                return;
            }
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
use crate::alerts::Rules;
pub(super) unsafe fn submenu(parent: HMENU, caption: &str) -> HMENU {
    let sub = CreatePopupMenu();
    AppendMenuW(parent, MF_POPUP, sub as usize, wide(caption).as_ptr());
    sub
}
pub(super) unsafe fn disabled(m: HMENU, label: &str) {
    AppendMenuW(m, MF_GRAYED, 0, wide(label).as_ptr());
}
fn adjust(mut rules: Rules, command: usize) -> Option<Rules> {
    match command {
        92 => rules.enabled = !rules.enabled,

        94 => rules.low = None,
        95 => rules.critical = None,
        96 | 97 => {
            // Native levels only use the enabled flags. Keep the saved pair valid
            // even if the global percentage settings used extreme thresholds.
            let low = rules.low.is_some() ^ (command == 96);
            let critical = rules.critical.is_some() ^ (command == 97);
            rules.low = low.then_some(20);
            rules.critical = critical.then_some(5);
        }
        100..=200 => rules.low = Some((command - 100) as u8),
        300..=400 => rules.critical = Some((command - 300) as u8),
        500..=503 => rules.reminders = (command - 500) as u8,
        510..=513 => rules.minutes = [15, 30, 60, 120][command - 510],
        _ => return None,
    }
    rules.valid().then_some(rules)
}
impl Ui {
    unsafe fn notification_menu(&self, parent: HMENU, index: Option<usize>) {
        let t = |k| self.l.t(k);
        let menu = submenu(parent, t("notifications"));
        let device = index.map(|i| &self.c.devices[i]);
        let rules = device.and_then(|d| d.alerts).unwrap_or(self.c.defaults);
        if let Some(d) = device {
            if !self.c.notifications {
                disabled(menu, t("master_off"));
            }
            item(menu, 91, t("inherit"), d.alerts.is_none());
            item(menu, 92, t("device_alert"), rules.enabled);
        } else {
            item(menu, 90, t("master"), self.c.notifications);
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        match device.map(|d| d.reading) {
            None | Some(Some(Battery::Percent(_))) => {
                for (key, value, base, disable) in [
                    ("battery_low", rules.low, 100, 94),
                    ("battery_critical", rules.critical, 300, 95),
                ] {
                    let label = value.map_or_else(
                        || t("off").to_owned(),
                        |v| self.l.level(Some(Battery::Percent(v))),
                    );
                    let threshold = submenu(menu, &format!("{} · {label}", t(key)));
                    item(threshold, disable, t("off"), value.is_none());
                    for start in (0..100).step_by(10) {
                        let end = if start == 90 { 100 } else { start + 9 };
                        let options = (start..=end)
                            .filter(|n| adjust(rules, base + n).is_some())
                            .collect::<Vec<_>>();
                        if options.is_empty() {
                            continue;
                        }
                        let range = submenu(
                            threshold,
                            &format!("{}–{}", options[0], options[options.len() - 1]),
                        );
                        for n in options {
                            item(
                                range,
                                base + n,
                                &self.l.level(Some(Battery::Percent(n as u8))),
                                value == Some(n as u8),
                            );
                        }
                    }
                }
            }
            Some(Some(Battery::Level(_))) => {
                item(menu, 96, t("Low"), rules.low.is_some());
                item(
                    menu,
                    97,
                    if device.is_some_and(|d| d.source == "XInput") {
                        t("Empty")
                    } else {
                        t("Critical")
                    },
                    rules.critical.is_some(),
                );
            }
            Some(Some(Battery::Scale { maximum, .. })) if maximum > 0 => {
                if maximum >= 2 {
                    item(menu, 96, &format!("1/{maximum}"), rules.low.is_some());
                }
                item(menu, 97, &format!("0/{maximum}"), rules.critical.is_some());
            }
            _ => disabled(menu, t("no_level")),
        }
        let level = if rules.sound {
            self.l.level(Some(Battery::Percent(rules.volume)))
        } else {
            t("off").into()
        };
        item(
            menu,
            93,
            &format!("{} · {level}…", t("sound_settings")),
            rules.sound,
        );
        group(
            menu,
            t("reminders"),
            &[t("off"), "1", "2", "3"],
            500,
            rules.reminders as usize,
        );
        let intervals = submenu(menu, t("interval"));
        for (i, n) in [15u16, 30, 60, 120].into_iter().enumerate() {
            item(
                intervals,
                510 + i,
                &t("pattern_min").replace("{n}", &n.to_string()),
                rules.minutes == n,
            );
        }
        disabled(menu, t("charge_unavailable"));
    }
    unsafe fn apply_rule(&mut self, index: Option<usize>, cmd: usize) {
        if cmd == 93 {
            self.sound_settings(index);
            return;
        }
        if let Some(i) = index {
            let d = &mut self.c.devices[i];
            d.alerts = if cmd == 91 {
                None
            } else {
                let Some(r) = adjust(d.alerts.unwrap_or(self.c.defaults), cmd) else {
                    return;
                };
                Some(r)
            };
        } else {
            if cmd == 90 {
                self.c.notifications = !self.c.notifications;
            } else if let Some(r) = adjust(self.c.defaults, cmd) {
                self.c.defaults = r;
            } else {
                return;
            }
        }
        for (i, d) in self.c.devices.iter_mut().enumerate() {
            if index.is_some_and(|target| target != i)
                || (index.is_none() && cmd != 90 && d.alerts.is_some())
            {
                continue;
            }
            if cmd == 90 {
                d.alert_state.interrupt();
            } else {
                d.alert_state = Default::default();
            }
            if self.c.notifications && !self.loading {
                // Establish the new baseline silently using the existing reading.
                d.alert_state.observe(
                    d.alerts.unwrap_or(self.c.defaults),
                    d.reading,
                    std::time::Instant::now(),
                );
            }
        }
        self.save();
    }
}
#[test]
fn threshold_menu_preserves_order() {
    let r = Rules::default();
    assert!(adjust(r, 105).is_none());
    assert!(adjust(r, 320).is_none());
    assert_eq!(adjust(r, 300).unwrap().critical, Some(0));
    assert_eq!(adjust(r, 200).unwrap().low, Some(100));
}

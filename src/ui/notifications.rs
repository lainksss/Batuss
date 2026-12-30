use super::*;
use crate::alerts::Notice;
use std::time::Instant;

impl Ui {
    pub(super) unsafe fn apply_readings(&mut self, inv: Inventory, retry: bool) {
        // A targeted retry republishes a snapshot. Other devices have no new sample.
        let previous = if retry {
            self.c
                .devices
                .iter()
                .map(|d| (d.id.clone(), d.reading))
                .collect::<Vec<_>>()
        } else {
            vec![]
        };
        let mut dirty = self.c.update(inv);
        let mut pending = Vec::new();
        let now = Instant::now();
        if self.c.notifications {
            for (i, d) in self.c.devices.iter_mut().enumerate() {
                if retry
                    && previous
                        .iter()
                        .any(|(id, b)| id == &d.id && *b == d.reading)
                {
                    continue;
                }
                let rules = d.alerts.unwrap_or(self.c.defaults);
                let before = d.alert_state.handled;
                if let Some(notice) = d.alert_state.observe(rules, d.reading, now) {
                    let title = self.l.t(match notice {
                        Notice::Low => "battery_low",
                        Notice::Critical => "battery_critical",
                    });
                    pending.push((
                        i as u32 + 2,
                        title.to_owned(),
                        format!("{} · {}", d.name(), self.l.level(d.reading)),
                        if rules.sound { rules.volume } else { 0 },
                    ));
                }
                dirty |= !d.temporary && before != d.alert_state.handled;
            }
        }
        if dirty {
            self.save();
        }
        if !pending.is_empty() {
            self.sync();
            for (id, title, body, sound) in pending {
                if let Some(&icon) = self.icons.iter().find(|&&i| i == id).or(self.icons.first()) {
                    notify(self.h, icon, &title, &body, sound);
                }
            }
        }
    }
}
fn copy_text(buf: &mut [u16], value: &str) {
    let mut pos = 0;
    for ch in value.chars() {
        if pos + ch.len_utf16() >= buf.len() {
            break;
        }
        pos += ch.encode_utf16(&mut buf[pos..]).len();
    }
    buf[pos] = 0;
}
unsafe fn notify(h: HWND, id: u32, title: &str, body: &str, volume: u8) {
    let mut n = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: h,
        uID: id,
        uFlags: NIF_INFO,
        dwInfoFlags: NIIF_WARNING | NIIF_RESPECT_QUIET_TIME | NIIF_NOSOUND,
        ..Default::default()
    };
    copy_text(&mut n.szInfoTitle, title);
    copy_text(&mut n.szInfo, body);
    // Windows owns delivery and quiet hours. Never retry a suppressed notification.
    // Only the shell's display callback can trigger automatic audio.
    PENDING.with_borrow_mut(|p| {
        p.retain(|_, (_, at)| at.elapsed().as_secs() < 30);
        p.remove(&id);
        if volume > 0 {
            p.insert(id, (volume, Instant::now()));
        }
    });
    if Shell_NotifyIconW(NIM_MODIFY, &n) == 0 {
        PENDING.with_borrow_mut(|p| p.remove(&id));
        eprintln!("Windows rejected battery notification");
    }
}
#[test]
fn truncate_on_unicode_boundaries() {
    let mut buf = [0; 3];
    copy_text(&mut buf, "A🔋");
    assert_eq!(buf, [65, 0, 0]);
}
thread_local! {
    static PENDING:RefCell<std::collections::HashMap<u32,(u8,Instant)>>=RefCell::new(std::collections::HashMap::new());
}
pub(super) unsafe fn shown(id: u32) {
    let Some((volume, time)) = PENDING.with_borrow_mut(|p| p.remove(&id)) else {
        return;
    };
    let mut state = 0;
    if time.elapsed().as_secs() < 30
        && SHQueryUserNotificationState(&mut state) == 0
        && state == QUNS_ACCEPTS_NOTIFICATIONS
    {
        sound::play(volume);
    }
}

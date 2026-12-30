use super::settings::{disabled, item, popup, submenu};
use super::*;
use crate::updates::{self, Failure, Outcome, VERSION};
#[derive(Default)]
pub(super) struct Checks {
    pub tag: Option<String>,
    waiting: Option<Receiver<Outcome>>,
    manual: bool,
}
impl Ui {
    pub(super) unsafe fn check_release(&mut self, manual: bool) {
        if self.releases.waiting.is_some() {
            self.releases.manual |= manual;
            return;
        }
        if !manual {
            let now = updates::now();
            if !self.c.updates.due(now) {
                return;
            }
            self.c.updates.last_attempt = Some(now);
            if self.c.save().is_err() {
                return;
            }
        }
        let (tx, rx) = mpsc::channel();
        self.releases.manual = manual;
        self.releases.waiting = Some(rx);
        let hwnd = self.h as usize;
        std::thread::spawn(move || {
            let _ = tx.send(updates::check());
            // The window owns the receiving end and outlives the interactive session.
            PostMessageW(hwnd as HWND, RELEASE, 0, 0);
        });
    }
    pub(super) unsafe fn receive_release(&mut self) {
        let Some(rx) = &self.releases.waiting else {
            return;
        };
        let Ok(outcome) = rx.try_recv() else { return };
        self.releases.waiting = None;
        let manual = self.releases.manual;
        let message = match outcome {
            Ok(Some(tag)) => {
                if manual || self.c.updates.ignored.as_ref() != Some(&tag) {
                    self.releases.tag = Some(tag);
                }
                None
            }
            Ok(None) => {
                self.releases.tag = None;
                Some("current")
            }
            Err(Failure::Unavailable) => Some("offline_update"),
            Err(Failure::Invalid) => Some("invalid_update"),
        };
        if manual && let Some(key) = message {
            let offline = key == "offline_update";
            let result = MessageBoxW(
                self.h,
                wide(self.l.t(key)).as_ptr(),
                wide(self.l.t("updates")).as_ptr(),
                if offline { MB_YESNO } else { MB_OK },
            );
            if offline && result == IDYES {
                browse(self.h, None);
            }
        }
        if IsWindowVisible(self.h) != 0 && IsIconic(self.h) == 0 {
            self.layout();
            self.paint();
        }
    }
    pub(super) unsafe fn release_menu(&self, parent: HMENU) {
        let m = submenu(parent, &format!("{} · v{VERSION}", self.l.t("updates")));
        item(m, 33, self.l.t("auto_check"), self.c.updates.automatic);
        if self.releases.waiting.is_some() {
            disabled(m, self.l.t("checking"))
        } else {
            item(m, 34, self.l.t("check_now"), false);
        }
        if self.releases.tag.is_some() {
            self.actions(m);
        }
    }
    unsafe fn actions(&self, m: HMENU) {
        for (id, key) in [(35, "update"), (36, "later"), (37, "ignore")] {
            item(m, id, self.l.t(key), false);
        }
    }
    pub(super) unsafe fn release_actions(&mut self) {
        let m = CreatePopupMenu();
        self.actions(m);
        let cmd = popup(m, self.h);
        self.release_command(cmd);
    }
    pub(super) unsafe fn release_command(&mut self, cmd: usize) {
        match cmd {
            33 => {
                self.c.updates.automatic = !self.c.updates.automatic;
                self.save();
                self.check_release(false);
            }
            34 => self.check_release(true),
            35 => {
                if let Some(tag) = &self.releases.tag {
                    browse(self.h, Some(tag));
                }
            }
            36 => self.releases.tag = None,
            37 => {
                self.c.updates.ignored = self.releases.tag.take();
                self.save();
            }
            _ => return,
        }
        self.layout();
        self.paint();
    }
}
unsafe fn browse(h: HWND, tag: Option<&str>) {
    let mut url = updates::RELEASES.to_string();
    if let Some(tag) = tag {
        url.push_str("/tag/");
        url.push_str(tag);
    }
    ShellExecuteW(
        h,
        wide("open").as_ptr(),
        wide(&url).as_ptr(),
        null(),
        null(),
        SW_SHOWNORMAL,
    );
}

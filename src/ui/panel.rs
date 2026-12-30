use super::*;
pub(super) unsafe fn dark(theme: usize) -> bool {
    is_dark(theme, "AppsUseLightTheme")
}
pub(super) unsafe fn is_dark(theme: usize, value: &str) -> bool {
    use windows_sys::Win32::System::Registry::*;
    let mut light = 1u32;
    let mut size = 4;
    if theme == 0 {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            wide(value).as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut light as *mut u32).cast(),
            &mut size,
        );
    }
    theme == 2 || light == 0
}
pub(super) unsafe fn fill(dc: HDC, r: RECT, color: u32) {
    let brush = CreateSolidBrush(color);
    FillRect(dc, &r, brush);
    DeleteObject(brush);
}
pub(super) unsafe fn label(
    dc: HDC,
    mut r: RECT,
    s: &str,
    size: i32,
    color: u32,
    symbol: bool,
    align: u32,
) {
    let family = if symbol {
        "Segoe Fluent Icons"
    } else {
        "Segoe UI"
    };
    let font = CreateFontW(
        -size.abs(),
        0,
        0,
        0,
        if !symbol && size < 0 { 700 } else { 400 },
        0,
        0,
        0,
        1,
        0,
        0,
        4,
        0,
        wide(family).as_ptr(),
    );
    let old = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, color);
    DrawTextW(
        dc,
        wide(s).as_ptr(),
        -1,
        &mut r,
        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX | align,
    );
    SelectObject(dc, old);
    DeleteObject(font);
}
pub(super) fn accent(b: Option<Battery>, dark: bool) -> u32 {
    match b {
        Some(Battery::Percent(0..=10)) => 0x5757ed,
        Some(Battery::Percent(11..=25)) => 0x168be4,
        _ if dark => 0xc4e45e,
        _ => 0x725700,
    }
}
impl Ui {
    pub(super) unsafe fn paint(&mut self) {
        if IsWindowVisible(self.h) == 0 || IsIconic(self.h) != 0 {
            return;
        }
        let v = self.visible();
        self.offset = self.offset.min(v.len().saturating_sub(self.rows));
        let target = GetDC(self.h);
        let dc = CreateCompatibleDC(target);
        let mut area = RECT::default();
        GetClientRect(self.h, &mut area);
        let bmp = CreateCompatibleBitmap(target, area.right, area.bottom);
        let prev = SelectObject(dc, bmp);
        let dark = dark(self.c.theme);
        let (bg, fg, muted, rule, hover) = if dark {
            (0x282828, 0xffffff, 0xcccccc, 0x414141, 0x383838)
        } else {
            (0xfafafa, 0x1b1b1b, 0x555555, 0xe5e5e5, 0xececec)
        };
        let rect = |x, y, w, h| RECT {
            left: self.px(x),
            top: self.px(y),
            right: self.px(x + w),
            bottom: self.px(y + h),
        };
        let text = |x, y, w, h, s: &str, size, col, sym, align| {
            label(dc, rect(x, y, w, h), s, self.px(size), col, sym, align)
        };
        let t = |k| self.l.t(k);
        fill(dc, area, bg);
        text(
            16,
            0,
            210,
            44,
            if self.settings {
                t("settings")
            } else {
                "Batuss"
            },
            -14,
            fg,
            false,
            0,
        );
        let buttons = if !self.edit.is_null() {
            ["\u{e73e}", "\u{e7a7}", "\u{e711}"]
        } else if self.settings {
            ["\u{e72b}", "\u{e712}", "\u{e711}"]
        } else {
            ["\u{e72c}", "\u{e713}", "\u{e711}"]
        };
        for (i, glyph) in buttons.iter().enumerate() {
            let x = 236 + 36 * i as i32;
            if self.focus == self.rows + i {
                fill(dc, rect(x, 6, 32, 32), hover);
            }
            text(
                x,
                6,
                32,
                32,
                glyph,
                if i == 2 { 12 } else { 16 },
                fg,
                true,
                DT_CENTER,
            );
        }
        fill(dc, rect(0, 44, 350, 1), rule);
        if v.is_empty() {
            text(
                12,
                48,
                326,
                42,
                if self.loading {
                    t("pending")
                } else {
                    t("empty")
                },
                14,
                muted,
                false,
                DT_CENTER,
            );
        }
        for (i, &idx) in v.iter().skip(self.offset).take(self.rows).enumerate() {
            let d = &self.c.devices[idx];
            let y = 49 + 42 * i as i32;
            if self.focus == i {
                fill(dc, rect(5, y + 1, 338, 40), hover);
            }
            if let Some(icon) = tray::custom(d) {
                DrawIconEx(
                    dc,
                    self.px(16),
                    self.px(y + 12),
                    icon,
                    self.px(18),
                    self.px(18),
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
                DestroyIcon(icon);
            } else {
                text(14, y, 22, 42, d.glyph(), 18, fg, true, DT_CENTER);
            }
            let level = if self.loading {
                t("pending").to_owned()
            } else {
                self.l.level(d.reading)
            };
            let percent = !self.loading && matches!(d.reading, Some(Battery::Percent(0..=100)));
            text(
                48,
                y,
                if percent { 196 } else { 166 },
                42,
                d.name(),
                14,
                fg,
                false,
                0,
            );
            if percent && let Some(Battery::Percent(n)) = d.reading {
                let glyph = char::from_u32(0xe850 + u32::from(n) / 10)
                    .unwrap()
                    .to_string();
                text(
                    250,
                    y,
                    26,
                    42,
                    &glyph,
                    21,
                    if n <= 10 { accent(d.reading, dark) } else { fg },
                    true,
                    DT_CENTER,
                );
            }
            text(
                if percent { 278 } else { 217 },
                y,
                if percent { 54 } else { 115 },
                42,
                &level,
                14,
                if percent { fg } else { muted },
                false,
                DT_RIGHT,
            );
        }
        if v.len() > self.rows {
            let h = (42 * self.rows) as i32;
            fill(
                dc,
                rect(
                    344,
                    49 + h * self.offset as i32 / v.len() as i32,
                    2,
                    h * self.rows as i32 / v.len() as i32,
                ),
                muted,
            );
        }
        if let Some(tag) = &self.releases.tag {
            let y = 53 + 42 * self.rows as i32;
            if self.focus == self.rows + 3 {
                fill(dc, rect(5, y, 338, 34), hover);
            }
            text(
                16,
                y,
                316,
                34,
                &format!(
                    "{}   v{} → {}   …",
                    t("update"),
                    crate::updates::VERSION,
                    tag
                ),
                14,
                fg,
                false,
                0,
            );
        }
        BitBlt(target, 0, 0, area.right, area.bottom, dc, 0, 0, SRCCOPY);
        SelectObject(dc, prev);
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(self.h, target);
    }
    pub(super) unsafe fn scroll(&mut self, step: isize) {
        self.offset = self.offset.saturating_add_signed(step);
        self.paint();
    }
    pub(super) fn hit(&self, pos: isize) -> Option<usize> {
        let x = ((pos as i16) as f32 / self.scale) as i32;
        let y = (((pos >> 16) as i16) as f32 / self.scale) as i32;
        if (5..40).contains(&y) && (236..344).contains(&x) {
            return Some(self.rows + (x - 236) as usize / 36);
        }
        if self.releases.tag.is_some() && y >= 53 + 42 * self.rows as i32 && self.edit.is_null() {
            return Some(self.rows + 3);
        }
        if y >= 49 && (5..344).contains(&x) && self.edit.is_null() {
            let i = (y - 49) as usize / 42;
            if i < self.rows && self.offset + i < self.visible().len() {
                return Some(i);
            }
        }
        None
    }
    pub(super) unsafe fn key(&mut self, k: usize) {
        let count = self.rows + 3 + usize::from(self.releases.tag.is_some());
        if self.focus >= count {
            self.focus = if matches!(k, 9 | 40 | 39) {
                count - 1
            } else {
                0
            };
        }
        match k {
            27 => {
                self.hide();
            }
            9 => self.focus = (self.focus + 1) % count,
            38 if self.focus == 0 => self.scroll(-1),
            38 | 37 => self.focus = self.focus.saturating_sub(1),
            40 if self.focus + 1 == self.rows && self.offset + self.rows < self.visible().len() => {
                self.scroll(1)
            }
            40 | 39 => self.focus = (self.focus + 1) % count,
            13 | 32 if self.focus < self.rows => {
                if let Some(&idx) = self.visible().get(self.offset + self.focus) {
                    self.menu(Some(idx));
                }
            }
            13 | 32 => match self.focus - self.rows {
                0 if self.settings => self.open(false),
                0 => {
                    let _ = self.tx.send(Event::Change);
                }
                1 if self.settings => self.general(),
                1 => self.open(true),
                3 => self.release_actions(),
                2 => {
                    self.hide();
                }

                _ => {}
            },
            _ => {}
        }
        self.paint();
    }
}

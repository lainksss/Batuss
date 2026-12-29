use super::*;
pub(super) fn path(id: u64) -> std::path::PathBuf {
    crate::config::dir().join("icons").join(format!("{id}.png"))
}
pub(super) unsafe fn custom(d: &Device) -> Option<HICON> {
    if d.icon == 0 {
        return None;
    }
    let pixels = load(&path(d.icon)).ok()?.to_rgba8();
    let data = BITMAPV5HEADER {
        bV5Size: size_of::<BITMAPV5HEADER>() as u32,
        bV5Width: 64,
        bV5Height: -64,
        bV5Planes: 1,
        bV5BitCount: 32,
        bV5Compression: BI_BITFIELDS,
        bV5RedMask: 0xff0000,
        bV5GreenMask: 0xff00,
        bV5BlueMask: 255,
        bV5AlphaMask: 0xff000000,
        ..Default::default()
    };
    let mut ptr = null_mut();
    let bmp = CreateDIBSection(
        null_mut(),
        (&data as *const BITMAPV5HEADER).cast(),
        DIB_RGB_COLORS,
        &mut ptr,
        null_mut(),
        0,
    );
    if bmp.is_null() {
        return None;
    }
    for (i, p) in pixels.pixels().enumerate() {
        let [r, g, b, a] = p.0;
        let mul = |n: u8| (n as u16 * a as u16 / 255) as u8;
        ptr.cast::<u32>()
            .add(i)
            .write(u32::from_le_bytes([mul(b), mul(g), mul(r), a]));
    }
    let mask = CreateBitmap(64, 64, 1, 1, null());
    let icon = CreateIconIndirect(&ICONINFO {
        fIcon: 1,
        hbmColor: bmp,
        hbmMask: mask,
        ..Default::default()
    });
    DeleteObject(mask);
    DeleteObject(bmp);
    (!icon.is_null()).then_some(icon)
}
pub(super) fn load(p: &std::path::Path) -> Result<image::DynamicImage, ()> {
    if p.metadata().map_err(|_| ())?.len() > 4_194_304 {
        return Err(());
    }
    let bytes = std::fs::read(p).map_err(|_| ())?;
    let format = image::guess_format(&bytes).map_err(|_| ())?;
    if !matches!(format, image::ImageFormat::Png | image::ImageFormat::Ico) {
        return Err(());
    }
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(33554432);
    reader.limits(limits);
    Ok(reader.decode().map_err(|_| ())?.resize_to_fill(
        64,
        64,
        image::imageops::FilterType::Lanczos3,
    ))
}
unsafe fn icon(d: &Device) -> HICON {
    if matches!(d.mode, 0 | 3)
        && let Some(i) = custom(d)
    {
        return i;
    }
    let screen = GetDC(null_mut());
    let dc = CreateCompatibleDC(screen);
    let bmp = CreateCompatibleBitmap(screen, 32, 32);
    let mask = CreateBitmap(32, 32, 1, 1, [0u8; 128].as_ptr().cast());
    let prev = SelectObject(dc, bmp);
    let rect = |left, top, right, bottom| RECT {
        left,
        top,
        right,
        bottom,
    };
    let r = rect(0, 0, 32, 32);
    let a = panel::accent(d.reading, true);
    panel::fill(dc, r, 0x29221e);
    match (d.mode, d.reading) {
        (1, Some(Battery::Percent(n))) => panel::label(
            dc,
            r,
            &n.to_string(),
            if n == 100 { 17 } else { 23 },
            a,
            false,
            DT_CENTER,
        ),
        (2, Some(Battery::Percent(n))) => {
            panel::fill(dc, rect(3, 8, 28, 24), a);
            panel::fill(dc, rect(5, 10, 26, 22), 0x29221e);
            panel::fill(dc, rect(6, 11, 6 + n as i32 * 19 / 100, 21), a);
            panel::fill(dc, rect(28, 13, 31, 19), a);
        }
        _ => panel::label(
            dc,
            r,
            d.glyph(),
            23,
            if d.mode == 0 { 0xffffff } else { a },
            true,
            DT_CENTER,
        ),
    }
    SelectObject(dc, prev);
    let i = CreateIconIndirect(&ICONINFO {
        fIcon: 1,
        hbmColor: bmp,
        hbmMask: mask,
        ..Default::default()
    });
    DeleteObject(mask);
    DeleteObject(bmp);
    DeleteDC(dc);
    ReleaseDC(null_mut(), screen);
    i
}
unsafe fn send(h: HWND, id: u32, op: u32, ico: HICON, tip: &str) -> bool {
    let mut n = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: h,
        uID: id,
        uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
        uCallbackMessage: ICON,
        hIcon: ico,
        ..Default::default()
    };
    for (dst, c) in n.szTip[..127].iter_mut().zip(tip.encode_utf16()) {
        *dst = c;
    }
    Shell_NotifyIconW(op, &n) != 0
}
impl Ui {
    pub(super) unsafe fn remove_icons(&mut self) {
        for id in self.icons.drain(..) {
            send(self.h, id, NIM_DELETE, null_mut(), "");
        }
    }
    pub(super) unsafe fn sync(&mut self) {
        let mut keep = vec![];
        let mut lines = vec![];
        let mut set = |id, i, s: &str| {
            if (self.icons.contains(&id) && send(self.h, id, NIM_MODIFY, i, s))
                || send(self.h, id, NIM_ADD, i, s)
            {
                keep.push(id);
                true
            } else {
                false
            }
        };
        let mut pinned = false;
        if !self.loading {
            for (k, d) in self.c.devices.iter().enumerate() {
                if d.reading.is_none() {
                    continue;
                }
                let tip = format!("{} · {}", d.name(), self.l.level(d.reading));
                if !d.hidden {
                    lines.push(tip.clone());
                }
                if d.pin {
                    let i = icon(d);
                    pinned |= set(k as u32 + 2, i, &tip);
                    DestroyIcon(i);
                }
            }
        }
        if !pinned || !self.c.hide_main {
            let s = if self.loading {
                self.l.t("pending").to_owned()
            } else if lines.is_empty() {
                self.l.t("empty").to_owned()
            } else {
                lines.join("\n")
            };
            set(1, brand(), &format!("Batuss DEV\n{s}"));
        }
        for &id in &self.icons {
            if !keep.contains(&id) {
                send(self.h, id, NIM_DELETE, null_mut(), "");
            }
        }
        self.icons = keep;
    }
}
pub(super) unsafe fn brand() -> HICON {
    let id = if panel::is_dark(0, "SystemUsesLightTheme") {
        102usize
    } else {
        101usize
    };
    LoadIconW(GetModuleHandleW(null()), id as *const u16)
}

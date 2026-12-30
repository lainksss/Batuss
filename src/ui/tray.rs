use super::*;
pub(super) fn path(id: u64) -> std::path::PathBuf {
    crate::config::dir().join("icons").join(format!("{id}.png"))
}
pub(super) unsafe fn custom(d: &Device) -> Option<HICON> {
    if d.icon == 0 {
        return None;
    }
    let pixels = load(&path(d.icon)).ok()?.to_rgba8();
    rgba_icon(&pixels)
}
unsafe fn rgba_icon(pixels: &image::RgbaImage) -> Option<HICON> {
    let side = pixels.width() as i32;
    debug_assert_eq!(pixels.height(), pixels.width());
    let data = BITMAPV5HEADER {
        bV5Size: size_of::<BITMAPV5HEADER>() as u32,
        bV5Width: side,
        bV5Height: -side,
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
    let mask = CreateBitmap(side, side, 1, 1, [0u8; 512].as_ptr().cast());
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
    let dark = panel::is_dark(0, "SystemUsesLightTheme");
    let Some(pixels) = render(d, dark) else {
        return null_mut();
    };
    rgba_icon(&pixels).unwrap_or_default()
}

// GDI text drawing does not preserve alpha. Render white coverage on black,
// then tint that coverage before premultiplying for CreateIconIndirect.
unsafe fn render(d: &Device, dark: bool) -> Option<image::RgbaImage> {
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        return None;
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: 32,
            biHeight: -32,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = null_mut();
    let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bmp.is_null() {
        DeleteDC(dc);
        return None;
    }
    let prev = SelectObject(dc, bmp);
    let rect = |left, top, right, bottom| RECT {
        left,
        top,
        right,
        bottom,
    };
    let r = rect(0, 0, 32, 32);
    let a = 0xffffff;
    panel::fill(dc, r, 0);
    match (d.mode, d.reading) {
        (1 | 4, Some(Battery::Percent(n))) => panel::label(
            dc,
            r,
            &n.to_string(),
            if n == 100 { -16 } else { -23 },
            a,
            false,
            DT_CENTER,
        ),
        (2, Some(Battery::Percent(n))) => {
            panel::fill(dc, rect(3, 8, 28, 24), a);
            panel::fill(dc, rect(5, 10, 26, 22), 0);
            panel::fill(dc, rect(6, 11, 6 + n as i32 * 19 / 100, 21), a);
            panel::fill(dc, rect(28, 13, 31, 19), a);
        }
        _ => panel::label(
            dc,
            r,
            d.glyph(),
            if d.mode == 0 { 30 } else { 23 },
            a,
            true,
            DT_CENTER,
        ),
    }
    GdiFlush();
    let mut pixels = image::RgbaImage::new(32, 32);
    let default = if dark { 0xffffff } else { 0x151515 };
    for (i, p) in pixels.pixels_mut().enumerate() {
        let [b, g, r, _] = bits.cast::<u32>().add(i).read().to_le_bytes();
        let coverage = ((u16::from(b) + u16::from(g) + u16::from(r)) / 3) as u8;
        let tint = match (d.mode, d.reading) {
            (0, _) => default,
            (3, _) | (_, Some(Battery::Percent(0..=25))) => panel::accent(d.reading, dark),
            _ => default,
        };
        let [red, green, blue, _] = tint.to_le_bytes();
        *p = image::Rgba([red, green, blue, coverage]);
    }
    SelectObject(dc, prev);
    DeleteObject(bmp);
    DeleteDC(dc);
    if d.mode == 4 && matches!(d.reading, Some(Battery::Percent(_))) {
        let mut backdrop =
            if let Some(img) = (d.icon != 0).then(|| load(&path(d.icon)).ok()).flatten() {
                img.resize_exact(32, 32, image::imageops::FilterType::Lanczos3)
                    .to_rgba8()
            } else {
                render(
                    &Device {
                        mode: 0,
                        ..d.clone()
                    },
                    dark,
                )?
            };
        for p in backdrop.pixels_mut() {
            p[3] = (u16::from(p[3]) * 3 / 4) as u8;
        }
        // Dilate the digit mask by one pixel to keep the number legible over artwork.
        let mut outline = image::RgbaImage::new(32, 32);
        let edge = if dark { 0 } else { 255 };
        for (x, y, p) in pixels.enumerate_pixels() {
            if p[3] == 0 {
                continue;
            }
            for yy in y.saturating_sub(1)..=(y + 1).min(31) {
                for xx in x.saturating_sub(1)..=(x + 1).min(31) {
                    let alpha = outline[(xx, yy)][3].max(p[3]);
                    outline[(xx, yy)] = image::Rgba([edge, edge, edge, alpha]);
                }
            }
        }
        image::imageops::overlay(&mut backdrop, &outline, 0, 0);
        image::imageops::overlay(&mut backdrop, &pixels, 0, 0);
        return Some(backdrop);
    }
    Some(pixels)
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
                    if !i.is_null() {
                        pinned |= set(k as u32 + 2, i, &tip);
                        DestroyIcon(i);
                    }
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
            set(1, brand(), &format!("{}\n{s}", crate::NAME));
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
#[test]
fn tray_modes_have_transparent_corners_and_visible_content() {
    for mode in 0..=4 {
        for dark in [false, true] {
            let d = Device {
                mode,
                kind: 1,
                reading: Some(Battery::Percent(100)),
                ..Default::default()
            };
            let img = unsafe { render(&d, dark) }.unwrap();
            for (x, y) in [(0, 0), (31, 0), (0, 31), (31, 31)] {
                assert_eq!(img[(x, y)][3], 0, "mode {mode}");
            }
            assert!(img.pixels().any(|p| p[3] > 128), "mode {mode}");
            if mode == 4 {
                for y in [0..14, 14..32] {
                    assert!(
                        img.rows()
                            .skip(y.start)
                            .take(y.len())
                            .flatten()
                            .any(|p| p[3] > 90)
                    );
                }
            }
        }
    }
}
#[test]
fn combined_mode_retains_symbol_behind_digits() {
    for n in [0, 9, 91, 100] {
        let d = Device {
            mode: 4,
            kind: 3,
            reading: Some(Battery::Percent(n)),
            ..Default::default()
        };
        let combined = unsafe { render(&d, true) }.unwrap();
        let digits = unsafe {
            render(
                &Device {
                    mode: 1,
                    ..d.clone()
                },
                true,
            )
        }
        .unwrap();
        assert!(
            combined
                .pixels()
                .zip(digits.pixels())
                .any(|(a, b)| a[3] > 100 && b[3] == 0)
        );
        assert!(
            combined
                .pixels()
                .zip(digits.pixels())
                .any(|(a, b)| a[3] == 255 && b[3] == 255 && a == b)
        );
    }
}

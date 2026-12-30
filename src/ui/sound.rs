use super::*;
use std::f32::consts::TAU;
use windows_sys::Win32::{
    Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC, SND_SYSTEM},
    UI::Controls::{
        ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, TBM_SETPOS, TBM_SETRANGEMAX,
    },
};

const TBM_GETPOS: u32 = WM_USER;
const ENABLE: i32 = 110;
const VALUE: i32 = 112;
const SLIDER: i32 = 113;
const PREVIEW: i32 = 114;

// A short, tapered notification pulse. Apply gain to the samples only.
fn wave(volume: u8) -> Vec<u16> {
    const RATE: u32 = 24000;
    const SAMPLES: u32 = RATE * 32 / 100;
    let mut wav = Vec::with_capacity(22 + SAMPLES as usize);
    let bytes = SAMPLES * 2;
    let mut header = Vec::new();
    header.extend(b"RIFF");
    header.extend((36 + bytes).to_le_bytes());
    header.extend(b"WAVEfmt ");
    header.extend(16u32.to_le_bytes());
    header.extend(1u16.to_le_bytes());
    header.extend(1u16.to_le_bytes());
    header.extend(RATE.to_le_bytes());
    header.extend((RATE * 2).to_le_bytes());
    header.extend(2u16.to_le_bytes());
    header.extend(16u16.to_le_bytes());
    header.extend(b"data");
    header.extend(bytes.to_le_bytes());
    for pair in header.as_chunks::<2>().0 {
        wav.push(u16::from_le_bytes([pair[0], pair[1]]));
    }
    let gain = 14000. * (f32::from(volume.min(100)) / 100.).powi(2);
    for i in 0..SAMPLES {
        let t = i as f32 / RATE as f32;
        let envelope = (t * 90.).min(1.) * (-12. * t).exp() * ((0.32 - t) * 40.).min(1.);
        let pulse = (TAU * 740. * t).sin() + 0.18 * (TAU * 1480. * t).sin();
        wav.push((gain * envelope * pulse) as i16 as u16);
    }
    wav
}

pub(super) fn play(volume: u8) {
    if volume == 0 {
        return;
    }
    std::thread::spawn(move || {
        let data = wave(volume);
        // SAFETY: the aligned WAV buffer lives through synchronous playback on this worker.
        if unsafe {
            PlaySoundW(
                data.as_ptr(),
                null_mut(),
                SND_MEMORY | SND_NODEFAULT | SND_SYNC | SND_SYSTEM,
            )
        } == 0
        {
            eprintln!("Could not play alert sound");
        }
    });
}

struct Options<'a> {
    #[cfg(test)]
    test_action: i32,
    language: &'a Text,
    enabled: bool,
    volume: u8,
}
unsafe fn position(h: HWND) -> u8 {
    SendDlgItemMessageW(h, SLIDER, TBM_GETPOS, 0, 0).clamp(0, 100) as u8
}
unsafe fn show_value(h: HWND, text: &Text) {
    let value = position(h);
    SetDlgItemTextW(
        h,
        VALUE,
        wide(&text.level(Some(Battery::Percent(value)))).as_ptr(),
    );
    EnableWindow(GetDlgItem(h, PREVIEW), i32::from(value > 0));
}
unsafe extern "system" fn dialog(h: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        WM_INITDIALOG => {
            // SAFETY: DialogBoxParamW blocks until the dialog and its callbacks finish.
            let opt = &*(l as *const Options<'_>);
            SetWindowLongPtrW(h, GWLP_USERDATA, l);
            let text = opt.language;
            SetWindowTextW(h, wide(text.t("sound_settings")).as_ptr());
            for (id, key) in [
                (ENABLE, "sound"),
                (111, "volume"),
                (PREVIEW, "preview"),
                (IDOK, "apply"),
                (IDCANCEL, "cancel"),
            ] {
                SetDlgItemTextW(h, id, wide(text.t(key)).as_ptr());
            }
            SendDlgItemMessageW(h, ENABLE, BM_SETCHECK, opt.enabled as usize, 0);
            SendDlgItemMessageW(h, SLIDER, TBM_SETRANGEMAX, 1, 100);
            SendDlgItemMessageW(h, SLIDER, TBM_SETPOS, 1, opt.volume.into());
            show_value(h, text);
            #[cfg(test)]
            PostMessageW(h, WM_COMMAND, opt.test_action as usize, 0);
            1
        }
        WM_HSCROLL => {
            let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Options<'_>;
            if !p.is_null() {
                show_value(h, (*p).language);
            }
            1
        }
        WM_COMMAND => {
            match (w & 65535) as i32 {
                PREVIEW => play(position(h)),
                IDOK => {
                    let enabled = SendDlgItemMessageW(h, ENABLE, BM_GETCHECK, 0, 0) != 0;
                    EndDialog(
                        h,
                        1 + isize::from(position(h)) + if enabled { 256 } else { 0 },
                    );
                }
                IDCANCEL => {
                    EndDialog(h, 0);
                }
                _ => return 0,
            }
            1
        }
        WM_CLOSE => {
            EndDialog(h, 0);
            1
        }
        _ => 0,
    }
}
unsafe fn open(h: HWND, opt: &Options<'_>) -> isize {
    let init = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_BAR_CLASSES,
    };
    if InitCommonControlsEx(&init) == 0 {
        return -1;
    }
    DialogBoxParamW(
        GetModuleHandleW(null()),
        103usize as *const u16,
        h,
        Some(dialog),
        std::ptr::from_ref(opt) as isize,
    )
}
impl Ui {
    pub(super) unsafe fn sound_settings(&mut self, index: Option<usize>) {
        let mut rules = index
            .and_then(|i| self.c.devices[i].alerts)
            .unwrap_or(self.c.defaults);
        let result = open(
            self.h,
            &Options {
                #[cfg(test)]
                test_action: IDOK,
                language: &self.l,
                enabled: rules.sound,
                volume: rules.volume,
            },
        );
        // The modal message loop may have consumed a worker wakeup.
        PostMessageW(self.h, UPDATE, 0, 0);
        if result < 0 {
            self.alert("sound_error");
            return;
        }
        if result == 0 {
            return;
        }
        let sound = result > 256;
        let volume = ((result - 1) & 255) as u8;
        if (sound, volume) == (rules.sound, rules.volume) {
            return;
        }
        rules.sound = sound;
        rules.volume = volume;
        if let Some(i) = index {
            self.c.devices[i].alerts = Some(rules);
        } else {
            self.c.defaults = rules;
        }
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gain_is_local_and_bounded() {
        let peak = |v| {
            wave(v)[22..]
                .iter()
                .map(|x| (*x as i16).unsigned_abs())
                .max()
                .unwrap()
        };
        assert_eq!(peak(0), 0);
        assert!(peak(10) > 0 && peak(10) < peak(40) && peak(40) < peak(100));
        assert!(peak(100) < i16::MAX as u16);
        let r: crate::alerts::Rules = serde_json::from_str(r#"{"sound":true}"#).unwrap();
        assert_eq!(r.volume, 40);
        assert!(!crate::alerts::Rules { volume: 101, ..r }.valid());
    }
    #[test]
    #[ignore = "Requires a Windows playback device"]
    fn silent_playback() {
        let data = wave(0);
        assert_ne!(
            unsafe {
                PlaySoundW(
                    data.as_ptr(),
                    null_mut(),
                    SND_MEMORY | SND_NODEFAULT | SND_SYNC | SND_SYSTEM,
                )
            },
            0
        );
    }
    #[test]
    #[ignore = "Requires an interactive Windows desktop"]
    fn sound_dialog_roundtrip() {
        assert_eq!(
            unsafe {
                open(
                    null_mut(),
                    &Options {
                        language: &Text::new(2),
                        enabled: false,
                        volume: 55,
                        test_action: IDCANCEL,
                    },
                )
            },
            0
        );
        for (enabled, volume) in [(false, 0), (true, 37), (true, 100)] {
            let r = unsafe {
                open(
                    null_mut(),
                    &Options {
                        language: &Text::new(1),
                        test_action: IDOK,
                        enabled,
                        volume,
                    },
                )
            };
            assert_eq!(r, 1 + isize::from(volume) + if enabled { 256 } else { 0 });
        }
    }
}

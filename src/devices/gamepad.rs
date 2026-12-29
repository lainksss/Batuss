// Listen to existing reports only. Enabling enhanced Bluetooth reports can
// change input behavior in games and must not be a side effect of a scan.
use batuss::{Battery, Level};
use hidapi::{BusType, DeviceInfo, HidApi};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pad {
    DualShock,
    DualSense,
    Switch,
}

fn identify(vid: u16, pid: u16, page: u16, usage: u16) -> Option<Pad> {
    match (vid, pid, page, usage) {
        (0x054c, 0x05c4 | 0x09cc, 1, 5) => Some(Pad::DualShock),
        (0x054c, 0x0ce6 | 0x0df2, 1, 5) => Some(Pad::DualSense),
        (0x057e, 0x2009, 1, 4 | 5) => Some(Pad::Switch),
        _ => None,
    }
}

fn decode(pad: Pad, bt: bool, data: &[u8]) -> Option<Battery> {
    let offset = match (pad, bt, *data.first()?, data.len()) {
        (Pad::Switch, _, 0x30, 13..) => {
            return Some(Battery::Level(match data[2] >> 5 {
                0 => Level::Critical,
                1 => Level::Low,
                2 => Level::Medium,
                3 => Level::High,
                4 => Level::Full,
                _ => return None,
            }));
        }
        (Pad::DualShock, false, 1, 64..) => 30,
        (Pad::DualShock, true, 0x11, 78..) => 32,
        (Pad::DualSense, false, 1, 64..) => 53,
        (Pad::DualSense, true, 0x31, 78..) => 54,
        _ => return None,
    };
    let value = data[offset];
    let step = value & 15;
    if pad == Pad::DualShock {
        let powered = value & 16 != 0;
        if !bt && !powered {
            return None;
        }
        if powered && step == 11 {
            return Some(Battery::Percent(100));
        }
    } else {
        match value >> 4 {
            0 | 1 => (),
            2 => return Some(Battery::Percent(100)),
            _ => return None,
        }
    }
    (step <= 10).then_some(Battery::Scale {
        step: step.into(),
        maximum: 10,
    })
}

pub(super) fn check(
    api: &HidApi,
    info: &DeviceInfo,
) -> Option<(&'static str, Result<Battery, String>)> {
    let pad = identify(
        info.vendor_id(),
        info.product_id(),
        info.usage_page(),
        info.usage(),
    )?;
    let bt = matches!(info.bus_type(), BusType::Bluetooth);
    let name = if pad == Pad::Switch {
        "Switch HID"
    } else {
        "PlayStation HID"
    };
    let result = api
        .open_path(info.path())
        .and_then(|device| {
            let end = Instant::now() + Duration::from_millis(180);
            let mut frame = [0; 128];
            while let Some(left) = end.checked_duration_since(Instant::now()) {
                let n = device.read_timeout(&mut frame, left.as_millis() as i32)?;
                if n == 0 {
                    break;
                }
                if let Some(level) = decode(pad, bt, &frame[..n]) {
                    return Ok(level);
                }
            }
            Ok(Battery::Unavailable)
        })
        .map_err(|e| e.to_string());
    Some((name, result))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_reduced_reports_and_error_status() {
        let mut frame = [0; 78];
        frame[0] = 1;
        frame[53] = 0x16;
        assert_eq!(decode(Pad::DualSense, true, &frame), None);
        assert_eq!(
            decode(Pad::DualSense, false, &frame),
            Some(Battery::Scale {
                step: 6,
                maximum: 10
            })
        );
        frame[0] = 0x31;
        frame[54] = 0xe0;
        assert_eq!(decode(Pad::DualSense, true, &frame), None);
        frame[54] = 0x2a;
        assert_eq!(
            decode(Pad::DualSense, true, &frame),
            Some(Battery::Percent(100))
        );
        frame[0] = 0x11;
        frame[32] = 0x1b;
        assert_eq!(
            decode(Pad::DualShock, true, &frame),
            Some(Battery::Percent(100))
        );
    }
    #[test]
    fn switch_keeps_native_steps() {
        let mut frame = [0; 49];
        frame[0] = 0x30;
        frame[2] = 0x70;
        assert_eq!(
            decode(Pad::Switch, true, &frame),
            Some(Battery::Level(Level::High))
        );
        frame[2] = 0xf0;
        assert_eq!(decode(Pad::Switch, true, &frame), None);
        assert_eq!(identify(0x057e, 0x2009, 1, 6), None);
    }
}

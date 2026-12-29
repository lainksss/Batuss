use crate::platform::feature::FeaturePort;
use batuss::Battery;
use hidapi::DeviceInfo;
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Family {
    Quantum,
    Pulse,
}

fn identify(vid: u16, pid: u16, page: u16, usage: u16, interface: i32) -> Option<Family> {
    match (vid, pid, page, usage, interface) {
        (0x0ecb, 0x206b, 1, 0, 3)
        | (0x0ecb, 0x2115, 1, 0, 5)
        | (0x0ecb, 0x205c | 0x2069 | 0x2088 | 0x203e | 0x203c, 0xff00..=0xffff, 1, 5) => {
            Some(Family::Quantum)
        }
        (0x054c, 0x0d5e | 0x0e4c | 0x0ec0, 0xff01, 0x20, _)
        | (0x12ba, 0x0035 | 0x0050, 0xff01, 0x20, _) => Some(Family::Pulse),
        _ => None,
    }
}

pub(super) fn check(
    api: &hidapi::HidApi,
    info: &DeviceInfo,
) -> Option<(&'static str, Result<Battery, String>)> {
    if (
        info.vendor_id(),
        info.product_id(),
        info.usage_page(),
        info.usage(),
    ) == (0x046d, 0x0ad8, 0xff03, 1)
    {
        let caps = FeaturePort::open(&info.path().to_string_lossy())?.caps()?;
        if caps.InputReportByteLength != 271 || caps.OutputReportByteLength != 271 {
            return None;
        }
        let result = api
            .open_path(info.path())
            .map_err(|e| e.to_string())
            .and_then(|device| g735(&device).map_err(|e| e.to_string()));
        return Some(("Logitech G735", result));
    }
    let family = identify(
        info.vendor_id(),
        info.product_id(),
        info.usage_page(),
        info.usage(),
        info.interface_number(),
    )?;
    let name = match family {
        Family::Quantum => "JBL Quantum",
        Family::Pulse => "Sony headset",
    };
    let path = info.path().to_string_lossy().into_owned();
    let (sender, receiver) = mpsc::sync_channel(1);
    let deadline = Instant::now() + Duration::from_millis(650);
    thread::spawn(move || {
        let _ = sender.send(read(&path, family, deadline));
    });
    let result = receiver.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    match result {
        Ok(None) => None,
        Ok(Some(level)) => Some((name, Ok(level))),
        Err(_) => Some((name, Err("Headset read timed out".into()))),
    }
}

fn read(path: &str, family: Family, deadline: Instant) -> Option<Battery> {
    let port = FeaturePort::open(path)?;
    let caps = port.caps()?;
    match family {
        Family::Quantum if (2..=256).contains(&caps.FeatureReportByteLength) => {
            let size = usize::from(caps.FeatureReportByteLength);
            Some(quantum(|id| {
                for n in [2, size] {
                    if Instant::now() >= deadline {
                        break;
                    }
                    let mut data = vec![0; n];
                    data[0] = id;
                    if port.receive(&mut data) && data[0] == id {
                        return Some(data[1]);
                    }
                    if size == 2 {
                        break;
                    }
                }
                None
            }))
        }
        Family::Pulse if (8..=64).contains(&caps.InputReportByteLength) => {
            let mut data = vec![0; usize::from(caps.InputReportByteLength)];
            data[0] = 0xb0;
            if port.input(&mut data) {
                Some(pulse(&data))
            } else {
                Some(Battery::Unavailable)
            }
        }
        _ => None,
    }
}

fn quantum(mut get: impl FnMut(u8) -> Option<u8>) -> Battery {
    if get(0x68) != Some(1) {
        return Battery::Unavailable;
    }
    Battery::from(get(0x49))
}

fn pulse(bytes: &[u8]) -> Battery {
    match bytes {
        [0xb0, _, _, level, flags, _, _, _, ..] if flags & 8 != 0 && *level <= 100 => {
            Battery::Percent(*level)
        }
        _ => Battery::Unavailable,
    }
}

#[test]
fn disconnected_receivers_cannot_supply_a_stale_level() {
    assert_eq!(
        quantum(|id| {
            assert_eq!(id, 0x68);
            Some(0)
        }),
        Battery::Unavailable
    );
    assert_eq!(
        quantum(|id| match id {
            0x68 => Some(1),
            0x49 => Some(72),
            _ => None,
        }),
        Battery::Percent(72)
    );
    assert_eq!(pulse(&[176, 0, 0, 80, 0, 0, 17, 0]), Battery::Unavailable);
    assert_eq!(pulse(&[176, 0, 0, 128, 8, 0, 17, 0]), Battery::Unavailable);
    assert_eq!(pulse(&[176, 0, 0, 0, 8, 0, 17, 0]), Battery::Percent(0));
    assert_eq!(identify(0x054c, 0x0d5e, 1, 5, 0), None);
}

// Centurion over report F2. Discover the battery feature before reading it.
fn g735(device: &hidapi::HidDevice) -> Result<Battery, Box<dyn std::error::Error>> {
    let call = |index: u8| {
        let mut frame = [0; 271];
        frame[..12].copy_from_slice(&[0xf2, 1, 5, 0x1e, 0xfa, 0x82, 0x40, 0xce, 0, 0, 0, 0x20]);
        frame[16] = index;
        frame[17] = 0x0b;
        if index == 0 {
            frame[18..20].copy_from_slice(&[1, 4]);
        }
        super::exchange(device, &frame, |r| centurion(r, index))
    };
    let Some(feature @ 1..=0x7f) = call(0)? else {
        return Ok(Battery::Unavailable);
    };
    Ok(Battery::from(call(feature)?))
}

fn centurion(bytes: &[u8], index: u8) -> Option<Option<u8>> {
    if !bytes.starts_with(&[0xf2, 0]) {
        return None;
    }
    match bytes.get(16..)? {
        [0xff, i, 0x0b, _, ..] if *i == index => Some(None),
        [i, 0x0b, value, _, ..] if *i == index => Some(Some(*value)),
        _ => None,
    }
}

#[test]
fn centurion_ignores_unrelated_replies() {
    let mut reply = [0; 271];
    reply[0] = 0xf2;
    reply[16..20].copy_from_slice(&[2, 11, 41, 40]);
    assert_eq!(centurion(&reply, 2), Some(Some(41)));
    assert_eq!(centurion(&reply, 3), None);
    reply[17] = 13;
    assert_eq!(centurion(&reply, 2), None);
    reply[16..20].copy_from_slice(&[255, 2, 11, 5]);
    assert_eq!(centurion(&reply, 2), Some(None));
}

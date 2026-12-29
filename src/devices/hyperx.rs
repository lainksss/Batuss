use super::exchange;
use crate::platform::feature::FeaturePort;
use batuss::Battery;
use hidapi::{DeviceInfo, HidApi, HidDevice};

#[derive(Debug, PartialEq, Copy, Clone)]
enum Family {
    Cloud,
    CloudS,
    Haste,
}

fn identify(pid: u16, page: u16, usage: u16, size: u16) -> Option<Family> {
    match (pid, page, usage, size) {
        (0x0fcc | 0x05b7 | 0x0c9d | 0x0ac1, 0xff13, 1, 62)
        | (0x069f | 0x0995 | 0x0795, 0xff00..=0xffff, _, 62 | 64) => Some(Family::Cloud),
        (0x06be | 0x02cc | 0x03c6, 0x01c0, _, 64) => Some(Family::CloudS),
        (0x028e | 0x048e, 0xff00, 1, 65) => Some(Family::Haste),
        _ => None,
    }
}

pub(super) fn check(api: &HidApi, info: &DeviceInfo) -> Option<Result<Battery, String>> {
    let caps = FeaturePort::open(&info.path().to_string_lossy())?.caps()?;
    let size = caps.OutputReportByteLength;
    if size != caps.InputReportByteLength {
        return None;
    }
    let family = identify(info.product_id(), info.usage_page(), info.usage(), size)?;
    Some(
        api.open_path(info.path())
            .map_err(|e| e.to_string())
            .and_then(|device| read(&device, family, usize::from(size)).map_err(|e| e.to_string())),
    )
}

fn haste_level(bytes: &[u8]) -> Option<Battery> {
    match bytes {
        [0x51, _, _, _, level, _, ..] => Some(match *level {
            0 | 255 => Battery::Unavailable,
            n => Battery::from(Some(n)),
        }),
        _ => None,
    }
}

fn read(
    device: &HidDevice,
    family: Family,
    size: usize,
) -> Result<Battery, Box<dyn std::error::Error>> {
    if family == Family::Haste {
        let mut frame = [0; 65];
        frame[1] = 0x51;
        return exchange(device, &frame, haste_level);
    }
    let query = |cmd: u8| {
        let mut frame = vec![0; size];
        if family == Family::Cloud {
            frame[..2].copy_from_slice(&[0x66, cmd]);
        } else {
            frame[..6].copy_from_slice(&[12, 2, 3, 1, 0, cmd]);
        }
        exchange(device, &frame, |data| field(family, cmd, data))
    };
    let (link, online, level) = match family {
        Family::Cloud => (0x82, 1, 0x89),
        Family::CloudS => (2, 2, 6),
        Family::Haste => unreachable!(),
    };
    if query(link)? != online {
        return Ok(Battery::Unavailable);
    }
    Ok(Battery::from(Some(query(level)?)))
}

fn field(family: Family, cmd: u8, bytes: &[u8]) -> Option<u8> {
    match (family, bytes) {
        (Family::Cloud, [0x66, echo, state, _, percent, ..]) if *echo == cmd => {
            Some(if cmd == 0x82 { *state } else { *percent })
        }
        (Family::CloudS, [12, _, _, _, _, echo, value, ..]) if *echo == cmd && *value != 255 => {
            Some(*value)
        }
        _ => None,
    }
}

#[test]
fn reject_wrong_collection_and_unrelated_packets() {
    assert_eq!(identify(0x0c9d, 0xff13, 1, 62), Some(Family::Cloud));
    assert_eq!(identify(0x0c9d, 0xff13, 1, 64), None);
    assert_eq!(
        field(Family::Cloud, 0x89, &[0x66, 0x89, 1, 2, 53]),
        Some(53)
    );
    assert_eq!(field(Family::Cloud, 0x89, &[0x66, 0x82, 1, 2, 53]), None);
    assert_eq!(field(Family::CloudS, 6, &[12, 2, 3, 1, 0, 6, 0]), Some(0));
    assert_eq!(field(Family::CloudS, 6, &[12, 2, 3, 1, 0, 6, 255]), None);
    assert_eq!(
        haste_level(&[0x51, 2, 3, 4, 0, 0]),
        Some(Battery::Unavailable)
    );
}

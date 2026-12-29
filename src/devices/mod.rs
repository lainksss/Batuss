mod nk;
mod razer;
use batuss::Battery;
use hidapi::{BusType, DeviceInfo, HidApi};
use std::time::{Duration, Instant};

struct Protocol {
    name: &'static str,
    request: fn() -> [u8; 64],
    decode: fn(&[u8]) -> Option<Battery>,
}

fn protocol(vid: u16, pid: u16, page: u16, usage: u16) -> Option<Protocol> {
    match (vid, pid, page, usage) {
        (0x1532, 0x0565, 0xff14, 1) => Some(Protocol {
            name: "Razer HID",
            request: razer::request,
            decode: razer::decode,
        }),
        (0x373b, 0x1216, 0xff05, 1) => Some(Protocol {
            name: "NK HID",
            request: nk::request,
            decode: nk::decode,
        }),
        _ => None,
    }
}

pub fn check(api: &HidApi, info: &DeviceInfo) -> Option<(&'static str, Result<Battery, String>)> {
    if !matches!(info.bus_type(), BusType::Usb) {
        return None;
    }
    let driver = protocol(
        info.vendor_id(),
        info.product_id(),
        info.usage_page(),
        info.usage(),
    )?;
    Some((
        driver.name,
        read(api, info, &driver).map_err(|e| e.to_string()),
    ))
}

fn read(
    api: &HidApi,
    info: &DeviceInfo,
    driver: &Protocol,
) -> Result<Battery, Box<dyn std::error::Error>> {
    let device = api.open_path(info.path())?;
    let request = (driver.request)();
    if device.write(&request)? != request.len() {
        return Err("Incomplete HID request".into());
    }
    let deadline = Instant::now() + Duration::from_millis(650);
    let mut buffer = [0; 64];
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        let n = device.read_timeout(&mut buffer, left.as_millis() as i32)?;
        if n == 0 {
            break;
        }
        if let Some(value) = (driver.decode)(&buffer[..n]) {
            return Ok(value);
        }
    }
    Err("No matching reply within 650 ms".into())
}

#[test]
fn ignore_unrelated_interfaces() {
    assert!(protocol(0x1532, 0x0565, 0xff13, 1).is_none());
    assert!(protocol(0x373b, 0x1216, 1, 2).is_none());
    assert!(protocol(0x373b, 0x1216, 0xff05, 1).is_some());
}

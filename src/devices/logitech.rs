// HID++ 2.0 read-only discovery and battery status. Each receiver slot is
// independent, even when every interface has the same Windows container.
use crate::{
    inventory::{Collection, Inventory},
    platform::feature::FeaturePort,
};
use batuss::{Battery, Level};
use hidapi::{BusType, DeviceInfo, HidApi, HidDevice};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Receivers(BTreeMap<u128, Ports>);
#[derive(Default)]
struct Ports {
    short: Option<HidDevice>,
    long: Option<HidDevice>,
    slots: u8,
}

fn slots(pid: u16) -> Option<u8> {
    match pid {
        0xc52b | 0xc532 | 0xc548 => Some(6),
        0xc534 | 0xc539 | 0xc53f | 0xc547 => Some(2),
        0xc52f | 0xc537 => Some(1),
        _ => None,
    }
}

impl Receivers {
    pub fn register(&mut self, api: &HidApi, info: &DeviceInfo, container: Option<u128>) -> bool {
        if info.vendor_id() != 0x046d || !matches!(info.bus_type(), BusType::Usb) {
            return false;
        }
        let (Some(id), Some(count)) = (container, slots(info.product_id())) else {
            return false;
        };
        let size = match (info.usage_page(), info.usage()) {
            (0xff00, 1) => 7,
            (0xff00, 2) | (0xff43, 0x0202) => 20,
            _ => return false,
        };
        let Some(caps) = FeaturePort::open(&info.path().to_string_lossy()).and_then(|p| p.caps())
        else {
            return false;
        };
        if caps.OutputReportByteLength != size || caps.InputReportByteLength != size {
            return false;
        }
        let Ok(device) = api.open_path(info.path()) else {
            return false;
        };
        let ports = self.0.entry(id).or_default();
        ports.slots = count;
        if size == 7 {
            ports.short = Some(device)
        } else {
            ports.long = Some(device)
        }
        true
    }

    pub fn scan(self, inventory: &mut Inventory) {
        for (index, ports) in self.0.into_values().enumerate() {
            let deadline = Instant::now() + Duration::from_secs(3);
            for slot in 1..=ports.slots {
                if Instant::now() >= deadline {
                    break;
                }
                let mut call =
                    |feature, function, data| ports.call(slot, feature, function, data, deadline);
                if let Some(battery) = probe(&mut call) {
                    inventory.add(Collection::endpoint(
                        format!("Logitech receiver {} / slot {slot}", index + 1),
                        None,
                        "HID++ 2.0",
                        Ok(battery),
                    ));
                }
            }
        }
    }
}

impl Ports {
    fn call(
        &self,
        slot: u8,
        feature: u8,
        function: u8,
        args: [u8; 3],
        limit: Instant,
    ) -> Option<[u8; 3]> {
        let device = self.long.as_ref().or(self.short.as_ref())?;
        let (report, size) = if self.long.is_some() {
            (0x11, 20)
        } else {
            (0x10, 7)
        };
        let code = (function << 4) | 0x0b;
        let mut packet = [0u8; 20];
        packet[..4].copy_from_slice(&[report, slot, feature, code]);
        packet[4..7].copy_from_slice(&args);
        let end = limit.min(Instant::now() + Duration::from_millis(380));
        if Instant::now() >= end || device.write(&packet[..size]).ok()? != size {
            return None;
        }
        loop {
            for port in [&self.long, &self.short].into_iter().flatten() {
                let ms = end.checked_duration_since(Instant::now())?.as_millis();
                if ms == 0 {
                    return None;
                }
                let n = port.read_timeout(&mut packet, ms.min(18) as i32).ok()?;
                if let Some(reply) = parse(&packet[..n], slot, feature, code) {
                    return reply.ok();
                }
            }
        }
    }
}

fn parse(data: &[u8], slot: u8, feature: u8, code: u8) -> Option<Result<[u8; 3], u8>> {
    if !matches!(
        (data.first(), data.len()),
        (Some(0x10), 7) | (Some(0x11), 20)
    ) || data[1] != slot
    {
        return None;
    }
    if matches!(data[2], 0xff | 0x8f) && data[3..5] == [feature, code] {
        return Some(Err(data[5]));
    }
    (data[2..4] == [feature, code]).then_some(Ok([data[4], data[5], data[6]]))
}

fn probe(call: &mut impl FnMut(u8, u8, [u8; 3]) -> Option<[u8; 3]>) -> Option<Battery> {
    let [version, _, echo] = call(0, 1, [0, 0, 0x72])?;
    if version < 2 || echo != 0x72 {
        return None;
    }
    let [unified, ..] = call(0, 0, [0x10, 4, 0])?;
    if unified >= 0x80 {
        return None;
    }
    if unified != 0 {
        let [percent, flags, status] = call(unified, 1, [0; 3])?;
        if status > 3 {
            return None;
        }
        if percent == 0 {
            return match flags {
                1 => Some(Battery::Level(Level::Critical)),
                2 => Some(Battery::Level(Level::Low)),
                4 => Some(Battery::Level(Level::Good)),
                8 => Some(Battery::Level(Level::Full)),
                _ => None,
            };
        }
        return (percent <= 100).then_some(Battery::Percent(percent));
    }
    let [legacy, ..] = call(0, 0, [0x10, 0, 0])?;
    if legacy == 0 || legacy >= 0x80 {
        return None;
    }
    let [percent, _, status] = call(legacy, 0, [0; 3])?;
    (percent <= 100 && status <= 4).then_some(Battery::Percent(percent))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filter_other_slots_clients_and_errors() {
        let frame = [0x10, 2, 5, 0x1b, 88, 0, 0];
        assert_eq!(parse(&frame, 1, 5, 0x1b), None);
        assert_eq!(parse(&frame, 2, 5, 0x1c), None);
        assert_eq!(parse(&frame, 2, 5, 0x1b), Some(Ok([88, 0, 0])));
        assert_eq!(
            parse(&[0x10, 2, 0xff, 5, 0x1b, 8, 0], 2, 5, 0x1b),
            Some(Err(8))
        );
    }
    #[test]
    fn discover_features_without_fabricating_percentages() {
        let mut call = |f, op, p: [u8; 3]| match (f, op, p) {
            (0, 1, [0, 0, 0x72]) => Some([2, 0, 0x72]),
            (0, 0, [0x10, 4, 0]) => Some([7, 0, 0]),
            (7, 1, _) => Some([0, 2, 0]),
            _ => None,
        };
        assert_eq!(probe(&mut call), Some(Battery::Level(Level::Low)));
        let mut replies = [[2, 0, 0x72], [0, 0, 0], [4, 0, 0], [63, 0, 0]].into_iter();
        assert_eq!(
            probe(&mut |_, _, _| replies.next()),
            Some(Battery::Percent(63))
        );
        assert_eq!(probe(&mut |_, _, _| None), None);
    }
}

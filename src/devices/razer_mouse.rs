use crate::platform::feature::FeaturePort;
use batuss::Battery;
use std::{thread, time::Duration};

// OpenRazer razermouse_driver.c, razer_attr_read_charge_level: receivers using transaction 0x1f.
// Windows prefixes the 90-byte report with an unnumbered report ID.
pub(super) fn supported(vid: u16, pid: u16) -> bool {
    vid == 0x1532
        && matches!(
            pid,
            0x0062
                | 0x006f
                | 0x0077
                | 0x0088
                | 0x0090
                | 0x0094
                | 0x009a
                | 0x00b4
                | 0x009c
                | 0x009f
                | 0x00a6
                | 0x00a8
                | 0x00ab
                | 0x00b0
                | 0x00b7
                | 0x00b8
                | 0x00b9
                | 0x00bf
                | 0x00c1
                | 0x00c3
                | 0x00c5
                | 0x00c8
                | 0x00cd
                | 0x00d1
                | 0x00d4
                | 0x00d7
                | 0x00db
                | 0x00df
                | 0x00e0
        )
}

pub(super) fn keyboard_transaction(vid: u16, pid: u16) -> Option<u8> {
    if vid != 0x1532 {
        return None;
    }
    match pid {
        0x025c | 0x0271 | 0x0290 | 0x0296 | 0x02ba | 0x02c9 | 0x02d2 | 0x02d5 => Some(0x9f),
        0x0258 | 0x0292 | 0x0298 | 0x02b9 | 0x02cd | 0x02d4 | 0x02d7 => Some(0x1f),
        0x025a => Some(0x3f),
        _ => None,
    }
}

fn checksum(report: &[u8; 91]) -> u8 {
    report[3..89].iter().fold(0, |acc, byte| acc ^ byte)
}

fn request(tid: u8) -> [u8; 91] {
    let mut report = [0; 91];
    report[2] = tid;
    report[6..9].copy_from_slice(&[2, 7, 0x80]);
    report[89] = checksum(&report);
    report
}

fn decode(tid: u8, report: &[u8; 91]) -> Option<Battery> {
    if report[0] != 0
        || report[2] != tid
        || report[6..9] != [2, 7, 0x80]
        || report[89] != checksum(report)
    {
        return None;
    }
    match report[1] {
        2 => Some(Battery::Percent(
            ((u16::from(report[10]) * 100 + 127) / 255) as u8,
        )),
        3..=5 => Some(Battery::Unavailable),
        _ => None,
    }
}

pub(super) fn probe(path: &str, tid: u8) -> Option<Result<Battery, String>> {
    // The Windows feature API is synchronous. Bound the DEV scan even if a driver stalls.
    let path = path.to_owned();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let deadline = std::time::Instant::now() + Duration::from_millis(650);
    thread::spawn(move || {
        let _ = tx.send(query(&path, deadline, tid));
    });
    rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
        .unwrap_or_else(|_| Some(Err("Battery query timed out".into())))
}

fn query(path: &str, deadline: std::time::Instant, tid: u8) -> Option<Result<Battery, String>> {
    let port = FeaturePort::open(path)?;
    if port.length()? != 91 {
        return None;
    }
    if std::time::Instant::now() >= deadline || !port.send(&request(tid)) {
        return Some(Err("Battery query refused".into()));
    }
    let mut response = [0; 91];
    for delay in [35, 45, 75] {
        thread::sleep(Duration::from_millis(delay));
        if std::time::Instant::now() >= deadline {
            break;
        }
        response.fill(0);
        if port.receive(&mut response)
            && let Some(level) = decode(tid, &response)
        {
            return Some(Ok(level));
        }
    }
    Some(Err(format!(
        "No matching battery reply (status={}, tid={:02X}, length={}, command={:02X}:{:02X}, checksum={})",
        response[1],
        response[2],
        response[6],
        response[7],
        response[8],
        response[89] == checksum(&response)
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keyboard_rejects_mouse_mailbox_reply() {
        let tid = keyboard_transaction(0x1532, 0x0290).unwrap();
        let mut reply = request(tid);
        reply[1] = 2;
        reply[10] = 204;
        reply[89] = checksum(&reply);
        assert_eq!(decode(tid, &reply), Some(Battery::Percent(80)));
        assert_eq!(decode(0x1f, &reply), None);
        assert_eq!(keyboard_transaction(0x1532, 0x0094), None);
    }
    #[test]
    fn restrict_battery_query_to_known_receivers() {
        assert!(supported(0x1532, 0x0094));
        assert!(supported(0x1532, 0x00a6));
        assert!(supported(0x1532, 0x00e0));
        assert!(!supported(0x1532, 0x0095));
        assert!(!supported(0x1532, 0x0565));
        assert!(!supported(1, 0x0094));
        assert_eq!(request(0x1f)[89], 0x85);
    }
    #[test]
    fn verify_reply_before_converting() {
        let mut report = request(0x1f);
        assert_eq!(decode(0x1f, &report), None);
        report[1] = 4;
        assert_eq!(decode(0x1f, &report), Some(Battery::Unavailable));
        report[1] = 2;
        for (raw, expected) in [(0, 0), (77, 30), (255, 100)] {
            report[10] = raw;
            report[89] = checksum(&report);
            assert_eq!(decode(0x1f, &report), Some(Battery::Percent(expected)));
        }
        report[10] ^= 1;
        assert_eq!(decode(0x1f, &report), None);
    }
}

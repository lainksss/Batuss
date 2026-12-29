use batuss::Battery;
// https://github.com/ahizechi/Battery/blob/main/src/drivers/atk_bitmouse.cpp
pub(super) fn request() -> [u8; 64] {
    let mut bytes = [0u8; 64];
    bytes[..8].copy_from_slice(&[8, 0, 0x72, 2, 0, 1, 7, 1]);
    bytes[1] = bytes[2..].iter().copied().fold(0u8, u8::wrapping_add);
    bytes
}

pub(super) fn decode(bytes: &[u8]) -> Option<Battery> {
    match bytes {
        [8, 0x72, 0xff, _, _, 7, _, _, ..] => Some(Battery::Unavailable),
        [8, 0x72, _, _, _, 7, _, level, ..] => Some(Battery::from(Some(*level))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn battery_request_has_expected_checksum_and_padding() {
        let query = request();
        assert_eq!(&query[..8], &[8, 0x7d, 0x72, 2, 0, 1, 7, 1]);
        assert!(query[8..].iter().all(|n| *n == 0));
    }
    #[test]
    fn reject_other_commands_short_packets_and_failed_reads() {
        assert_eq!(decode(&[8, 0x72, 0, 0, 0, 7, 1]), None);
        assert_eq!(decode(&[8, 0x72, 0, 0, 0, 15, 1, 1]), None);
        assert_eq!(
            decode(&[8, 0x72, 255, 0, 0, 7, 1, 0]),
            Some(Battery::Unavailable)
        );
        assert_eq!(
            decode(&[8, 0x72, 0, 0, 0, 7, 1, 0]),
            Some(Battery::Percent(0))
        );
        assert_eq!(
            decode(&[8, 0x72, 0, 0, 0, 7, 1, 101]),
            Some(Battery::Invalid(101))
        );
    }
}

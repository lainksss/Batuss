use batuss::Battery;

// BlackShark V2 HyperSpeed GET battery. See justik13/razer-blackshark-v2-hyperspeed-webhid.
// Windows includes the report ID. Only outgoing checksums include it.
pub(super) fn request() -> [u8; 64] {
    let mut packet = [0; 64];
    packet[0] = 2;
    packet[2] = 0x60;
    packet[6] = 4;
    packet[9] = 0x80;
    packet[10] = 0x21;
    packet[62] = checksum(&packet[..62]);
    packet
}

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |sum, b| sum ^ b)
}

pub(super) fn decode(bytes: &[u8]) -> Option<Battery> {
    let packet: &[u8; 64] = bytes.try_into().ok()?;
    if packet[0] != 2
        || packet[2] != 0x60
        || packet[10] != 0x21
        || packet[12] == 0
        || checksum(&packet[1..62]) != packet[62]
    {
        return None;
    }
    Some(Battery::from(Some(packet[13])))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_accept_matching_intact_reports() {
        let mut reply = request();
        assert_eq!(reply[62], 0xc7);
        reply[12] = 1;
        reply[13] = 53;
        reply[62] = checksum(&reply[1..62]);
        assert_eq!(decode(&reply), Some(Battery::Percent(53)));
        assert_eq!(decode(&reply[..14]), None);
        reply[13] ^= 1;
        assert_eq!(decode(&reply), None);
        reply[2] += 1;
        reply[62] = checksum(&reply[1..62]);
        assert_eq!(decode(&reply), None);
    }
}

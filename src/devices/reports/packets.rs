use super::Query::{self, *};
use batuss::Battery;

fn sum(data: &[u8]) -> u16 {
    data.iter().map(|&v| u16::from(v)).sum()
}

pub(super) fn compx(command: u8) -> [u8; 17] {
    let mut bytes = [0; 17];
    bytes[0] = 8;
    bytes[1] = command;
    bytes[16] = 0x55u8.wrapping_sub(8 + command);
    bytes
}

pub(super) fn checked_compx(bytes: &[u8], command: u8) -> Option<u8> {
    if bytes.len() != 17 || bytes[..2] != [8, command] || sum(bytes) as u8 != 0x55 {
        return None;
    }
    Some(bytes[6])
}

fn maono(bytes: &[u8]) -> Option<u8> {
    let [0xc4, n, 0, 0, 4, ..] = bytes else {
        return None;
    };
    let frame = bytes.get(..usize::from(*n))?;
    if frame.len() < 11 || !(frame.len() - 7).is_multiple_of(4) {
        return None;
    }
    let (body, check) = frame.split_at(frame.len() - 2);
    if sum(body).wrapping_neg().to_le_bytes() != check {
        return None;
    }
    body[5..].as_chunks::<4>().0.iter().find_map(|r| match r {
        [0x42, 0, v, 0] => Some(*v),
        _ => None,
    })
}

fn step(value: u8, max: u8) -> Battery {
    if value > max {
        Battery::Unavailable
    } else {
        Battery::Scale {
            step: value.into(),
            maximum: max.into(),
        }
    }
}

impl Query {
    pub(super) fn request(self) -> Vec<u8> {
        match self {
            ByKeyboard(mchose) => {
                let mut packet = vec![0; 20];
                packet[..3].copy_from_slice(&[0x13, 0x4a, u8::from(mchose)]);
                packet[19] = sum(&packet[..19]) as u8;
                packet
            }
            NuPhy(true) => vec![0, 0x55, 5, 0, 0x76, 54, 64, 0, 0],
            NuPhy(false) => vec![0, 0x55, 5, 0, 33, 1, 32, 0, 0],
            Pelta => vec![0xcc, 0x12, 7],
            Blk(_) => vec![0x55, 0x65, 1],
            MchoseAudio => vec![0x55, 0xaa, 1, 0, 1, 0, 1, 11, 0],
            Barracuda => crate::devices::razer::request().to_vec(),
            G325 => vec![0x50, 0x23, 11, 0, 3, 26, 0, 3, 0, 7, 10],
            Compx => compx(4).to_vec(),
            CoolerMaster => vec![0, 0x46, 0x81, 0],
            Msi => vec![0, 15, 32],
            Syn => vec![0, 0x8a, 7, 6, 1],
            Kone => vec![0, 0x90, 10],
            Aerox(cmd) | AeroxGen2(cmd) => vec![0, cmd],
            Arctis | Nova5 | Nova7(_) => vec![0, 0xb0],
            Cherry => vec![4, 0x72, 0, 0x1a, 3, 0, 0, 0x55],
            Evision(kind) => {
                let [lo, hi] = (std::process::id() as u16).max(1).to_le_bytes();
                vec![4, lo, hi, 0x1a, kind]
            }
            RogMouse(_) => vec![0, 0x12, 7],
            RogKeyboard(_) => vec![0, 0x12, 1],
            Glw => vec![0, 0x55, 5, 0, 56, 56, 0, 0, 0],
            Maono => {
                let mut bytes = vec![0xc4, 9, 0, 0, 4, 0x42, 0];
                bytes.extend(sum(&bytes).wrapping_neg().to_le_bytes());
                bytes
            }
        }
    }

    // hidapi removes the leading zero from unnumbered input reports.
    pub(super) fn decode(self, request: &[u8], r: &[u8]) -> Option<Battery> {
        if request == r {
            return None;
        }
        let missing = Some(Battery::Unavailable);
        let percent = match self {
            ByKeyboard(mchose) if r.len() == 20 && r[0] == 0x13 && r[1] & 127 == 0x4a => {
                let single = mchose && r[19] == 0 && r[2..4] == [1, 0];
                if !single && sum(&r[..19]) as u8 != r[19] {
                    return None;
                }
                if r[5] == 0 {
                    return missing;
                }
                r[5]
            }
            NuPhy(receiver)
                if r.len() == 64
                    && r[..3] == [0xaa, 5, 0]
                    && r[4..8] == request[5..9]
                    && sum(&r[4..]) as u8 == r[3] =>
            {
                if receiver {
                    r[40]
                } else {
                    r[8] & 127
                }
            }
            Pelta if r.starts_with(&[0xcc, 0xff, 0xaa]) => return missing,
            Pelta if r.len() >= 8 && r.starts_with(&[0xcc, 0x12, 7, 0, 0]) => {
                if r[6] > 100 {
                    return missing;
                }
                r[6]
            }
            Blk(xiberia)
                if r.len() == 64 && r.starts_with(&[0x55, 0x65]) && matches!(r[3], 0 | 2) =>
            {
                if xiberia && r[3] == 0 {
                    return missing;
                }
                r[2]
            }
            MchoseAudio
                if r.len() >= 11
                    && r.starts_with(&[0x55, 0xaa, 1])
                    && r[5..8] == [0, 1, 11]
                    && r[4] >= 3 =>
            {
                let end = 7 + usize::from(r[4]);
                let check = *r.get(end)?;
                let expected = match r[3] {
                    0 => 0,
                    1 => r[3..end].iter().fold(0, |v, b| v ^ b),
                    _ => return None,
                };
                if check != expected {
                    return None;
                }
                if r[8] == 0 {
                    return missing;
                }
                r[9] & 127
            }
            Barracuda if r.starts_with(&[2, 2, 0x60, 0, 0, 0, 5, 0, 0x80, 0x80, 0x21, 1, 1]) => {
                return crate::devices::razer::decode(r);
            }
            G325 if r.len() >= 14 && r.starts_with(&[0x50, 0x23, 11, 0, 3, 16, 0, 6, 0, 7, 10]) => {
                r[12]
            }
            Compx => checked_compx(r, 4)?,
            CoolerMaster if r.starts_with(&[0x47, 0x81]) && r.len() >= 13 && r[12] <= 1 => {
                if r[10] == 0 {
                    return missing;
                }
                r[10]
            }
            Msi if r.starts_with(&[15, 32]) => {
                let value = *r.get(14)?;
                if value == 0 {
                    return missing;
                }
                value & 127
            }
            Syn if r.starts_with(&[0x8a, 0x83, 6, 2]) && r.len() >= 10 => {
                return Some(step(r[4], 5));
            }
            Kone if r.starts_with(&[0x90, 10, 4]) && r.len() >= 6 && r[5] != 0 => r[5],
            Aerox(cmd) if r.first() == Some(&cmd) => {
                let level = r.get(1)? & 127;
                if !(1..=21).contains(&level) {
                    return missing;
                }
                (level - 1) * 5
            }
            AeroxGen2(cmd) if r.len() >= 3 && r[0] == cmd && r[1] <= 2 => {
                if cmd == 0xd2 && r[1] == 0 && r[2] == 0 {
                    return missing;
                }
                r[2]
            }
            Arctis | Nova5 | Nova7(_) if r.len() >= 7 && r[0] == 0xb0 => match self {
                Arctis if r[1] == 0 => return Some(step(r[2], 4)),
                Nova5 if r[1] < 2 => r[3],
                Nova7(true) if (1..=3).contains(&r[3]) => return Some(step(r[2], 4)),
                Nova7(false) if (1..=3).contains(&r[3]) => r[2],
                _ => return missing,
            },
            RogMouse(_) | RogKeyboard(_) if r.starts_with(&[0xff, 0xaa]) => return missing,
            RogKeyboard(index) if r.starts_with(&[0x12, 1]) && r.len() >= 11 => *r.get(index)?,
            RogMouse(coarse) if r.starts_with(&[0x12, 7]) && r.len() >= 11 => {
                if r[4] == 0 {
                    return missing;
                }
                if coarse {
                    return Some(step(r[4], 4));
                }
                r[4]
            }
            Evision(_)
                if r.len() >= 10 && r[..4] == request[..4] && r[5..7] == [0, 0] && r[9] <= 2 =>
            {
                r[8]
            }
            Cherry
                if r.len() >= 10
                    && r[0] == 4
                    && r[3] == 0x1a
                    && sum(&r[3..]).to_le_bytes() == r[1..3] =>
            {
                r[8]
            }
            Glw if r.len() == 64
                && r.starts_with(&[0xaa, 5])
                && r[4..7] == [56, 0, 0]
                && sum(&r[4..]) as u8 == r[3] =>
            {
                r[40] & 127
            }
            Maono => maono(r)?,
            _ => return None,
        };
        Some(Battery::from(Some(percent)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn decode(q: Query, bytes: &[u8]) -> Option<Battery> {
        q.decode(&q.request(), bytes)
    }
    #[test]
    fn compx_checks_link_opcode_and_checksum() {
        assert_eq!(compx(3)[16], 0x4a);
        assert_eq!(checked_compx(&compx(3), 3), Some(0));
        let mut bytes = compx(4);
        bytes[6] = 80;
        bytes[16] = 0xf9;
        assert_eq!(decode(Compx, &bytes), Some(Battery::Percent(80)));
        assert_eq!(checked_compx(&bytes, 3), None);
        bytes[8] ^= 1;
        assert_eq!(decode(Compx, &bytes), None);
    }
    #[test]
    fn microphone_checks_register_and_length() {
        assert_eq!(Maono.request(), [0xc4, 9, 0, 0, 4, 0x42, 0, 0xed, 0xfe]);
        let mut reply = [0xc4, 11, 0, 0, 4, 0x42, 0, 70, 0, 0xa5, 0xfe];
        assert_eq!(decode(Maono, &reply), Some(Battery::Percent(70)));
        reply[5] = 0x43;
        assert_eq!(decode(Maono, &reply), None);
        reply[1] = 255;
        assert_eq!(decode(Maono, &reply), None);
    }
    #[test]
    fn keep_native_levels_and_suppress_sleep_values() {
        assert_eq!(decode(Aerox(0xd2), &[0xd2, 0]), Some(Battery::Unavailable));
        assert_eq!(
            decode(Aerox(0xd2), &[0xd2, 0x8b]),
            Some(Battery::Percent(50))
        );
        assert_eq!(
            decode(AeroxGen2(0xd2), &[0xd2, 1, 71]),
            Some(Battery::Percent(71))
        );
        assert_eq!(
            decode(Syn, &[138, 131, 6, 2, 4, 0, 80, 15, 80, 15]),
            Some(step(4, 5))
        );
        let nova = [0xb0, 0, 3, 3, 0, 0, 0];
        assert_eq!(decode(Nova7(true), &nova), Some(step(3, 4)));
        assert_eq!(decode(Nova7(false), &nova), Some(Battery::Percent(3)));
        assert_eq!(decode(Arctis, &nova), Some(step(3, 4)));
        assert_eq!(
            decode(Nova5, &[0xb0, 2, 0, 0, 0, 0, 0]),
            Some(Battery::Unavailable)
        );
    }
    #[test]
    fn reject_corrupt_keyboard_frames() {
        let mut glw = [0; 64];
        glw[..5].copy_from_slice(&[0xaa, 5, 0, 141, 56]);
        glw[40] = 85;
        assert_eq!(decode(Glw, &glw), Some(Battery::Percent(85)));
        glw[16] ^= 1;
        assert_eq!(decode(Glw, &glw), None);
        let mut reply = Evision(6).request();
        reply.extend([0, 0, 0, 93, 0]);
        assert_eq!(decode(Evision(6), &reply), Some(Battery::Percent(93)));
        reply[1] ^= 1;
        assert_eq!(decode(Evision(6), &reply), None);
        assert_eq!(
            decode(Cherry, &[4, 126, 0, 26, 0, 0, 0, 0, 100, 0]),
            Some(Battery::Percent(100))
        );
    }
    #[test]
    fn vendor_response_offsets() {
        for (q, header, index, raw, expected) in [
            (Msi, [15, 32], 14, 0xb2, 50),
            (CoolerMaster, [0x47, 0x81], 10, 52, 52),
            (RogKeyboard(10), [0x12, 1], 10, 99, 99),
            (RogMouse(false), [0x12, 7], 4, 82, 82),
        ] {
            let mut r = [0; 32];
            r[..2].copy_from_slice(&header);
            r[index] = raw;
            assert_eq!(decode(q, &r), Some(Battery::Percent(expected)));
            assert_eq!(decode(q, &r[..index]), None);
        }
        assert_eq!(
            decode(Kone, &[0x90, 10, 4, 0, 0, 61]),
            Some(Battery::Percent(61))
        );
    }

    // Battery fields from the three observations in Sapd/HeadsetControl issue 581.
    #[test]
    fn g325_skips_ack_and_uses_displayed_level() {
        assert_eq!(decode(G325, &[80, 35, 3, 0, 3, 26, 0, 0]), None);
        for (raw, display, charging) in [(90, 90, 0), (89, 90, 2), (100, 100, 2)] {
            let frame = [80, 35, 11, 0, 3, 16, 0, 6, 0, 7, 10, raw, display, charging];
            assert_eq!(decode(G325, &frame), Some(Battery::Percent(display)));
        }
    }

    #[test]
    fn ignore_empty_reports_and_request_echoes() {
        for query in [
            ByKeyboard(true),
            NuPhy(true),
            NuPhy(false),
            Pelta,
            Blk(false),
            MchoseAudio,
            Barracuda,
            G325,
            Compx,
            CoolerMaster,
            Msi,
            Syn,
            Kone,
            Aerox(0xd2),
            AeroxGen2(0x92),
            Arctis,
            Nova5,
            Nova7(true),
            Cherry,
            Evision(6),
            RogMouse(false),
            RogKeyboard(10),
            Glw,
            Maono,
        ] {
            let mut request = query.request();
            let size = (1..=65).find(|n| query.accepts(*n, *n)).unwrap();
            assert!(request.len() <= size as usize);
            request.resize(size as usize, 0);
            assert_eq!(query.decode(&request, &[]), None);
            assert_eq!(query.decode(&request, &request), None);
        }
    }

    #[test]
    fn verify_keyboard_reply_and_transport() {
        let mut frame = [0; 20];
        frame[..6].copy_from_slice(&[19, 202, 1, 0, 0, 83]);
        assert_eq!(decode(ByKeyboard(false), &frame), None);
        assert_eq!(decode(ByKeyboard(true), &frame), Some(Battery::Percent(83)));
        frame[19] = 49;
        assert_eq!(
            decode(ByKeyboard(false), &frame),
            Some(Battery::Percent(83))
        );
        let mut reply = [0; 64];
        reply[..6].copy_from_slice(&[170, 5, 0, 190, 54, 64]);
        reply[40] = 72;
        assert_eq!(decode(NuPhy(true), &reply), Some(Battery::Percent(72)));
        assert_eq!(decode(NuPhy(false), &reply), None);
    }
    #[test]
    fn headset_status_is_not_always_a_percentage() {
        let mut frame = [0; 64];
        frame[..4].copy_from_slice(&[85, 101, 64, 0]);
        assert_eq!(decode(Blk(true), &frame), Some(Battery::Unavailable));
        assert_eq!(decode(Blk(false), &frame), Some(Battery::Percent(64)));
        assert_eq!(
            decode(Pelta, &[204, 18, 7, 0, 0, 255, 170, 0]),
            Some(Battery::Unavailable)
        );
        assert_eq!(
            decode(Pelta, &[204, 18, 7, 0, 0, 1, 41, 20]),
            Some(Battery::Percent(41))
        );
        assert_eq!(
            decode(MchoseAudio, &[85, 170, 1, 0, 3, 0, 1, 11, 1, 189, 0]),
            Some(Battery::Percent(61))
        );
        assert_eq!(
            decode(MchoseAudio, &[85, 170, 1, 0, 3, 0, 1, 11, 0, 93, 0]),
            Some(Battery::Unavailable)
        );
        frame[..14].copy_from_slice(&[2, 2, 96, 0, 0, 0, 5, 0, 128, 128, 33, 1, 1, 60]);
        frame[62] = frame[1..62].iter().fold(0, |v, b| v ^ b);
        assert_eq!(decode(Barracuda, &frame), Some(Battery::Percent(60)));
        frame[1] = 0;
        assert_eq!(decode(Barracuda, &frame), None);
    }
}

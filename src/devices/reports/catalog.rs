// Protocol sources and limitations are listed in README.md.
// An unknown product, collection or report layout must never trigger a probe.
use super::Query::{self, *};

pub(super) fn lookup(
    id: (u16, u16),
    channel: (u16, u16, i32),
    product: &str,
) -> Option<(&'static str, Query)> {
    let (page, usage, interface) = channel;
    let (vid, pid) = id;
    let model = product.trim().to_ascii_uppercase();
    let model = model.strip_suffix(" 2.4G DONGLE").unwrap_or(&model);
    let result = match (vid, pid, page, usage, interface) {
        (0x320f, 0x50c3, 0xff1c, 0x92, 1) => ("AJAZZ AK992", Evision(0)),
        (0x3554, 0xfa09, 0xff02 | 0xff04, 2, _) => ("BY keyboard", ByKeyboard(false)),
        (0x41e4, 0x2001 | 0x2004, 0xff02 | 0xff04, 2, _) => ("MCHOSE keyboard", ByKeyboard(true)),
        (0x258a, 0x0150 | 0x0148 | 0x01bb | 0x01e4, 0xff02, 2, _)
        | (0x3837, 0x201b, 0xff02, 2, _) => ("BY keyboard", ByKeyboard(false)),
        (0x19f5, 0xa011, 1, 0, 1) => ("NuPhy WH80", NuPhy(false)),
        (0x19f5, 0x8f01, 1, 0, _) => ("NuPhy WH80", NuPhy(true)),
        (0x0b05, 0x1b82 | 0x1b84 | 0x1afa | 0x1e6b, 0xff00, 1, 3) => ("ROG headset", Pelta),
        (0x38a6, 1, 0xff90, 1, 0) => ("AULA A7 Pro", Blk(false)),
        (0x36f9, 0xc001, 0xff90, 1, 0) => ("XIBERIA K03S", Blk(true)),
        (0x3837, 0x6011, 0xff07, 0x0222, _) => ("MCHOSE V9 Pro 2", MchoseAudio),
        (0x1532, 0x0574, 0xff14, 1, 3) => ("Razer Barracuda X Chroma", Barracuda),
        (0x046d, 0x0b21, 0xffa0, 1, 3) => ("Logitech G325", G325),
        // CompX 17-byte protocol. Only known products on the command collection.
        (
            0x3554,
            0xf58a | 0xf58e | 0xf505 | 0xf55d | 0xf5d5 | 0xfb44 | 0xf512 | 0xf527,
            0xff02,
            2,
            _,
        )
        | (0x373b, 0x1085 | 0x104d, 0xff02, 2, _)
        | (0x1b1c, 0x2b2a | 0x2b34 | 0x2b35 | 0x2b28, 0xff02, 2, _)
        | (0x046a, 0x0330, 0xff02, 2, _)
        | (0x3770, 0x0200, 0xff02, 2, _)
        | (0x3710, 0x5406, 0xff02, 2, _) => ("CompX", Compx),
        (0x2516, 0x01b7 | 0x0169 | 0x0167, 0xff0a, _, 3) => ("Cooler Master", CoolerMaster),
        (0x0db0, 0x9e22, 0xff0d, 0xb0, 1) | (0x0db0, 0x0d3c | 0x0d3b, 0xff00, 1, 1) => ("MSI", Msi),
        (0x1e7d, 0x2c8e, 0xff00, _, _) | (0x1e7d, 0x2c92, 0xff13, _, 1) => ("ROCCAT", Kone),
        (0x1e7d, 0x3a3f, 0xff00, 1, 0) => ("ROCCAT", Syn),
        (0x352f, 0x040e, 0x0c, 1, 3) => ("MAONO", Maono),
        (0x3837, 0x3033, 1, 0, _)
            if matches!(
                model,
                "MCHOSE G75 V2 2.4G" | "MCHOSE G87 V2 2.4G" | "MCHOSE K99 V3 2.4G"
            ) =>
        {
            ("MCHOSE GLW", Glw)
        }
        (
            0x046a,
            0x00ea | 0x00e3 | 0x01b7 | 0x01b2 | 0x01e4 | 0x01f9 | 0x01e8 | 0x01db | 0x01da | 0x00ec
            | 0x00e5 | 0x01c3 | 0x01c2 | 0x01ac | 0x01e0 | 0x01cf | 0x01ce | 0x0305,
            0xff1c,
            0x92,
            _,
        ) => ("CHERRY", Cherry),
        (0x320f, 0x5088 | 0x5055, 0xff1c, 0x92, _) => (
            "Evision",
            match model {
                "ATK V75X" | "RAINY 75" => Evision(0),
                "VGN S99" | "VGN V98PRO V2" | "VGN V98 PRO" | "VGN V98PRO" | "VGN N75 PRO"
                | "VGN VXE75 V2" | "VGN VXE75" | "VXE V87" | "VXE V87 RGB" => Evision(6),
                _ => return None,
            },
        ),
        (0x373b, 0x1012, 0xff1c, 0x92, _) if model == "ATK Z87 DONGLE" => ("ATK", Evision(0)),
        (0x373b, 0x305f, 0xff1c, 0x92, _) if model == "ATK V100" => ("ATK", Evision(0)),
        (
            0x1038,
            0x1838 | 0x1878 | 0x1852 | 0x185c | 0x1858 | 0x1874 | 0x1840 | 0x1848 | 0x1860,
            0xff00..=0xffff,
            _,
            3,
        ) => ("SteelSeries", Aerox(0xd2)),
        (
            0x1038,
            0x183a | 0x187a | 0x1854 | 0x185e | 0x185a | 0x1842 | 0x184a,
            0xff00..=0xffff,
            _,
            3,
        ) => ("SteelSeries", Aerox(0x92)),
        (0x1038, 0x1890 | 0x1892, 0xff00..=0xffff, _, 3) => (
            "SteelSeries",
            AeroxGen2(if pid == 0x1890 { 0xd2 } else { 0x92 }),
        ),
        (0x1038, 0x220e | 0x2212 | 0x2216 | 0x2236, 0xffc0, 1, _) => ("SteelSeries", Arctis),
        (0x1038, 0x2269 | 0x226d | 0x2232 | 0x2253 | 0x2255 | 0x2264, 0xffc0, 1, _) => {
            ("SteelSeries", Nova5)
        }
        (0x1038, 0x2202 | 0x2206 | 0x220a | 0x223a | 0x227a | 0x22a4, 0xffc0, 1, _) => {
            ("SteelSeries", Nova7(true))
        }
        (
            0x1038,
            0x22a1 | 0x227e | 0x2258 | 0x229e | 0x22ad | 0x22a9 | 0x22a5 | 0x22a7 | 0x22ab,
            0xffc0,
            1,
            _,
        ) => ("SteelSeries", Nova7(false)),
        (
            0x0b05,
            0x1a85 | 0x1a83 | 0x1c10 | 0x1b3f | 0x1cef | 0x1c25 | 0x1c24 | 0x1aae | 0x1b78,
            0xff00..=0xffff,
            _,
            1,
        ) => ("ROG", RogKeyboard(5)),
        (0x0b05, 0x193e | 0x193c, 0xff00..=0xffff, _, 1) => ("ROG", RogKeyboard(10)),
        (0x0b05, 0x18e3, 0xff00..=0xffff, _, 0) | (0x0b05, 0x18a0, 0xff00..=0xffff, _, 2) => {
            ("ROG", RogMouse(true))
        }
        (
            0x0b05,
            0x1a1a | 0x1a18 | 0x197f | 0x197d | 0x1a72 | 0x1a70 | 0x1b0c,
            0xff00..=0xffff,
            _,
            0,
        ) => ("ROG", RogMouse(false)),
        _ => return None,
    };
    Some(result)
}

impl Query {
    pub(super) fn accepts(self, input: u16, output: u16) -> bool {
        match self {
            ByKeyboard(_) => input == 20 && output == 20,
            NuPhy(_) => input == 65 && output == 65,
            Compx => input == 17 && output == 17,
            Barracuda | Blk(_) | MchoseAudio | Pelta | G325 | Maono | Cherry => {
                input == 64 && output == 64
            }
            Msi | Syn | Kone | Glw => input == 65 && output == 65,
            CoolerMaster => input == output && matches!(output, 33 | 65),
            Evision(_) => input == output && matches!(output, 32 | 64),
            Arctis | Nova5 | Nova7(_) => (8..=65).contains(&input) && (2..=65).contains(&output),
            Aerox(_) | AeroxGen2(_) => (4..=65).contains(&input) && (2..=65).contains(&output),
            RogMouse(_) | RogKeyboard(_) => {
                (12..=65).contains(&input) && (12..=65).contains(&output)
            }
        }
    }
}

#[test]
fn shared_ids_require_matching_channels_and_models() {
    assert_eq!(
        lookup((0x3554, 0xfb44), (0xff02, 2, 1), "").unwrap().1,
        Compx
    );
    assert!(lookup((0x3554, 0xfb44), (0xff03, 2, 1), "").is_none());
    assert!(!Compx.accepts(17, 64));
    let keyboard = |name| lookup((0x320f, 0x5088), (0xff1c, 0x92, 1), name);
    assert_eq!(keyboard("VGN S99 2.4G Dongle").unwrap().1, Evision(6));
    assert_eq!(keyboard("ATK V75X").unwrap().1, Evision(0));
    assert!(keyboard("Unknown").is_none());
    assert!(lookup((0x3837, 0x3033), (1, 0, 0), "MCHOSE K87S 2.4G").is_none());
}

#[test]
fn audio_and_keyboard_routes_are_specific() {
    for (vid, pid, page, usage, iface, len, query) in [
        (0x3554, 0xfa09, 0xff02, 2, 1, 20, ByKeyboard(false)),
        (0x320f, 0x50c3, 0xff1c, 0x92, 1, 64, Evision(0)),
        (0x19f5, 0x8f01, 1, 0, 1, 65, NuPhy(true)),
        (0x1532, 0x0574, 0xff14, 1, 3, 64, Barracuda),
        (0x0b05, 0x1b84, 0xff00, 1, 3, 64, Pelta),
        (0x3837, 0x6011, 0xff07, 0x222, 3, 64, MchoseAudio),
        (0x046a, 0x0305, 0xff1c, 0x92, 1, 64, Cherry),
    ] {
        let (_, matched) = lookup((vid, pid), (page, usage, iface), "").unwrap();
        assert_eq!(matched, query);
        assert!(matched.accepts(len, len));
        assert!(!matched.accepts(9, 9));
        assert!(lookup((vid, pid), (page, usage + 1, iface), "").is_none());
    }
}

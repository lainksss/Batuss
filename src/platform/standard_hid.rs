use super::wait;
use batuss::Battery;
use windows::{
    Devices::HumanInterfaceDevice::{HidDevice, HidReportType},
    Storage::FileAccessMode,
    core::Result,
};

// USB HID Usage Tables, Generic Device Controls / Battery Strength.
const STRENGTH: (u16, u16) = (0x06, 0x20);
// USB HID Power Device Class, Battery System / RelativeStateOfCharge.
const RELATIVE_CHARGE: (u16, u16) = (0x85, 0x64);

fn percentage(raw: i64, min: i32, max: i32) -> Option<Battery> {
    let (min, max) = (i64::from(min), i64::from(max));
    // Keep coarse scales as native steps instead of implying single-percent precision.
    if min >= max || !(min..=max).contains(&raw) {
        return None;
    }
    if min == 0 && max == 100 {
        return Some(Battery::Percent(raw as u8));
    }
    Some(Battery::Scale {
        step: (raw - min) as u32,
        maximum: (max - min) as u32,
    })
}

pub(super) fn read(path: &str) -> Result<Option<Battery>> {
    let device = wait(HidDevice::FromIdAsync(&path.into(), FileAccessMode::Read)?)?;
    for (page, usage) in [RELATIVE_CHARGE, STRENGTH] {
        let Ok(fields) = device.GetNumericControlDescriptions(HidReportType::Feature, page, usage)
        else {
            continue;
        };
        match fields.Size()? {
            0 => continue,
            1 => (),
            _ => return Ok(None),
        }
        let field = fields.GetAt(0)?;
        let report = wait(device.GetFeatureReportByIdAsync(field.ReportId()?)?)?;
        let raw = report.GetNumericControlByDescription(&field)?.Value()?;
        if (page, usage) == RELATIVE_CHARGE {
            return Ok(relative_charge(raw));
        }
        return Ok(percentage(
            raw,
            field.LogicalMinimum()?,
            field.LogicalMaximum()?,
        ));
    }
    Ok(None)
}

fn relative_charge(raw: i64) -> Option<Battery> {
    (0..=100)
        .contains(&raw)
        .then_some(Battery::Percent(raw as u8))
}

#[test]
fn charge_uses_percent_even_for_byte_sized_fields() {
    assert_eq!(relative_charge(81), Some(Battery::Percent(81)));
    for raw in [-1, 101, 255, 256] {
        assert_eq!(relative_charge(raw), None);
    }
}

#[test]
fn respect_declared_range_and_reject_sentinels() {
    assert_eq!(percentage(255, 0, 100), None);
    assert_eq!(percentage(0, 0, 0), None);
    assert_eq!(percentage(0, 0, 100), Some(Battery::Percent(0)));
    assert_eq!(percentage(47, 0, 100), Some(Battery::Percent(47)));
    assert_eq!(
        percentage(3, 1, 5),
        Some(Battery::Scale {
            step: 2,
            maximum: 4
        })
    );
}

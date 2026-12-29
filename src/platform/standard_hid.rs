use super::wait;
use batuss::Battery;
use windows::{
    Devices::HumanInterfaceDevice::{HidDevice, HidReportType},
    Storage::FileAccessMode,
    core::Result,
};

// USB HID Usage Tables, Generic Device Controls / Battery Strength.
const PAGE: u16 = 0x06;
const STRENGTH: u16 = 0x20;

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
    let fields = device.GetNumericControlDescriptions(HidReportType::Feature, PAGE, STRENGTH)?;
    if fields.Size()? != 1 {
        return Ok(None);
    }
    let field = fields.GetAt(0)?;
    let report = wait(device.GetFeatureReportByIdAsync(field.ReportId()?)?)?;
    let raw = report.GetNumericControlByDescription(&field)?.Value()?;
    Ok(percentage(
        raw,
        field.LogicalMinimum()?,
        field.LogicalMaximum()?,
    ))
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

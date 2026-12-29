use crate::inventory::{Collection, Inventory};
use batuss::{Battery, Level};
use windows::Win32::UI::Input::XboxController::*;

fn decode(kind: BATTERY_TYPE, level: BATTERY_LEVEL) -> Option<Battery> {
    match kind {
        BATTERY_TYPE_DISCONNECTED => None,
        BATTERY_TYPE_WIRED => Some(Battery::NoBattery),
        BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH => Some(match level {
            BATTERY_LEVEL_EMPTY => Battery::Level(Level::Empty),
            BATTERY_LEVEL_LOW => Battery::Level(Level::Low),
            BATTERY_LEVEL_MEDIUM => Battery::Level(Level::Medium),
            BATTERY_LEVEL_FULL => Battery::Level(Level::Full),
            _ => Battery::Unavailable,
        }),
        _ => Some(Battery::Unavailable),
    }
}

pub(super) fn scan(inventory: &mut Inventory) {
    for slot in 0..4 {
        let mut info = XINPUT_BATTERY_INFORMATION::default();
        // SAFETY: slot is in the XInput range and info is writable for the entire call.
        let status =
            unsafe { XInputGetBatteryInformation(slot, BATTERY_DEVTYPE_GAMEPAD, &mut info) };
        if status == 0
            && let Some(battery) = decode(info.BatteryType, info.BatteryLevel)
        {
            inventory.add(Collection::endpoint(
                format!("Controller {}", slot + 1),
                None,
                "XInput",
                Ok(battery),
            ));
        }
    }
}

#[test]
fn levels_only_apply_to_known_wireless_types() {
    assert_eq!(
        decode(BATTERY_TYPE_NIMH, BATTERY_LEVEL_MEDIUM),
        Some(Battery::Level(Level::Medium))
    );
    assert_eq!(
        decode(BATTERY_TYPE_ALKALINE, BATTERY_LEVEL_EMPTY),
        Some(Battery::Level(Level::Empty))
    );
    assert_eq!(
        decode(BATTERY_TYPE_WIRED, BATTERY_LEVEL_FULL),
        Some(Battery::NoBattery)
    );
    assert_eq!(
        decode(BATTERY_TYPE_UNKNOWN, BATTERY_LEVEL_EMPTY),
        Some(Battery::Unavailable)
    );
    assert_eq!(decode(BATTERY_TYPE_DISCONNECTED, BATTERY_LEVEL_EMPTY), None);
}

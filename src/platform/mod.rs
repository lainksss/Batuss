mod bluetooth;
pub(crate) mod feature;
mod standard_hid;
mod xinput;
use crate::inventory::{Collection, Inventory};
use batuss::Battery;
use hidapi::{BusType, HidApi};
use std::{sync::mpsc, time::Duration};
use windows::Devices::Enumeration::DeviceInformationKind;
use windows::core::RuntimeType;
use windows::{
    Devices::Enumeration::DeviceInformation,
    Foundation::IPropertyValue,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::{HSTRING, Interface, Result},
};
use windows_collections::IIterable;
use windows_future::IAsyncOperation;

const CONTAINER: &str = "System.Devices.ContainerId";
const BATTERY: &str = "System.Devices.BatteryLife";

const PNP_LEVEL: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";

fn wait<T: RuntimeType + Send + 'static>(operation: IAsyncOperation<T>) -> Result<T> {
    let (sender, receiver) = mpsc::sync_channel(1);
    operation.when(move |result| {
        let _ = sender.send(result);
    })?;
    receiver
        .recv_timeout(Duration::from_secs(3))
        .unwrap_or_else(|_| {
            let _ = operation.Cancel();
            Err(windows::core::Error::from_hresult(
                windows::core::HRESULT::from_win32(1460),
            ))
        })
}

fn keys() -> IIterable<HSTRING> {
    vec![CONTAINER.into(), BATTERY.into(), PNP_LEVEL.into()].into()
}

fn properties(path: &str) -> Result<(Option<u128>, Result<Battery>)> {
    let info = wait(DeviceInformation::CreateFromIdAsyncAdditionalProperties(
        &path.into(),
        &keys(),
    )?)?;
    metadata(&info)
}

fn metadata(info: &DeviceInformation) -> Result<(Option<u128>, Result<Battery>)> {
    let map = info.Properties()?;
    let property = |name: &str| -> Result<Option<IPropertyValue>> {
        let key = HSTRING::from(name);
        if !map.HasKey(&key)? {
            return Ok(None);
        }
        let value = match map.Lookup(&key) {
            // WinRT can include an absent property as a null object with S_OK.
            Err(e) if e.code().0 == 0 => return Ok(None),
            other => other?,
        };
        Ok(Some(value.cast()?))
    };
    let id = property(CONTAINER)?
        .map(|p| p.GetGuid())
        .transpose()?
        .map(|g| g.to_u128())
        .filter(|id| *id != 0);
    let battery = property(BATTERY)
        .and_then(|v| match v {
            Some(_) => Ok(v),
            None => property(PNP_LEVEL),
        })
        .and_then(|value| value.map(|p| p.GetUInt8()).transpose())
        .map(Battery::from);
    Ok((id, battery))
}

fn windows_levels(
    dump: bool,
    links: &bluetooth::Connections,
    inventory: &mut Inventory,
    kind: DeviceInformationKind,
    filter: &str,
) -> Result<()> {
    let devices = wait(
        DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
            &filter.into(),
            &keys(),
            kind,
        )?,
    )?;
    for info in devices {
        let Ok((mut container, reading)) = metadata(&info) else {
            continue;
        };
        if dump
            && kind == DeviceInformationKind::Device
            && let Ok(id) = info.Id()
            && let Some((vid, pid)) = usb_parent(&id.to_string())
        {
            let mut item = Collection::endpoint(
                info.Name().unwrap_or_default().to_string(),
                container,
                "USB",
                Ok(Battery::Unavailable),
            );
            item.vid = vid;
            item.pid = pid;
            inventory.add(item);
        }
        let Ok(Battery::Percent(n)) = reading else {
            continue;
        };
        if kind == DeviceInformationKind::DeviceContainer {
            container = info
                .Id()
                .ok()
                .and_then(|id| {
                    u128::from_str_radix(&id.to_string().replace(['{', '}', '-'], ""), 16).ok()
                })
                .or(container);
        }
        let bt = info.Id().is_ok_and(|s| s.to_string().starts_with("BTH"));
        if !links.allows(container, bt) || inventory.has_reading(container) {
            continue;
        }
        inventory.add(Collection::endpoint(
            info.Name().unwrap_or_default().to_string(),
            container,
            "Windows",
            Ok(Battery::Percent(n)),
        ));
    }
    Ok(())
}

pub fn scan(dump: bool) -> std::result::Result<Inventory, Box<dyn std::error::Error>> {
    let mut inventory = Inventory::default();
    xinput::scan(&mut inventory);
    // SAFETY: this CLI owns the calling thread and balances successful initialization below.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let links = bluetooth::Connections::discover();
    for (kind, filter) in [
        (
            DeviceInformationKind::DeviceContainer,
            "System.Devices.Connected:=System.StructuredQueryType.Boolean#True",
        ),
        (
            DeviceInformationKind::Device,
            "System.Devices.Present:=System.StructuredQueryType.Boolean#True",
        ),
    ] {
        if let Err(e) = windows_levels(dump, &links, &mut inventory, kind, filter) {
            eprintln!("Windows enumeration {kind:?}: {:?}", e.code());
        }
    }
    links.scan(&mut inventory, dump);
    if let Err(e) = hid_scan(dump, &links, &mut inventory) {
        eprintln!("HID enumeration: {e}");
    }
    // SAFETY: all WinRT objects were dropped on this thread before teardown.
    unsafe { RoUninitialize() };
    Ok(inventory)
}

fn hid_scan(
    dump: bool,
    links: &bluetooth::Connections,
    inventory: &mut Inventory,
) -> hidapi::HidResult<()> {
    let api = HidApi::new()?;
    let mut pending = Vec::new();
    for device in api
        .device_list()
        .filter(|d| matches!(d.bus_type(), BusType::Usb | BusType::Bluetooth))
    {
        let (container, battery) = match properties(&device.path().to_string_lossy()) {
            Ok((id, result)) => (id, result.map_err(|e| format!("{:?}", e.code()))),
            Err(error) => (None, Err(format!("metadata {:?}", error.code()))),
        };
        if !links.allows(container, matches!(device.bus_type(), BusType::Bluetooth)) {
            continue;
        }
        if dump {
            let reports = feature::FeaturePort::open(&device.path().to_string_lossy())
                .and_then(|port| port.caps())
                .map(|caps| {
                    [
                        caps.InputReportByteLength,
                        caps.OutputReportByteLength,
                        caps.FeatureReportByteLength,
                    ]
                });
            add_hid(inventory, device, container, "Windows", battery, reports);
        } else {
            pending.push((device, container, battery));
        }
    }
    // Read Windows metadata for all siblings before opening vendor interfaces.
    pending.sort_by_key(|(_, _, level)| !matches!(level, Ok(Battery::Percent(_))));
    let mut fallback = Vec::new();
    for (device, container, battery) in pending {
        let (source, battery) =
            if inventory.has_reading(container) || matches!(battery, Ok(Battery::Percent(_))) {
                ("Windows", battery)
            } else if let Ok(Some(value)) = standard_hid::read(&device.path().to_string_lossy()) {
                ("HID Battery Strength", Ok(value))
            } else {
                fallback.push((device, container, battery));
                continue;
            };
        add_hid(inventory, device, container, source, battery, None);
    }
    let mut receivers = crate::devices::logitech::Receivers::default();
    for (device, container, battery) in fallback {
        if !inventory.has_reading(container) {
            receivers.register(&api, device, container);
        }
        let (source, battery) = if inventory.has_reading(container) {
            ("Windows", battery)
        } else {
            crate::devices::check(&api, device).unwrap_or(("Windows", battery))
        };
        add_hid(inventory, device, container, source, battery, None);
    }
    receivers.scan(inventory);
    Ok(())
}

fn add_hid(
    inventory: &mut Inventory,
    device: &hidapi::DeviceInfo,
    container: Option<u128>,
    source: &'static str,
    battery: std::result::Result<Battery, String>,
    reports: Option<[u16; 3]>,
) {
    inventory.add(Collection {
        reports,
        source,
        container,
        product: device
            .product_string()
            .unwrap_or("Unknown USB HID")
            .to_owned(),
        vid: device.vendor_id(),
        pid: device.product_id(),
        revision: device.release_number(),
        interface: device.interface_number(),
        page: device.usage_page(),
        usage: device.usage(),
        battery,
    });
}

// Keep only VID/PID from physical USB parents. Never print the instance suffix.
fn usb_parent(instance: &str) -> Option<(u16, u16)> {
    let mut parts = instance.split('\\');
    if !parts.next()?.eq_ignore_ascii_case("USB") {
        return None;
    }
    let hardware = parts.next()?.to_ascii_uppercase();
    let (vid, pid) = hardware.strip_prefix("VID_")?.split_once("&PID_")?;
    if vid.len() != 4 || pid.len() != 4 {
        return None;
    }
    Some((
        u16::from_str_radix(vid, 16).ok()?,
        u16::from_str_radix(pid, 16).ok()?,
    ))
}

#[test]
fn inventory_keeps_only_usb_parents() {
    assert_eq!(
        usb_parent(r"USB\VID_03f0&PID_0094\example"),
        Some((0x03f0, 0x0094))
    );
    assert_eq!(usb_parent(r"USB\VID_03F0&PID_0094&MI_01\example"), None);
    assert_eq!(usb_parent(r"HID\VID_03F0&PID_0094\example"), None);
}

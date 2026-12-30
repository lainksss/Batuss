mod bluetooth;
pub mod events;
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

#[cfg(feature = "dev")]
#[allow(dead_code)] // One-shot scans are only exposed by the DEV entry point.
pub fn scan(dump: bool) -> std::result::Result<Inventory, Box<dyn std::error::Error>> {
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
    // SAFETY: this CLI owns the calling thread and balances successful initialization below.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let result = Targets::discover(dump).and_then(|mut t| t.read(dump));
    unsafe { RoUninitialize() };
    result
}

type ScanResult<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Default)]
pub(super) struct Retries(std::collections::HashMap<String, (u8, u8)>);
impl Retries {
    fn skip(&mut self, key: &str) -> bool {
        if let Some((_, remaining)) = self.0.get_mut(key)
            && *remaining > 0
        {
            *remaining -= 1;
            return true;
        }
        false
    }
    fn record(&mut self, key: String, level: &std::result::Result<Battery, String>) {
        if matches!(
            level,
            Err(_) | Ok(Battery::Unavailable | Battery::Invalid(_))
        ) {
            let (count, remaining) = self.0.entry(key).or_default();
            *count = (*count + 1).min(4);
            *remaining = (1 << (*count - 1)) - 1;
        } else {
            self.0.remove(&key);
        }
    }
}
#[test]
fn retry_isolated_by_interface() {
    let mut r = Retries::default();
    for _ in 0..2 {
        r.record("a".into(), &Ok(Battery::Unavailable));
    }
    assert!(!r.skip("b"));
    assert!(r.skip("a"));
    assert!(!r.skip("a"));
    r.record("a".into(), &Ok(Battery::Percent(0)));
    assert!(r.0.is_empty());
}
fn waiting(c: &Collection) -> bool {
    c.source == "Razer HID"
        && c.container.is_some()
        && (c.vid, c.pid) == (0x1532, 0x0565)
        && !matches!(c.battery, Ok(Battery::Percent(_)))
}
pub fn needs_retry(inv: &Inventory) -> bool {
    inv.groups.iter().any(|g| waiting(crate::best(g)))
}
pub struct Targets {
    headset_paths: std::collections::HashMap<Option<u128>, std::ffi::CString>,
    retries: Retries,
    windows: Inventory,
    links: bluetooth::Connections,
    api: HidApi,
    paths: Option<std::collections::HashSet<std::ffi::CString>>,
}
impl Targets {
    pub fn discover(dump: bool) -> ScanResult<Self> {
        let mut inventory = Inventory::default();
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
        Ok(Self {
            windows: inventory,
            headset_paths: Default::default(),
            links,
            api: HidApi::new()?,
            paths: None,
            retries: Retries::default(),
        })
    }
    // Retry only receivers that failed in this connection generation.
    pub fn retry_headsets(&self, inventory: &mut Inventory) {
        for group in &mut inventory.groups {
            if !waiting(crate::best(group)) {
                continue;
            }
            for c in group.iter_mut().filter(|c| waiting(c)) {
                if crate::config::paused(c.container) {
                    continue;
                }
                let Some(path) = self.headset_paths.get(&c.container) else {
                    continue;
                };
                if let Some(device) = self.api.device_list().find(|d| d.path() == path.as_c_str())
                    && let Some((_, level)) = crate::devices::check(&self.api, device)
                {
                    c.battery = level;
                }
            }
        }
    }
    pub fn read(&mut self, dump: bool) -> ScanResult<Inventory> {
        let mut inventory = self.windows.clone();
        xinput::scan(&mut inventory);
        self.links.scan(&mut inventory, dump, &mut self.retries);
        self.hid_scan(dump, &mut inventory)?;
        Ok(inventory)
    }
    fn hid_scan(&mut self, dump: bool, inventory: &mut Inventory) -> hidapi::HidResult<()> {
        let api = &self.api;
        let links = &self.links;
        let mut paths = self.paths.clone().unwrap_or_default();
        let mut pending = Vec::new();
        for device in api
            .device_list()
            .filter(|d| matches!(d.bus_type(), BusType::Usb | BusType::Bluetooth))
        {
            if (self.paths.is_some() && !paths.contains(device.path()))
                || self.retries.skip(&device.path().to_string_lossy())
            {
                continue;
            }
            let (container, battery) = match properties(&device.path().to_string_lossy()) {
                Ok((id, result)) => (id, result.map_err(|e| format!("{:?}", e.code()))),
                Err(error) => (None, Err(format!("metadata {:?}", error.code()))),
            };
            if crate::config::paused(container) {
                continue;
            }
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
            let (source, battery) = if inventory.has_reading(container)
                || matches!(battery, Ok(Battery::Percent(_)))
            {
                ("Windows", battery)
            } else if let Ok(Some(value)) = standard_hid::read(&device.path().to_string_lossy()) {
                ("HID Battery Strength", Ok(value))
            } else {
                fallback.push((device, container, battery));
                continue;
            };
            if source != "Windows" || matches!(battery, Ok(Battery::Percent(_))) {
                paths.insert(device.path().to_owned());
            }
            add_hid(inventory, device, container, source, battery, None);
        }
        let mut receivers = crate::devices::logitech::Receivers::default();
        for (device, container, battery) in fallback {
            if !inventory.has_reading(container) && receivers.register(api, device, container) {
                paths.insert(device.path().to_owned());
            }
            let (source, battery) = if inventory.has_reading(container) {
                ("Windows", battery)
            } else {
                crate::devices::check(api, device).unwrap_or(("Windows", battery))
            };
            if source == "Razer HID" && device.product_id() == 0x0565 {
                self.headset_paths
                    .insert(container, device.path().to_owned());
                paths.insert(device.path().to_owned());
            } else if source != "Windows" {
                self.retries
                    .record(device.path().to_string_lossy().into_owned(), &battery);
                paths.insert(device.path().to_owned());
            }
            add_hid(inventory, device, container, source, battery, None);
        }
        self.paths = Some(paths);
        receivers.scan(inventory);
        Ok(())
    }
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
#[test]
fn retry_stops_when_headset_returns() {
    let mut inv = Inventory::default();
    let mut c = Collection::endpoint(
        "Receiver".into(),
        Some(25),
        "Razer HID",
        Err("Timeout".into()),
    );
    c.vid = 0x1532;
    c.pid = 0x0565;
    inv.add(c);
    assert!(needs_retry(&inv));
    inv.groups[0][0].battery = Ok(Battery::Percent(0));
    assert!(!needs_retry(&inv));
    inv.groups[0][0].battery = Ok(Battery::Unavailable);
    inv.groups[0][0].pid = 0x0094;
    assert!(!needs_retry(&inv));
}

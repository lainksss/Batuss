use super::{metadata, wait};
use crate::inventory::{Collection, Inventory};
use batuss::Battery;
use std::collections::HashSet;
use windows::{
    Devices::{
        Bluetooth::{
            BluetoothCacheMode, BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice,
            GenericAttributeProfile::{
                GattCharacteristicUuids, GattCommunicationStatus, GattServiceUuids,
            },
        },
        Enumeration::{DeviceInformation, DeviceInformationKind},
    },
    Storage::Streams::DataReader,
    core::{HSTRING, Result},
};
use windows::{Foundation::IPropertyValue, core::Interface};
use windows_collections::IIterable;

fn read(id: &HSTRING) -> Result<Battery> {
    let device = wait(BluetoothLEDevice::FromIdAsync(id)?)?;
    if device.ConnectionStatus()? != BluetoothConnectionStatus::Connected {
        return Ok(Battery::Unavailable);
    }
    let result = wait(device.GetGattServicesForUuidAsync(GattServiceUuids::Battery()?)?)?;
    if result.Status()? != GattCommunicationStatus::Success {
        return Ok(Battery::Unavailable);
    }
    let services = result.Services()?;
    // Multiple batteries require component identities. Never pick an arbitrary earbud.
    if services.Size()? != 1 {
        return Ok(Battery::Unavailable);
    }
    let service = services.GetAt(0)?;
    let result =
        wait(service.GetCharacteristicsForUuidAsync(GattCharacteristicUuids::BatteryLevel()?)?)?;
    if result.Status()? != GattCommunicationStatus::Success {
        return Ok(Battery::Unavailable);
    }
    let values = result.Characteristics()?;
    if values.Size()? != 1 {
        return Ok(Battery::Unavailable);
    }
    let reply = wait(
        values
            .GetAt(0)?
            .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)?,
    )?;
    if reply.Status()? != GattCommunicationStatus::Success
        || device.ConnectionStatus()? != BluetoothConnectionStatus::Connected
    {
        return Ok(Battery::Unavailable);
    }
    let data = reply.Value()?;
    if data.Length()? != 1 {
        return Ok(Battery::Unavailable);
    }
    Ok(Battery::from(Some(
        DataReader::FromBuffer(&data)?.ReadByte()?,
    )))
}

const AEP_ID: &str = "System.Devices.Aep.ContainerId";
const CONNECTED: &str = "System.Devices.Aep.IsConnected";

#[derive(Default)]
pub(super) struct Connections {
    paired: HashSet<u128>,
    active: HashSet<u128>,
    endpoints: Vec<(DeviceInformation, Option<u128>, bool)>,
}

impl Connections {
    pub fn discover() -> Self {
        let mut state = Self::default();
        for (is_le, query) in [
            (
                false,
                BluetoothDevice::GetDeviceSelectorFromPairingState(true),
            ),
            (
                true,
                BluetoothLEDevice::GetDeviceSelectorFromPairingState(true),
            ),
        ] {
            if let Err(e) = query.and_then(|selector| state.collect(&selector, is_le)) {
                eprintln!("Bluetooth enumeration: {:?}", e.code());
            }
        }
        state
    }

    fn collect(&mut self, selector: &HSTRING, is_le: bool) -> Result<()> {
        let keys: IIterable<HSTRING> = vec![
            AEP_ID.into(),
            CONNECTED.into(),
            super::CONTAINER.into(),
            super::BATTERY.into(),
            super::PNP_LEVEL.into(),
        ]
        .into();
        let devices = wait(
            DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
                selector,
                &keys,
                DeviceInformationKind::AssociationEndpoint,
            )?,
        )?;
        for info in devices {
            let Ok(properties) = info.Properties() else {
                continue;
            };
            let property = |key: &str| {
                properties
                    .Lookup(&HSTRING::from(key))?
                    .cast::<IPropertyValue>()
            };
            let id = property(AEP_ID)
                .and_then(|v| v.GetGuid())
                .ok()
                .map(|g| g.to_u128())
                .filter(|v| *v != 0);
            let connected = property(CONNECTED)
                .and_then(|v| v.GetBoolean())
                .unwrap_or(false);
            if let Some(id) = id {
                self.paired.insert(id);
                if connected {
                    self.active.insert(id);
                }
            }
            if connected {
                self.endpoints.push((info, id, is_le));
            }
        }
        Ok(())
    }

    pub fn allows(&self, id: Option<u128>, bluetooth: bool) -> bool {
        match id {
            Some(id) if bluetooth || self.paired.contains(&id) => self.active.contains(&id),
            _ => !bluetooth,
        }
    }

    pub fn scan(&self, inventory: &mut Inventory, dump: bool, retries: &mut super::Retries) {
        for (info, container, is_le) in &self.endpoints {
            let container = *container;
            let Ok(id) = info.Id() else { continue };
            let (_, level) = metadata(info).unwrap_or((None, Ok(Battery::Unavailable)));
            if crate::config::paused(container) || inventory.has_reading(container) {
                continue;
            }
            let (source, reading) = if let Ok(Battery::Percent(n)) = level {
                ("Windows", Ok(Battery::Percent(n)))
            } else if dump {
                ("Bluetooth", level.map_err(|e| format!("{:?}", e.code())))
            } else if *is_le {
                let key = id.to_string();
                if retries.skip(&key) {
                    continue;
                }
                let level = read(&id).map_err(|e| format!("{:?}", e.code()));
                retries.record(key, &level);
                ("Bluetooth GATT", level)
            } else {
                continue;
            };
            inventory.add(Collection::endpoint(
                info.Name().unwrap_or_default().to_string(),
                container,
                source,
                reading,
            ));
        }
    }
}

#[test]
fn pairing_is_not_a_connection() {
    let mut links = Connections::default();
    links.paired.extend([10, 11]);
    links.active.insert(11);
    assert!(!links.allows(Some(10), false));
    assert!(!links.allows(Some(10), true));
    assert!(links.allows(Some(11), true));
    assert!(!links.allows(None, true));
    assert!(links.allows(Some(12), false));
}

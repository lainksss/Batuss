use super::{keys, metadata, wait};
use crate::inventory::{Collection, Inventory};
use batuss::Battery;
use windows::{
    Devices::{
        Bluetooth::{
            BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice,
            GenericAttributeProfile::{
                GattCharacteristicUuids, GattCommunicationStatus, GattServiceUuids,
            },
        },
        Enumeration::{DeviceInformation, DeviceInformationKind},
    },
    Storage::Streams::DataReader,
    core::{HSTRING, Result},
};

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

pub(super) fn scan(inventory: &mut Inventory) -> Result<()> {
    let selector = BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(
        BluetoothConnectionStatus::Connected,
    )?;
    let devices = wait(
        DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
            &selector,
            &keys(),
            DeviceInformationKind::AssociationEndpoint,
        )?,
    )?;
    for info in devices {
        let Ok(id) = info.Id() else { continue };
        let Ok(pairing) = info.Pairing() else {
            continue;
        };
        if !pairing.IsPaired().unwrap_or(false) {
            continue;
        }
        let (container, level) = metadata(&info).unwrap_or((None, Ok(Battery::Unavailable)));
        if inventory.has_reading(container) {
            continue;
        }
        let (source, reading) = if let Ok(Battery::Percent(n)) = level {
            ("Windows", Ok(Battery::Percent(n)))
        } else {
            (
                "Bluetooth GATT",
                read(&id).map_err(|e| format!("{:?}", e.code())),
            )
        };
        inventory.add(Collection::endpoint(
            info.Name().unwrap_or_default().to_string(),
            container,
            source,
            reading,
        ));
    }
    Ok(())
}

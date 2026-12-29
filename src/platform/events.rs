use crate::app::Event;
use std::{
    ffi::c_void,
    sync::{OnceLock, mpsc::Sender},
};
use windows::{
    Devices::{
        Bluetooth::{BluetoothDevice, BluetoothLEDevice},
        Enumeration::*,
    },
    Foundation::TypedEventHandler,
    Win32::{Foundation::HANDLE, System::Power::*, UI::WindowsAndMessaging::*},
    core::{HSTRING, Result},
};

static POWER: OnceLock<Sender<Event>> = OnceLock::new();
unsafe extern "system" fn power(_: *const c_void, kind: u32, _: *const c_void) -> u32 {
    if let Some(tx) = POWER.get() {
        match kind {
            PBT_APMSUSPEND => {
                let _ = tx.send(Event::Sleep);
            }
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {
                let _ = tx.send(Event::Resume);
            }
            _ => {}
        }
    }
    0
}

pub struct Listeners(Vec<DeviceWatcher>, HPOWERNOTIFY);
impl Drop for Listeners {
    fn drop(&mut self) {
        for w in &self.0 {
            let _ = w.Stop();
        }
        // SAFETY: this registration belongs to the single DEV session.
        unsafe {
            let _ = PowerUnregisterSuspendResumeNotification(self.1);
        }
    }
}

pub fn listen(tx: Sender<Event>) -> Result<Listeners> {
    POWER.set(tx.clone()).expect("one watch session");
    let mut params = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
        Callback: Some(power),
        ..Default::default()
    };
    let mut handle = std::ptr::null_mut();
    // SAFETY: Windows copies the callback parameters. The callback uses static storage.
    unsafe {
        PowerRegisterSuspendResumeNotification(
            DEVICE_NOTIFY_CALLBACK,
            HANDLE(std::ptr::from_mut(&mut params).cast()),
            &mut handle,
        )
        .ok()?;
    }
    let mut all = Listeners(vec![], HPOWERNOTIFY(handle as isize));
    use DeviceInformationKind as K;
    for (kind, selector) in [
        (
            K::DeviceInterface,
            HSTRING::from(
                "System.Devices.InterfaceClassGuid:=\"{4D1E55B2-F16F-11CF-88CB-001111000030}\"",
            ),
        ),
        (K::Device,"System.Devices.Present:=System.StructuredQueryType.Boolean#True AND System.Devices.BatteryLife:<>[]".into()),
        (
            K::DeviceContainer,
            "System.Devices.Connected:=System.StructuredQueryType.Boolean#True".into(),
        ),
        (
            K::AssociationEndpoint,
            BluetoothDevice::GetDeviceSelectorFromPairingState(true)?,
        ),
        (
            K::AssociationEndpoint,
            BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)?,
        ),
    ] {
        let keys: windows_collections::IIterable<HSTRING> = vec![
            super::BATTERY.into(),
            super::PNP_LEVEL.into(),
            "System.Devices.Aep.IsConnected".into(),
        ]
        .into();
        let w = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
            &selector, &keys, kind,
        )?;
        let a = tx.clone();
        w.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(
            move |sender, _| {
                if sender.ok()?.Status()? == DeviceWatcherStatus::EnumerationCompleted {
                    let _ = a.send(Event::Change);
                }
                Ok(())
            },
        ))?;
        let r = tx.clone();
        w.Removed(
            &TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, _| {
                let _ = r.send(Event::Change);
                Ok(())
            }),
        )?;
        let u = tx.clone();
        w.Updated(
            &TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, update| {
                let p = update.ok()?.Properties()?;
                if [
                    super::BATTERY,
                    super::PNP_LEVEL,
                    "System.Devices.Aep.IsConnected",
                ]
                .iter()
                .any(|key| p.HasKey(&HSTRING::from(*key)).unwrap_or(false))
                {
                    let _ = u.send(Event::Change);
                }
                Ok(())
            }),
        )?;
        let c = tx.clone();
        w.EnumerationCompleted(&TypedEventHandler::new(move |_, _| {
            let _ = c.send(Event::Change);
            Ok(())
        }))?;
        w.Start()?;
        all.0.push(w);
    }
    Ok(all)
}

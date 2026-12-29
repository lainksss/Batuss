# Batuss

Windows 11 peripheral battery monitor, early hardware qualification build.
The current deliverable is a one-shot DEV console. The default build contains
the battery model only. No tray application, installer or startup entry yet.

## Build and run

Tested with Rust 1.101.0 stable (x86_64-pc-windows-msvc), Visual Studio
2022 Build Tools (MSVC v143 x64) and Windows 11 SDK 10.0.26100.
Run in PowerShell from the repository root. If Cargo is missing from PATH
after installation, open a fresh terminal.

~~~powershell
cargo run --locked --features dev
cargo run --locked --features dev -- --list
cargo run --locked --features dev -- --dump
cargo run --locked --features dev -- --verbose
cargo run --locked --features dev,simulator
cargo build --locked --release --features dev
.\target\release\Batuss-Dev.exe
~~~

One scan combines Windows device and container battery properties, XInput
controller levels, the Battery Service on paired, connected Bluetooth LE
devices and HID Battery Strength and [RelativeStateOfCharge](https://www.usb.org/sites/default/files/documents/pdcv10.pdf#page=29) feature reports. Native steps are preserved.

- `--list` (default) checks batteries. `--verbose` also shows HID interfaces and errors.
- `--dump` inventories present USB parents, HID report sizes, connected paired
  Bluetooth endpoints and Windows readings. It skips vendor commands and GATT
  reads. A USB receiver in this view does not prove a wireless link.
- The simulator uses synthetic inputs and skips hardware access.

USB receiver queries can wake devices. Batuss checks Windows and standard HID
readings before trying recognized vendor protocols. Tested locally with Razer
BlackShark V2 HyperSpeed, Orochi V2 and NK 373B:1216.

### Experimental protocols

- Logitech HID++ 2.0 on selected USB Unifying, Bolt, Nano and Lightspeed
  receivers. Each responding slot has its own row. Only battery features
  0x1004 and 0x1000 are queried. Voltage-only devices are skipped.
- HyperX Cloud III, Cloud II Core, Cloud III S, Stinger 3 and original
  Pulsefire Haste Wireless variants with matching USB IDs and report sizes.
- Logitech G325. The decoder tests use the published [G325 readings](https://github.com/Sapd/HeadsetControl/issues/581) to distinguish the displayed percentage from the internal byte.
- [CompX](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/kysona.cpp) status and battery queries on selected ATK/VXE, Attack Shark, Corsair Sabre, Pulsar, Redragon, CHERRY XTRFY and Hitscan receivers. A positive link reply is required.
- Selected [Razer](https://github.com/openrazer/openrazer/blob/master/driver/razermouse_driver.c) mouse receivers using transaction 0x1F, [SteelSeries](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/steelseries.cpp) Aerox, Prime and Arctis, Cooler Master MM712/MM731, MSI GM31 and Versa 300 Elite, ROCCAT Kone Pro Air and Syn Max Air.
- [ASUS ROG](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/rog.cpp) mice and keyboards, [Evision](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/atk_keyboard.cpp) keyboards, CHERRY, MCHOSE GLW and [MAONO PD200W](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/maono.cpp).
- Passive [DualShock 4 and DualSense](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-playstation.c) and [Switch Pro](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-nintendo.c) readings. Reduced Bluetooth reports may lack battery data. Batuss never switches the controller into another input mode.

- [Razer keyboards](https://github.com/openrazer/openrazer/blob/master/driver/razerkbd_driver.h) including selected BlackWidow, DeathStalker and Joro receivers share the mouse battery query with model-specific transaction IDs.
- [AULA F75/F87 Pro/F99 and related receivers](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/aula.cpp), RK-S98/M75, AJAZZ AK992, [NuPhy WH80](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/nuphy.cpp), additional [CHERRY](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/cherry.cpp) keyboards and ROG Strix Scope II 96.
- [JBL Quantum](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/jbl.cpp) HID v1, [Logitech G735](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/logitech_g735.cpp) and [Sony PULSE 3D, Gold, Platinum and INZONE H5/H7/H9 in PS mode](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/sony_pulse3d.cpp). Sony requires the receiver to return a current input report on demand.
- [ROG Pelta and Delta II](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/rog.cpp), Razer Barracuda X Chroma, AULA A7 Pro, XIBERIA K03S and [MCHOSE V9 Pro 2](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/mchose_headset.cpp).

These additions have offline tests, mainly synthetic. Only the devices explicitly
listed as tested locally above have been checked with Batuss on this PC.
See the [USB matching rules](src/devices/reports/catalog.rs) and [packet decoders](src/devices/reports/packets.rs).
The catalog is compiled into the DEV executable. No online lookup is performed.

Protocol references include BatteryHub
[Logitech](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/logitech.cpp)
and [HyperX](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/hyperx.cpp)
and the [Solaar receiver IDs](https://github.com/pwr-Solaar/Solaar/blob/master/lib/logitech_receiver/base_usb.py).

## Checks

~~~powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
cargo test --locked --features dev
cargo test --locked --all-features
~~~

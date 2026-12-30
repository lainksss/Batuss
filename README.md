# Batuss

Windows 11 peripheral battery monitor, early hardware qualification build.
The stable Windows app runs in the notification area. See [Windows distribution](docs/distribution.md) for installation, startup and updates. The DEV executable adds console diagnostics and keeps separate settings.

**AI-assisted development.** Batuss is built with help from OpenAI Codex for
protocol research, Rust implementation, automated tests and documentation.
Battery readings run locally and require no AI service.

[Technical documentation](docs/README.md)

## Run Batuss in development

### Start the Windows panel

Open PowerShell in the repository root (the folder containing `Cargo.toml`).
With the prerequisites below installed, run this single command.

~~~powershell
cargo run --locked --features dev -- --tray
~~~

Cargo builds and starts `Batuss-Dev.exe` in debug mode. The `dev` feature
enables the executable. The standalone `--` passes the remaining arguments
to Batuss. Without `--tray` or `--watch`, Batuss scans once and exits.

Look for the Batuss icon near the clock or in the hidden icons menu.
The open panel has its own Windows taskbar button. Clicking another app leaves
it open. Use the taskbar button or Alt+Tab to return. Drag the title to move it.
Select a device and choose **Show percentage
in system tray** for each battery you want. Windows can place new icons in
the overflow menu. Drag them from there to the taskbar to keep them visible.
Choose **Display → Icon + percentage** to overlay a bold number on the device
symbol or imported icon in a single transparent tray slot. Numeric icons omit
the percent sign. Hover for the name and full reading. Qualitative levels
keep their original labels in the tooltip. Right-click a device icon and
choose **Remove from taskbar** to unpin only that device. Its panel visibility
is independent. If the last icon disappears, Batuss restores its main icon.

### Stop Batuss

- Tray mode: right-click a Batuss icon and select **Quit**, or open Settings
  and choose **… → Quit**. Alt+F4 exits from the open panel. Click **×** or press Escape
  to hide it and keep monitoring active. Click a tray icon to reopen it.
- Console monitoring (`--watch`): press Ctrl+C in its terminal.
- To stop a hidden DEV tray instance from another PowerShell window, run
  the matching executable from the repository root before rebuilding.

~~~powershell
.\target\release\Batuss-Dev.exe --quit
~~~

For a debug build use `.\target\debug\Batuss-Dev.exe --quit`.
Launching tray mode again opens the running instance's settings.

### Prerequisites

- Windows 11 x64 and the stable Rust MSVC toolchain with Cargo
  (tested with Rust 1.101.0, `x86_64-pc-windows-msvc`).
- Visual Studio 2022 Build Tools with **Desktop development with C++**,
  MSVC v143 x64 and the Windows 11 SDK (tested with 10.0.26100).
- The build uses the SDK resource compiler for the embedded icons. If
  discovery fails, set `$env:RC` to the full path of `rc.exe` in PowerShell.

If PowerShell cannot find Cargo after installation, open a new terminal
and check `cargo --version` and `rustc -Vv`.

### Console and simulator

Choose one command per run. Use Ctrl+C to stop continuous console monitoring.

| Purpose | PowerShell command |
| --- | --- |
| Read batteries once | `cargo run --locked --features dev -- --list` |
| Monitor continuously in the console | `cargo run --locked --features dev -- --watch` |
| Inspect connected devices | `cargo run --locked --features dev -- --dump` |
| Show HID interfaces and errors | `cargo run --locked --features dev -- --verbose` |
| Run a synthetic scan without hardware | `cargo run --locked --features dev,simulator` |

The simulator supports one-shot scans only. Use the `dev` feature alone
for the tray and continuous monitoring.

### Build and launch an optimized DEV executable

~~~powershell
cargo build --locked --release --features dev
.\target\release\Batuss-Dev.exe --tray
~~~

Use `--watch` instead of `--tray` to run the same binary in the console.

## Battery discovery

One scan combines Windows device and container battery properties, XInput
controller levels, the Battery Service on paired, connected Bluetooth LE
devices and HID Battery Strength and [RelativeStateOfCharge](https://www.usb.org/sites/default/files/documents/pdcv10.pdf#page=29) feature reports. Native steps are preserved.

- `--list` (default) checks batteries. `--verbose` also shows HID interfaces and errors.
- `--dump` inventories present USB parents, HID report sizes, connected paired
  Bluetooth endpoints and Windows readings. It skips vendor commands and GATT
  reads. A USB receiver in this view does not prove a wireless link.
- The simulator uses synthetic inputs and skips hardware access.

### Windows tray (DEV)

Click a tray icon to toggle
the panel. Right-click for refresh, settings or quit. Select a row to rename,
reorder, show, hide or pin it. Use Settings → General for the language, theme
and main icon. Arrow keys, Tab, Enter and Escape work in the panel.

DEV stores preferences in `%APPDATA%\Batuss-Dev\config.json`. Devices without
a Windows container ID have session-only preferences. Imported PNG/ICO files
are limited to 4 MiB and 2048 × 2048 pixels and stored as 64 × 64 PNGs.
The [original logo](assets/Batuss.png) is embedded as [multi-size ICO resources](assets/Batuss.rc). The tray selects a contrasting variant for the Windows taskbar theme.

### Battery notifications (DEV)

In tray mode, open **Settings → … → Notifications** and enable notifications.
The default thresholds are 20% and 5%. Alerts, sound and reminders start off.
Select a device row and open **Notifications** to override the defaults.
Use **Notifications → Alert sound** to preview and adjust the volume.
See [Battery alerts](docs/alerts.md) for native levels, reset rules and limitations.

### Continuous monitoring (DEV)

Run `Batuss-Dev.exe --watch` and press Ctrl+C to stop. The console logs
snapshots. After an invalidation, previous lines are historical only.
Windows device, battery and power notifications trigger rediscovery after
650 ms of quiet. Suspend pauses scheduling. Resume forces rediscovery.
One worker serializes reads. Results from older connections and batches
taking over 15 seconds are discarded. An outstanding native call may still
need to return before the worker can take another job.

Every five minutes the worker checks cached HID targets, connected BLE
endpoints and XInput slots without repeating global USB or Bluetooth discovery.
Windows property readings rely on change notifications. Repeated vendor HID
and GATT failures extend retry intervals up to 40 minutes. A BlackShark V2
HyperSpeed receiver with no valid reading gets a targeted retry after 15 seconds,
then 30 seconds, then once a minute until the headset responds. A receiver can
stay present after its wireless device disconnects, so detection may wait
for the next query. The simulator only supports one-shot scans.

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

## Credits and protocol references

Thanks to the maintainers and contributors of these projects. Their work helped
us identify USB vendor and product IDs (VID/PID), select HID interfaces and
understand how different receivers report battery levels and connection state.

| Project | Brands and devices | What we used as a reference |
| --- | --- | --- |
| [krisgfx9/Wireless-Device-Battery-Monitor (BatteryHub)](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor) | Logitech, Razer, HyperX, SteelSeries, ASUS ROG, JBL, Sony, MAONO and other families listed above | [Per-family drivers](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/tree/main/src/drivers), device IDs, interface selection, request formats and reply fields. Examples include [Logitech](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/logitech.cpp) and [HyperX](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/blob/main/src/drivers/hyperx.cpp). |
| [ahizechi/Battery](https://github.com/ahizechi/Battery) | ATK / NK mice | [ATK BitMouse driver](https://github.com/ahizechi/Battery/blob/main/src/drivers/atk_bitmouse.cpp) for the battery exchange used by the [NK receiver](src/devices/nk.rs) (`373B:1216`). |
| [openrazer/openrazer](https://github.com/openrazer/openrazer) | Razer mice and keyboards | [Mouse battery queries](https://github.com/openrazer/openrazer/blob/master/driver/razermouse_driver.c), transaction IDs and [keyboard product IDs](https://github.com/openrazer/openrazer/blob/master/driver/razerkbd_driver.h). |
| [pwr-Solaar/Solaar](https://github.com/pwr-Solaar/Solaar) | Logitech HID++ receivers | [USB receiver IDs](https://github.com/pwr-Solaar/Solaar/blob/master/lib/logitech_receiver/base_usb.py) for [receiver detection](src/devices/logitech.rs). |
| [Sapd/HeadsetControl](https://github.com/Sapd/HeadsetControl) | Logitech G325 | [Reports in issue #581](https://github.com/Sapd/HeadsetControl/issues/581) used to identify the displayed percentage and test the decoder. |
| [torvalds/linux](https://github.com/torvalds/linux) | Sony DualShock 4, DualSense and Nintendo Switch Pro | Battery fields in the [PlayStation](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-playstation.c) and [Nintendo](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-nintendo.c) HID input reports. |

Batuss groups devices by protocol because several brands can share a receiver
design and a single brand can use several protocols. The [dispatcher](src/devices/mod.rs)
routes each interface to a dedicated driver or the [shared report handlers](src/devices/reports/mod.rs).
The projects above are development references. Batuss declares its Rust dependencies
in [Cargo.toml](Cargo.toml).

## Checks

~~~powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
cargo test --locked --features dev
cargo test --locked --all-features
~~~

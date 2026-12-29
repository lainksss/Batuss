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
cargo run --locked --features dev -- --verbose
cargo run --locked --features dev,simulator
cargo build --locked --release --features dev
.\target\release\Batuss-Dev.exe
~~~

One scan combines Windows device and container battery properties, XInput
controller levels, the Battery Service on paired, connected Bluetooth LE
devices and HID Battery Strength feature reports. Native steps are preserved.
USB receiver commands are restricted to recognized control interfaces
(Razer BlackShark V2 HyperSpeed and NK 373B:1216) and run as a fallback.
Those commands allow 650 ms for a reply after writing and may wake the device.

Coverage depends on what the hardware exposes and what Windows allows.
Proprietary receivers without a standard reading need a compatible protocol.
Use --verbose for HID interfaces without a reading.
The simulator uses synthetic inputs and skips hardware access.

## Checks

~~~powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
cargo test --locked --features dev
cargo test --locked --all-features
~~~

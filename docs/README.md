# Batuss technical documentation

Batuss monitors peripheral batteries on Windows 11. The DEV executable provides a system tray panel and command-line diagnostics. Battery readings and preferences stay on your computer.

From the repository root, open PowerShell and run the panel.

~~~powershell
cargo run --locked --features dev -- --tray
~~~

| Task | Guide |
| --- | --- |
| Build, run or stop Batuss | [Development](development.md) |
| Trace a reading from Windows to the panel | [Architecture and data flow](architecture.md) |
| Understand refresh intervals, sleep and reconnection | [Monitoring](monitoring.md) |
| Identify a HID interface or add a device | [Protocols and drivers](protocols.md) |
| Change the panel, tray icons or translations | [Windows interface](interface.md) |
| Configure thresholds and reminders | [Battery alerts](alerts.md) |
| Inspect or recover preferences | [Configuration](configuration.md) |
| Reproduce a problem or measure idle resource use | [Diagnostics, testing and performance](validation.md) |

## Interpreting readings

- A USB receiver can remain visible while its wireless peripheral is off.
- Batuss preserves the precision reported by the device. An unavailable reading never counts as 0%.
- A catalog match may still need testing on physical hardware. The [project README](../README.md) lists experimental protocols and driver references.

These guides cover the current DEV build. A stable distribution and an installer are still pending.

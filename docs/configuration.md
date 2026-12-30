# Configuration and persistence

[Contents](README.md) · [Windows interface](interface.md)

[config.rs](../src/config.rs) loads DEV preferences from `%APPDATA%\Batuss-Dev\config.json`. Debug and release builds of the DEV executable share this file. Stable uses `%APPDATA%\Batuss\config.json`. Imported icons live in the `icons` subdirectory.

## Inspect preferences

These read-only PowerShell commands display general settings and device preferences.

~~~powershell
$root = Join-Path $env:APPDATA 'Batuss-Dev'
$config = Get-Content -Raw (Join-Path $root 'config.json') | ConvertFrom-Json
$config | Select-Object version, language, theme, hide_main, window_position
$config.devices | Select-Object product, alias, kind, mode, hidden, pin
~~~

## Schema version 1

| Global field | Value |
| --- | --- |
| `version` | Schema version, currently 1. |
| `language` | 0 system, 1 French, 2 English. |
| `theme` | 0 system, 1 light, 2 dark. |
| `notifications` | Master switch for tray alerts. Defaults to false. |
| `updates` | Automatic checks, last attempt in Unix seconds and ignored version. See [distribution](distribution.md). |
| `defaults` | Shared [alert rules](alerts.md) for devices without overrides. |
| `hide_main` | Hides the main icon while another tray icon remains available. |
| `window_position` | Top-left coordinates `[x, y]` or `null`. Negative values are valid for monitors to the left of or above the primary display. |
| `devices` | Known devices in panel order. |

| Device field | Value |
| --- | --- |
| `id` | Windows container ID in hexadecimal. Devices without a container have session-only preferences. |
| `product`, `alias` | Detected name and local name. An empty alias restores the detected name. |
| `kind` | 0 auto, 1 mouse, 2 keyboard, 3 headset, 4 controller, 5 generic device. |
| `mode` | 0 icon, 1 number, 2 gauge, 3 colored icon, 4 icon with percentage overlay. |
| `hidden`, `pin` | Independent controls for hiding a row in the panel and pinning a tray icon. |
| `alerts` | Optional per-device copy of the alert rules. A null value inherits the global settings. |
| `alert_state.handled` | Low and critical threshold flags. Reading values and reminder deadlines stay in memory. |
| `icon` | 0 for the built-in symbol, otherwise the identifier of a local PNG file. |

For a persistent device with `hidden = true` and `pin = false` and no active alert rules, the filter pauses dedicated HID and GATT reads. Shared discovery continues. The saved file excludes readings and temporary devices.

## Saving and recovery

Batuss writes `config.tmp` before renaming it to `config.json`. Missing fields use Serde defaults. If the file is unreadable, malformed, incompatible or contains unsupported option indices, Batuss locks saving to preserve the original.

If errors persist, quit Batuss, back up the entire directory and check the JSON against the tables above. To restore defaults, rename the existing file before restarting. Keep the icons with the JSON backup.

The importer accepts PNG and ICO files up to 4 MiB and 2048 × 2048 pixels. The local copy measures 64 × 64 pixels. If decoding or saving the new image fails, the previous selection remains active.

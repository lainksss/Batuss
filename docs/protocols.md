# Protocols and drivers

[Contents](README.md) · [Architecture](architecture.md) · [Testing](validation.md)

## Trace a reading to its source

Start with `--verbose` to identify the selected source. [platform/mod.rs](../src/platform/mod.rs) combines Windows properties and specialized readers. A reading already available for the same container can avoid a vendor-specific HID query.

| Source | Entry point and behavior |
| --- | --- |
| Windows | [metadata and windows_levels](../src/platform/mod.rs) read device and container battery properties. |
| Bluetooth | [Connections](../src/platform/bluetooth.rs) distinguishes pairing from an active connection. An uncached BLE GATT read requires one Battery service, one Battery Level characteristic and one byte. Ambiguous results are skipped. |
| XInput | [xinput.rs](../src/platform/xinput.rs) checks four slots. Controllers may report qualitative levels. Batuss classifies the wired battery type as **No battery**. |
| Standard HID | [standard_hid.rs](../src/platform/standard_hid.rs) looks for the `RelativeStateOfCharge` and `Battery Strength` feature fields in that order. A range of 0–100 yields a percentage. Other valid ranges retain their native steps. |
| Vendor HID | [devices/mod.rs](../src/devices/mod.rs) selects readers compatible with the interface. [feature.rs](../src/platform/feature.rs) provides access to Windows HID capabilities and reports. |

## Where to change a protocol

| Family | Implementation |
| --- | --- |
| Razer | [BlackShark](../src/devices/razer.rs) validates the response and checksum. [Mice and keyboards](../src/devices/razer_mouse.rs) share a different format with model-specific transaction IDs. |
| ATK / NK | [nk.rs](../src/devices/nk.rs) handles receiver `373B:1216` on usage page `FF05`, usage 1. Other models use the shared catalog. |
| Logitech | [logitech.rs](../src/devices/logitech.rs) handles HID++ slots separately. The G735 uses [headsets.rs](../src/devices/headsets.rs) and the G325 uses the catalog. |
| Headsets | [headsets.rs](../src/devices/headsets.rs) covers JBL Quantum and Sony families. [hyperx.rs](../src/devices/hyperx.rs) handles HyperX variants. |
| HID controllers | [gamepad.rs](../src/devices/gamepad.rs) reads available Sony and Nintendo controller reports. |
| Shared protocols | [catalog.rs](../src/devices/reports/catalog.rs) maps interfaces to queries for CompX, SteelSeries, ASUS ROG and several keyboard families. [packets.rs](../src/devices/reports/packets.rs) builds requests and decodes replies. |

## Add a 2.4 GHz model

1. Run `cargo run --locked --features dev -- --dump` with the receiver connected, then disconnected. Record the VID, PID, interface number, usage page, usage and input, output and feature report lengths.
2. Compare the results with [catalog::lookup](../src/devices/reports/catalog.rs) and the [driver references](../README.md#credits-and-protocol-references). A shared VID alone cannot establish command compatibility.
3. For an existing protocol, add the narrowest matching rule and check the lengths accepted by `Query::accepts`. For a new protocol, keep request construction, decoding and hardware access separate.
4. [reports::check](../src/devices/reports/mod.rs) checks capabilities before the exchange. CompX also requests link status before querying the battery. USB presence alone cannot confirm a wireless connection.
5. Test a valid reply, a neighboring interface, a truncated packet, an unrelated reply and a missing battery. Include 0 and 100 when the protocol reports percentages.
6. On hardware, compare readings with the vendor software. Check power off, wake and unplug behavior. Record the exact model and connection type in the pull request.

The catalog is compiled into Batuss. Rebuild and restart the relevant executable after editing it.

# Architecture and data flow

[Contents](README.md) · [Monitoring](monitoring.md) · [Protocols](protocols.md)

## From a Windows event to a battery reading

~~~mermaid
flowchart TD
    E["Windows events and deadlines"] --> A["app.rs · coordinator"]
    A --> W["Read worker"]
    W --> T["Targets · discovery or targeted read"]
    T --> S["Windows, XInput, Bluetooth and HID"]
    S --> I["Inventory · grouped collections"]
    I --> B["best · select one result per group"]
    B --> C["Console"]
    B --> P["Config and Win32 interface"]
~~~

A one-shot scan calls [platform::scan](../src/platform/mod.rs) directly. Continuous modes use [app::session](../src/app.rs). Both paths share the device readers and selection logic.

## Core types

| Type | Responsibility |
| --- | --- |
| [Battery](../src/lib.rs) | Represents a percentage, qualitative level, native scale, confirmed absence of a battery, invalid data or an unavailable reading. |
| [Collection](../src/inventory.rs) | Describes one source, its product name, optional Windows container, HID properties and reading or error. |
| [Inventory](../src/inventory.rs) | Groups collections that share a nonzero Windows container ID. |
| [Targets](../src/platform/mod.rs) | Holds Windows sources, Bluetooth connections, relevant HID paths and retry state for the current connection generation. |
| [Config and Device](../src/config.rs) | Associate current results with local names, ordering and display preferences. |
| [Bridge](../src/ui/mod.rs) | Delivers inventories to the UI thread through a channel and a Win32 message. |

## Why several interfaces can produce one row

A mouse may expose several HID collections. [Inventory::add](../src/inventory.rs) groups them by Windows container. Two units of the same model can share a VID/PID pair. Collections without a container stay separate.

[best](../src/inventory.rs) prefers a valid percentage, followed by a qualitative level, native scale or confirmed absence of a battery. USB and Bluetooth inventory placeholders have the lowest priority. The panel filters out groups whose selected source is Windows and lacks a percentage.

In the simulator, two interfaces on the same receiver report a missing value and 41%. Batuss presents one row at 41%. A separate device reporting 0% retains that valid reading.

## When a reading disappears

On each inventory update, `Config::update` clears current readings before applying the new results. Known devices without current results remain in Settings. A failed read can appear as **Unavailable**. Saved preferences exclude battery readings.

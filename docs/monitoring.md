# Monitoring, sleep and reconnection

[Contents](README.md) · [Diagnostics](validation.md)

## What triggers a read

[events.rs](../src/platform/events.rs) watches HID interfaces, battery properties, connected containers and Bluetooth Classic and LE endpoints. Windows also reports suspend and resume events. The Refresh button sends the same change event used for discovery.

[app.rs](../src/app.rs) waits for a channel message or the next deadline. A single worker handles reads sequentially while the UI processes Windows messages.

| Situation | Behavior |
| --- | --- |
| Startup or a burst of changes | Wait 650 ms after the last change before rediscovery. |
| Stable connections | Run a targeted read five minutes after the previous regular cycle ends. Reuse known HID paths and BLE endpoints and check XInput slots. |
| Whole cycle fails | Retry after 10, 20 and then 40 minutes. A successful cycle restores the five-minute interval. |
| Repeated vendor HID or GATT failures | [Retries](../src/platform/mod.rs) skips 0, 1, 3 and then 7 cycles for that interface. With five-minute cycles, the gaps are 5, 10, 20 and 40 minutes. |
| Suspend | Pause scheduling. A device change alone cannot resume the scheduler. |
| Resume | Invalidate earlier results and rediscover devices. |

Each change increments the connection generation. The coordinator discards replies from older generations. If a batch runs for 15 seconds without a reply or another event, the coordinator invalidates it. A native call already in progress may still need to return before the worker can take another job.

## BlackShark V2 HyperSpeed example

The USB receiver may be present at startup while the headset is off. Turning the headset on later may produce no Windows connection event.

For receiver `1532:0565`, [needs_retry and retry_headsets](../src/platform/mod.rs) look for a Razer HID result with a known container and no valid percentage. The worker reuses the receiver path and updates the inventory snapshot. It waits **15 seconds, then 30 seconds, then 60 seconds** between attempts. These targeted reads preserve the regular deadline for other devices.

A valid percentage, including 0%, ends the retry sequence. This targeted path requires a container ID. Select **Refresh** to request rediscovery. Other receivers may follow different retry rules.

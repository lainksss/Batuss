# Battery alerts

[Contents](README.md) · [Configuration](configuration.md) · [Monitoring](monitoring.md)

## Turn on notifications

Run Batuss with `--tray`. Open **Settings → … → Notifications → Enable notifications for all devices**. This master switch starts off. Turning it off preserves device preferences. Console scans and the simulator never send notifications.

The initial rules use 20% for low battery and 5% for critical battery. Sound and reminders start off. Choose **Off** in either threshold menu to disable it independently. When both thresholds are active, the critical threshold must be lower than the low threshold.

Select a device row and open **Notifications** to override the shared rules. The first edit copies the current defaults for that device. **Use global settings** removes the override. **Notify for this device** mutes that device independently. A hidden, unpinned device still receives dedicated reads when its alerts are active.

## What triggers a notification

[The evaluator](../src/alerts.rs) uses the first valid reading as a silent baseline. Enabling notifications or changing rules never warns about an existing level. A transition from above a threshold to that threshold or below triggers an alert.

| Readings | Expected result |
| --- | --- |
| 25 → 20 → 19 → 21 → 20% | One low alert |
| 25 → 4% | One critical alert. Both thresholds count as handled. |
| 25 → 20 → 80 → 80 → 20% | Two low alerts |
| Start at 4%, then restart at 3% | No alert |

A handled percentage threshold rearms after two valid readings at least five points above it, capped at 100%. For qualitative levels or native scales, recovery requires two readings above the threshold. Only the two handled flags persist for devices with a stable identity.

XInput uses **Low** and **Empty**. HID++ devices with qualitative levels use **Low** and **Critical**. Native step scales use the bottom two steps when available. Batuss never assigns a percentage to these levels.

## Sound, reminders and delivery

Choose **Notifications → Alert sound** in general settings or on a device row.
Move the slider from 0 to 100 and select **Preview** to hear the current setting.
Preview works even when automatic notifications are off. Check **Play a sound**
and select **Apply** to enable it for alerts. **Cancel** discards the edits.
The initial volume is 40%. Zero is silent.

[The audio module](../src/ui/sound.rs) applies gain to a short PCM pulse before
playback. It never writes to the Windows mixer. Preview and automatic alerts use
the same sound and respect the Windows system sounds volume and mute state.

The reminder limit ranges from zero to three. Intervals are 15, 30, 60 or 120 minutes. Reminders use the first eligible reading after the deadline and never schedule additional hardware reads. Recovery, missing readings and suspend cancel pending reminders. Restarting clears reminder deadlines.

[The tray adapter](../src/ui/notifications.rs) sends notifications through the Windows shell. The default shell sound is suppressed. Batuss plays its pulse only when Windows reports the notification as shown within 30 seconds and allows notifications. Suppressed notifications are never retried automatically. A device without a pinned icon uses an available Batuss tray icon.

Current readers do not expose confirmed charging or charge completion to the evaluator. Full-charge alerts remain disabled. Neither 100% nor a **Full** label proves that charging just finished.

## Test the rules

~~~powershell
cargo test --locked --features dev alerts::tests
~~~

These tests use synthetic readings and send no desktop notifications. To check delivery separately, enable notifications while a device is above its threshold, let the level fall across the threshold and verify that Windows shows only one alert. Check Windows notification settings and Do Not Disturb if no alert appears.

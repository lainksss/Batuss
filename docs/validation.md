# Diagnostics, testing and performance

[Contents](README.md) · [Commands](development.md) · [Monitoring](monitoring.md)

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| Batuss exits after one read | The default command scans once. Use `--tray` or `--watch`. |
| A device is missing from the panel | Check **Show in panel** in Settings. Compare `--dump` with `--verbose` to distinguish a present receiver from a valid battery reading. |
| A headset shows **Unavailable** after power-on | Select **Refresh**. If the receiver stayed connected, check the [retry rules](monitoring.md). Check whether another application has exclusive access. |
| A controller shows **Medium** | Check the XInput source. A qualitative level is a valid result without an exact percentage. |
| A pinned icon is missing | Check the Windows overflow menu, connection state and `pin` setting. |
| Changes appear to have no effect | Check the running executable's path. A second `--tray` invocation may open the old instance's settings. |
| Preferences disappear | Check the container ID and the [JSON schema](configuration.md). Temporary settings expire when the session ends. |

### USB diagnostic example

Run each command separately in PowerShell. The inventory skips vendor queries. The second command exposes read errors.

~~~powershell
cargo run --locked --features dev -- --dump
cargo run --locked --features dev -- --verbose
~~~

Compare product names, VID/PID pairs, interface numbers, usage pages, usages and report lengths. To isolate access conflicts, close other instances querying the same device. Review device names and identifiers before sharing logs.

## Automated checks

~~~powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
cargo test --locked --features dev
cargo test --locked --all-features
~~~

Tests cover packets, grouping, retry delays, transparency and translations. The following test requires an interactive Windows desktop. It checks window styles and verifies that losing focus leaves the panel visible.

~~~powershell
cargo test --locked --features dev panel_survives_deactivation -- --ignored
~~~

## Hardware checks

1. Open the panel with two devices. Pin both in combined mode. Right-click one icon to unpin it and verify that the other remains accessible.
2. Move the panel, switch applications, hide it with **×** and reopen it. Quit and restart to check the saved position.
3. Unplug a receiver during a read and reconnect it. An old reading must never reappear before a valid reply.
4. Switch off a device while leaving its receiver connected. Record the time to detect power-off and the time to recover after power-on separately.
5. Resume the PC from sleep and check that Batuss reads fresh values. Compare with vendor software when available.

## Measure idle resource use

Run one process and record the build profile, version, devices, pinned icons and duration. Prefer the [optimized executable](development.md) for a baseline. Hide the panel with **×** and allow two minutes for stabilization. From a second PowerShell terminal, sample the same PID for five minutes.

~~~powershell
$instances = @(Get-Process -Name Batuss-Dev -ErrorAction Stop)
if ($instances.Count -ne 1) { throw 'Run exactly one Batuss DEV instance.' }
$p = $instances[0]
$cores = [Environment]::ProcessorCount
$cpu0 = $p.TotalProcessorTime.TotalSeconds
$timer = [Diagnostics.Stopwatch]::StartNew()
$samples = foreach ($i in 0..60) {
    $delayMs = 5000 * $i - $timer.ElapsedMilliseconds
    if ($delayMs -gt 0) { Start-Sleep -Milliseconds $delayMs }
    $p.Refresh()
    if ($p.HasExited) { throw 'Process exited during sampling.' }
    $cpu = $p.TotalProcessorTime.TotalSeconds - $cpu0
    $elapsed = $timer.Elapsed.TotalSeconds
    $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($p.Id)"
    if ($null -eq $perf.WorkingSetPrivate) { throw 'Private working set counter unavailable.' }
    [pscustomobject]@{
        Seconds = $elapsed
        CpuSeconds = $cpu
        PrivateMB = $perf.WorkingSetPrivate / 1e6
        ResidentMB = $p.WorkingSet64 / 1e6
        Handles = $p.HandleCount
    }
}
$sorted = $samples.PrivateMB | Sort-Object
[pscustomobject]@{
    CpuPercent = 100 * $cpu / ($elapsed * $cores)
    MedianPrivateMB = $sorted[30]
    PeakPrivateMB = $sorted[-1]
    Samples = $samples.Count
}
~~~

CPU usage is normalized to total logical processor capacity. The private working set excludes shared pages. Here, 1 MB equals 1,000,000 bytes. An unchanged CPU counter may reflect timer resolution. A five-minute run can miss a scheduled read. For multiple cycles, extend the sampling period and adjust the median calculation to the sample count.

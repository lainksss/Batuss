# Development

[Contents](README.md) · [Troubleshooting](validation.md)

## Prepare Windows

Open PowerShell in the directory containing [Cargo.toml](../Cargo.toml). The tested environment uses Windows 11 x64, stable Rust with MSVC, Visual Studio 2022 Build Tools with **Desktop development with C++**, MSVC v143 x64 and the Windows 11 SDK.

~~~powershell
rustc -Vv
cargo --version
cargo run --locked --features dev -- --tray
~~~

Check that Rust reports `x86_64-pc-windows-msvc` as its host. The first build may download dependencies. The `--locked` flag requires Cargo to use the versions recorded in [Cargo.lock](../Cargo.lock). The standalone `--` passes the remaining arguments to Batuss.

The `dev` feature enables the Windows dependencies and the `Batuss-Dev` executable. The build profile is independent of this feature. Use `--release` to enable compiler optimizations.

## Choose a mode

| Purpose | PowerShell command |
| --- | --- |
| Panel and background monitoring | `cargo run --locked --features dev -- --tray` |
| Single reading | `cargo run --locked --features dev -- --list` |
| Continuous console monitoring | `cargo run --locked --features dev -- --watch` |
| Inventory without vendor commands or GATT reads | `cargo run --locked --features dev -- --dump` |
| Interface details and errors | `cargo run --locked --features dev -- --verbose` |
| Synthetic readings without hardware access | `cargo run --locked --features simulator` |

Pass one application argument per run. With no arguments, [main.rs](../src/main.rs) scans once and exits. The simulator enables `dev` and supports one-shot scans only. Use `--features dev` alone to test the live panel.

## Optimized executable

~~~powershell
cargo build --locked --release --features dev --bin Batuss-Dev
.\target\release\Batuss-Dev.exe --tray
~~~

The default profile produces `target\debug\Batuss-Dev.exe`. Both profiles share the DEV window class and [preferences](configuration.md). Starting a second tray instance opens the running instance's settings. Quit the old instance before testing a new build.

## Hide or stop Batuss

- **×** or **Escape** hides the panel and keeps monitoring active.
- Right-click a tray icon and choose **Quit**, select **Settings → … → Quit**, or press **Alt+F4** in the panel to exit.
- From another terminal, run `.\target\release\Batuss-Dev.exe --quit` or the equivalent command under `target\debug`. This targets the DEV window even when hidden.
- Press **Ctrl+C** in the terminal running `--watch` to end console monitoring.

If resource compilation fails, check the Windows SDK installation. [build.rs](../build.rs) searches for its resource compiler. Set `$env:RC` to the full path of `rc.exe` to override discovery.

For the stable GUI use `cargo run --locked --bin Batuss`. See [Windows distribution](distribution.md) for packaging.

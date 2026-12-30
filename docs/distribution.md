# Windows distribution

## Local package

Use the [development prerequisites](development.md) and Inno Setup 6 with French language support. From the repository root run

~~~powershell
.\scripts\package.ps1
Get-FileHash .\dist\Batuss-Setup.exe -Algorithm SHA256
~~~

Compare the digest with `dist\Batuss-Setup.exe.sha256`. The package is unsigned. A matching checksum detects corruption but cannot authenticate the publisher.

## Installation and startup

The [installer](../installer/Batuss.iss) offers English and French. It installs the stable x64 executable under `%LOCALAPPDATA%\Programs\Batuss` for the current user and creates a Start menu shortcut. First installation offers sign-in launch and automatic release checks. Reinstallation preserves existing choices.

Normal launch opens the panel. The current user's Run entry passes `--startup` to start in the tray. Use Quit or `Batuss.exe --quit` to stop stable. DEV has a separate instance and [configuration](configuration.md). Uninstall keeps settings by default. Optional cleanup removes stable settings and cached icons.

## Update checks

The [checker](../src/updates.rs) compares numeric stable versions and requires the installer asset. Automatic attempts are limited to once per 24 hours. The settings menu also offers a manual check. Users download and run the installer themselves.

Private builds require GitHub CLI in a supported Program Files or local app data location, authenticated with repository access. Without it, open the releases page in a signed-in browser. For public repositories pass `-PublicReleases` to use Windows curl without GitHub CLI.

## Publishing

Protect version tags in repository settings before enabling releases. Pushing a tag matching the Cargo version (for example `v0.1.0`) triggers the [release workflow](../.github/workflows/release.yml). It selects the update client from repository visibility, runs Rust checks and packages the app. A [runner-only test](../scripts/test-installer.ps1) installs, reinstalls the same version and uninstalls silently. Test upgrades from an older release separately before shipping changes to migration logic.

Only the publishing job has write access. It checks the artifact hash, creates a draft with both files and publishes it. Inspect any existing draft before retrying a failed publication.

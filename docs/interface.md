# Windows interface and icons

[Contents](README.md) · [Preferences](configuration.md)

## Where to find Batuss

| Element | Behavior |
| --- | --- |
| Taskbar window button | Appears when the panel opens. Clicking another app leaves the panel open. Use the button or Alt+Tab to return. |
| System tray icons near the clock | Remain accessible when the panel is hidden. Windows may place them in the overflow menu. |

[ui/mod.rs](../src/ui/mod.rs) creates the window with `WS_EX_APPWINDOW` and handles Win32 messages. The window class also identifies a running instance. Worker messages synchronize the icons and trigger a redraw when the panel is visible.

Drag the title to move the panel. Batuss saves its top-left corner. When reopening, it accounts for the monitor's work area and DPI scaling. If the original monitor is gone, it constrains the panel to the nearest available work area.

## Panel controls

[panel.rs](../src/ui/panel.rs) draws rows into an off-screen GDI buffer. It handles hit testing, hover, scrolling and keyboard navigation. Logical coordinates scale with DPI. When changing a control's width, check its hit area and the draggable title region.

- **Refresh** requests rediscovery. Batuss groups rapid clicks.
- **Settings** includes hidden and disconnected devices. Open **…** for general preferences.
- Use **Tab**, arrow keys and **Enter** to choose a command. During renaming, Enter confirms the change and Escape cancels it.
- **×** hides the panel. **Quit** removes the icons and exits.

## One tray icon per device

In [settings.rs](../src/ui/settings.rs), choosing a display mode pins the device. Select a row and choose **Display → Icon + percentage** to overlay both elements. Repeat for each device. Right-click a device icon and choose **Remove from taskbar** to unpin only that device. Its panel visibility stays unchanged.

[tray.rs](../src/ui/tray.rs) uses `Shell_NotifyIconW`. ID 1 identifies Batuss. Device icons use the device index plus 2. These IDs are temporary display identifiers. After Explorer restarts, the `TaskbarCreated` message triggers icon reconstruction. If no individual icon remains accessible, the main icon returns.

Generated icons use a 32 × 32 surface. The renderer derives alpha coverage from GDI drawing and premultiplies colors for Windows. Combined mode places the device symbol or imported image behind a bold number. A contrasting outline separates the digits from the artwork. The tooltip shows the full reading. Qualitative levels retain their original meaning.

## Resources and localization

- [Batuss.rc](../assets/Batuss.rc) references both ICO variants of the logo. [build.rs](../build.rs) compiles the resources. The taskbar theme can differ from the panel theme.
- [i18n.rs](../src/i18n.rs) embeds [fr.json](../locales/fr.json) and [en.json](../locales/en.json). Add each key to both files and preserve placeholders such as `{n}`. System mode selects French for French regional variants and English otherwise.
- Changes to embedded resources require a rebuild. Changing the language in the panel takes effect in the running instance.

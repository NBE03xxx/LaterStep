# Changelog

[日本語](CHANGELOG.md)

## [0.4.7](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.4.7) (2027-01-03 JST)

[Release notes](docs/notes-0.4.7.en.md) · [Installation guide](docs/install-0.4.7.en.md)

- Desktop Sharing now shows Windows commands, groups the one-time password and certificate fingerprint for readability, and displays the time left for each connection step.
- Reduced idle processing and shortened the wait for the first update after idle. Compatible Unix clients can use less bandwidth when scrolling vertically. Windows Remote Desktop Connection keeps the existing bitmap transfer method for compatibility.
- Before a future upgrade to 0.5.x, review which packages will change and how settings carry over. Improved guidance for recovering from an interrupted update.

## [0.4.6](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.4.6) (2027-01-02 JST)

[Release notes](docs/notes-0.4.6.en.md) · [Installation guide](docs/install-0.4.6.en.md)

- Choose Low Bandwidth, Standard, High Quality or Original Resolution before starting Desktop Sharing. The video follows the host screen’s aspect ratio. The host keeps its display resolution and scale.
- Fixed a disconnect when minimizing Windows Remote Desktop Connection. When the client requests updates again, LaterStep redraws the entire shared screen.

## [0.4.5](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.4.5) (2027-01-02 JST)

[Release notes](docs/notes-0.4.5.en.md) · [Installation guide](docs/install-0.4.5.en.md)

- Manage the optional `laterstep-rdp` package from **Desktop Settings → Other → Remote Access**. You can install or remove it and update it together with LaterStep. Restore packages from a signed backup under **About LaterStep** without replacing current settings.
- A single sign-in reminder appears when the installed version differs from the running version. History distinguishes adding Remote Access from removing it even when the version stays the same.

## [0.4.4](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.4.4) (2027-01-02 JST)

[Release notes](docs/notes-0.4.4.en.md) · [Installation guide](docs/install-0.4.4.en.md)

- LaterStep shields the desktop and blocks input as soon as the system prepares to sleep. On wake, the built-in lock screen regains focus and redraws before it accepts input.
- Locking or sleeping ends Desktop Sharing and revokes control. Unlocking does not restart sharing. Each new connection needs local approval.
- With both packages updated, the host sends a solid dark gray screen before disconnecting to reduce the chance of leaving the last desktop image visible on the client.

## [0.4.3](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.4.3) (2027-01-02 JST)

[Release notes](docs/notes-0.4.3.en.md) · [Installation guide](docs/install-0.4.3.en.md)

- With the host's approval, open apps from the desktop menu, Dock or Clip during an RDP session. Use the mixer to open Control Center or the LaterStep menu.
- Move, resize, minimize, restore and close windows within the shared screen. New windows such as terminals now fit small single-screen desktops when their minimum size allows.
- Fixed lost input after switching focus during approval. Ending control clears remote key presses, drags and open menus.

## [0.4.2](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.4.2) (2027-01-01 JST)

[Release notes](docs/notes-0.4.2.en.md) · [Installation guide](docs/install-0.4.2.en.md)

- Desktop Sharing now guides you through SSH forwarding, saving a Windows connection file and checking the certificate. It groups the one-time password for easier entry and explains why a connection ended.
- Improved the approval screen and fixed missing parts of the desktop seen with the Windows Remote Desktop client in testing.
- GTK 3 file choosers on XWayland now follow the desktop theme when a matching theme is available.

## [0.4.1](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.4.1) (2027-01-01 JST)

[Release notes](docs/notes-0.4.1.en.md) · [Installation guide](docs/install-0.4.1.en.md)

- The lock screen now shows a clock, the date, your username and a masked password field. It reports authentication progress, failed attempts and Caps Lock.
- Choose a solid color or a PNG or JPEG image in Appearance. The password panel follows the pin colors and fill.

## [0.4.0](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.4.0) (2027-01-01 JST)

[Release notes](docs/notes-0.4.0.en.md) · [Installation guide](docs/install-0.4.0.en.md)

- Added Desktop Sharing as the first step in Remote Access. This optional package shares a signed-in desktop over an SSH tunnel. The host can allow viewing, allow control or deny each connection.
- The lock screen now shows a circle and a password prompt before you start typing. After waking, LaterStep checks that the lock screen is ready for keyboard input.

## [0.3.4](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.3.4) (2027-01-01 JST)

[Release notes](docs/notes-0.3.4.en.md) · [Installation guide](docs/install-0.3.4.en.md)

- Recognize stable 0.4.x releases and explain the desktop-only upgrade before installation.

## [0.3.3](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.3.3) (2026-12-31 JST)

[Release notes](docs/notes-0.3.3.en.md) · [Installation guide](docs/install-0.3.3.en.md)

- Show a device icon for unrecognized removable drives, including unformatted USB sticks. Open the selected drive in GNOME Disks to inspect it.

## [0.3.2](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.3.2) (2026-12-31 JST)

[Release notes](docs/notes-0.3.2.en.md) · [Installation guide](docs/install-0.3.2.en.md)

- Open removable drives, check free space and safely remove them from the desktop. Choose where their icons appear or hide them.
- Drop local files from Nautilus onto a mounted volume and confirm the copy destination.

## [0.3.1](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.3.1) (2026-12-31 JST)

[Release notes](docs/notes-0.3.1.en.md) · [Installation guide](docs/install-0.3.1.en.md)

- Adjust TrackPoint motion independently of an external mouse. On supported devices, choose how the middle button scrolls.
- Group appearance settings by theme, text, icons and cursors. Expand the notes to see when changes take effect.

## [0.3.0](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.3.0) (2026-12-31 JST)

[Release notes](docs/notes-0.3.0.en.md) · [Installation guide](docs/install-0.3.0.en.md)

- Notify GDM when the desktop is ready to improve sign-in after short sessions.
- Add experimental local builds for Debian 13 amd64 and check the target OS during updates.

## [0.2.10](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.2.10) (2026-12-30 JST)

[Release notes](docs/notes-0.2.10.en.md) · [Installation guide](docs/install-0.2.10.en.md)

- Prepare for future 0.3.x updates. Before changing series, the updater explains how settings carry over and how to roll back. It distinguishes connection failures from unsupported systems and releases.

## [0.2.9](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.2.9) (2026-12-30 JST)

[Release notes](docs/notes-0.2.9.en.md) · [Installation guide](docs/install-0.2.9.en.md)

- Disconnect and reconnect Wi-Fi or Ethernet from the network indicator while keeping saved profiles. Compare signal strength and switch to a nearby Wi-Fi network.

## [0.2.8](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.2.8) (2026-12-30 JST)

[Release notes](docs/notes-0.2.8.en.md) · [Installation guide](docs/install-0.2.8.en.md)

- Find About LaterStep and Help under Other at the end of Desktop Settings. Remove update records and move backup folders to Trash independently.

## [0.2.7](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.2.7) (2026-12-30 JST)

[Release notes](docs/notes-0.2.7.en.md) · [Installation guide](docs/install-0.2.7.en.md)

- Added the Drawer DockApp to group pins on the Dock or Clip. Rearrange pins or drag them out while keeping their individual settings. The drawer closes when the pointer leaves to reveal any pins underneath.

## [0.2.6](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.2.6) (2026-12-29 JST)

[Release notes](docs/notes-0.2.6.en.md) · [Installation guide](docs/install-0.2.6.en.md)

- Find new apps in the launcher and see closer name matches first. Optionally show recent apps until sign-out.
- Identify workspaces by name when choosing backgrounds. Transfer colors, window button styles and wallpapers to another PC in one file.
- Added Trash, Memory meter and Keep screen on as built-in DockApps.
- See the input mode in the center of the screen when switching with the Japanese half-width/full-width key.

## [0.2.5](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.2.5) (2026-12-29 JST)

[Release notes](docs/notes-0.2.5.en.md) · [Upgrade guide](docs/update.en.md)

- Right-click a grouped app icon to select a window, add the app to the Dock or Clip, or open an existing pin’s properties.
- Preview pin moves and swaps while dragging. A hint identifies the panel that would contain a duplicate.

## [0.2.4](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.2.4) (2026-12-29 JST)

[Release notes](docs/notes-0.2.4.en.md) · [Upgrade guide](docs/update.en.md)

- Added a one-time update check at login and manual installation from Desktop Settings.
- Verify signed packages before installation and show update history and backup locations.

## [0.2.3](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.2.3) (2026-12-29 JST)

[Release notes](docs/notes-0.2.3.en.md) · [Upgrade guide](docs/update.en.md)

- Upgrade signed 0.2.x packages while working, with an automatic backup and a reminder to sign in again.

## [0.2.2](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.2.2) (2026-12-28)

[Release notes](docs/notes-0.2.2.en.md) · [Verify the download](docs/install-0.2.2.en.md)

- Show power actions next to the Power button in Control Center and keep confirmation prompts.
- Open device and network details and Dock and Clip window lists closer to the selected item.

## [0.2.1](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.2.1) (2026-12-28)

[Release notes](docs/notes-0.2.1.en.md) · [Verify the download](docs/install-0.2.1.en.md)

- Added a built-in Color Picker DockApp. Select a pixel on the screen to copy its color as `#RRGGBB`.

## [0.2.0](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.2.0) (2026-12-28)

[Release notes](docs/notes-0.2.0.en.md) · [Verify the download](docs/install-0.2.0.en.md)

### Changes since 0.1.0

- Refresh installed applications automatically or press F5.
- Swap pins, undo the last move or swap, and optionally group, restore and cycle through windows.
- Choose a classic menu, custom colors or a palette derived from the wallpaper. Snap windows into three columns.
- Added four built-in DockApps (clock, calendar, timer and CPU meter) and an external DockApp API with a color picker example you can install manually.
- Expanded the signature manifest to cover the Ubuntu 26.04 amd64 deb, rebuild kit and corresponding authentication agent sources.

## [0.1.0](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.1.0) (2026-12-27)

### Changes since the first beta

- Reduced memory growth when repeatedly opening and closing applications.
- Improved initial placement of large XWayland windows to keep controls on screen and fixed stale maximization indicators after restoring a window.
- Added [backup and rollback](docs/update.en.md). An interrupted settings restore now preserves the original backup.
- Corrected local package version ordering so upgrades proceed from beta to RC to stable.
- Added `laterstep-check --report` to print a local summary for bug reports. Nothing is sent automatically.
- Expanded tests for saving Japanese documents and images, repeatedly launching applications and resuming virtual machines.

## [0.1.0-beta.1](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.1.0-beta.1) (2026-12-26)

The first source beta targets Ubuntu 26.04 (amd64) with GDM. Build the session package locally from source.

- Launch apps with Super, search in Japanese or English, and pin apps to the shared Dock or a workspace’s Clip. Dragging a pin moves its settings with it. If the destination already has the app, both registrations are preserved.
- Snap and restore windows, adjust display and text scaling independently, and choose colors and backgrounds in Desktop Settings.
- Use IBus and Mozc with Wayland and XWayland apps. LaterStep prefers UTF-8 when you paste text from Ptyxis into XWayland apps.
- Manage volume, network connections and power from Control Center. LaterStep starts a dedicated MATE authentication agent when you sign in.
- Share your screen, lock the desktop and resume from sleep. See [known issues](docs/known-issues.en.md) for precautions.
- Press F1 in settings to open the relevant topic in the searchable offline guide. Illustrated guides cover installation, everyday use and removal.

[Verify older releases](docs/signing.en.md)

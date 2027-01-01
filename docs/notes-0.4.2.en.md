# LaterStep 0.4.2

[日本語](notes-0.4.2.md) · [Changelog](../CHANGELOG.en.md) · [Installation guide](install-0.4.2.en.md) · [Release files](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.4.2) · 2027-01-01 JST

## Set up Desktop Sharing from Desktop Settings

Previously, connecting from another PC meant looking up SSH forwarding and RDP settings in the guide. Open **Desktop Settings → Other → Remote Access** to copy the SSH command and save a reusable Windows connection file. The file contains no password.

The one-time password appears in groups of four. Enter it without spaces. Verify all 64 digits of the certificate’s SHA-256 fingerprint each time. If approval expires, the settings page explains what to do next.

The Windows Remote Desktop client now gets another chance to display the approval notice. Smaller screen updates help prevent black patches on the desktop. [Desktop Sharing](remote-access.en.md) requires approval on the signed-in host for each connection.

**Limitation in v0.4.2**  Open the apps you need first. You can control app windows that fit entirely on the shared screen. Use the desktop context menu and mixer on the host.

## Minor fixes

Some GTK 3 file choosers on XWayland stayed light in dark mode. LaterStep now reports an available dark theme while preserving app overrides and GNOME settings.

## Updating

If you use only the desktop on Ubuntu 26.04 LTS (amd64), [update in Desktop Settings](update.en.md) and sign in again. If you installed the optional package, stop sharing and listening, sign out of LaterStep and [update both packages together](update.en.md#remote-access-packages) from Ubuntu.

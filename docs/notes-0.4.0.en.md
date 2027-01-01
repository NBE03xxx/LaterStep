# LaterStep 0.4.0

[日本語](notes-0.4.0.md) · [Changelog](../CHANGELOG.en.md) · [Release files](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.4.0) · 2027-01-01 JST

## A first step toward remote login

Desktop Sharing is the first Remote Access feature in LaterStep 0.4.0 for Ubuntu 26.04 LTS (amd64). Use Windows Remote Desktop Connection or Remmina to follow a demonstration or help someone operate their PC. The person signed in on the host grants view-only access or control for each connection.

The 0.4.x series focuses on simpler connections, performance, stability and compatibility. For 0.5.0 and later, we aim to support waking a PC with Wake on LAN and signing in remotely.

## Getting started

Install the compatible session and the optional `laterstep-rdp` package, then sign in again. Check that SSH is available on the host. Open **Desktop Settings → Other → Remote Access** and press F1 for Windows and Remmina instructions.

Verify the certificate fingerprint and approve each connection on the host. The entire screen is shared. Choose **Stop listening and sharing** when finished. Locking the screen or signing out also ends sharing.

This feature shares an existing session. It does not install or configure an SSH server.

## Unlocking the screen

Wait for the prompt below the circle, then type your password and press Enter. No click is needed. After waking, LaterStep checks that the lock screen is ready for input before showing the prompt.

[Installation](install-0.4.0.en.md) · [Connection guide](remote-access.en.md) · [Recovery](update.en.md#remote-access-packages)

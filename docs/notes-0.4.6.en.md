# LaterStep 0.4.6

[日本語](notes-0.4.6.md) · [Changelog](../CHANGELOG.en.md) · [Installation guide](install-0.4.6.en.md) · [Release files](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.4.6) · 2027-01-02 JST

## Desktop Sharing

Choose **Shared Screen Quality** in **Desktop Settings → Other → Remote Access** before listening. Standard sends a 16:9 screen at up to 1280×720 and a 16:10 screen at up to 1280×800. Choose Low Bandwidth to reduce traffic. For small text, try High Quality or Original Resolution. Small screens are never enlarged.

**After changing quality**, save a new Windows connection file or set the client to the size shown on the host. See [Windows and Remmina](remote-access.en.md#shared-screen-quality).

## Minimizing and restoring the client

Minimizing Windows Remote Desktop Connection could end the session. LaterStep now pauses video when requested and sends a full screen when updates resume. Sharing remains active while minimized. If sharing ends during a pause, the client may retain the last image. Close the client window before leaving the PC.

## Updating to 0.4.6

Save your work and stop listening and sharing. With 0.4.5 and the optional `laterstep-rdp` package installed, open **Desktop Settings → Other → Remote Access** and [update both packages together](update.en.md). If you use only the desktop on 0.4.x, update from **About LaterStep**. Sign out and back in after updating.

**If you use 0.4.0–0.4.4 with the optional package**, sign out of LaterStep and [update both packages from Ubuntu](update.en.md#terminal-instructions).

## Requirements

Ubuntu 26.04 LTS amd64 with GDM. Desktop Sharing requires a signed-in user and local approval for every connection. Remote login is planned for 0.5.0 or later. [Debian 13](install-debian.en.md) remains experimental and source-only.

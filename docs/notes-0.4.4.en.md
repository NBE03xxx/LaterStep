# LaterStep 0.4.4

[日本語](notes-0.4.4.md) · [Changelog](../CHANGELOG.en.md) · [Installation guide](install-0.4.4.en.md) · [Release files](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.4.4) · 2027-01-02 JST

## Unlocking after sleep

After opening the lid, you could see the lock screen but sometimes could not type. LaterStep now shields the desktop as soon as the system prepares to sleep. On wake, it returns keyboard focus to the built-in lock screen. Wait for the screen to redraw before entering your password.

If the lock screen stops responding, LaterStep tries to restart it once after about five seconds. If you see a retry prompt, press Alt+Shift+L on the host keyboard.

## The last image after sharing stops

Windows could leave the last desktop image visible behind the disconnection dialog. With both the desktop and `laterstep-rdp` updated, the host sends a solid dark gray screen before disconnecting. If the connection drops first, the last image may remain visible. Close the client window before leaving the device.

Locking or sleeping stops listening, sharing and remote control. Unlocking does not restart them. To [reconnect](remote-access.en.md), start listening again and approve the new connection on the host.

## Updating

On Ubuntu 26.04 LTS (amd64), if you use only the desktop package, [update in Desktop Settings](update.en.md), then sign out and back in. If the optional package is installed, stop listening and sharing, sign out of LaterStep, sign in to Ubuntu and [update both packages together](update.en.md#remote-access-packages).

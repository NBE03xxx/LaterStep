# LaterStep 0.4.3

[日本語](notes-0.4.3.md) · [Changelog](../CHANGELOG.en.md) · [Installation guide](install-0.4.3.en.md) · [Release files](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.4.3) · 2027-01-02 JST

## Open apps during a sharing session

In 0.4.2, someone at the host had to open the apps you wanted to use before connecting. With 0.4.3, once the host approves control, right-click the desktop and select **Search Apps**. You can also launch apps from Dock and Clip pins.

Click the mixer to open Control Center or right-click it to open the LaterStep menu. Drag an edge or corner to resize a window. Click its running icon to restore a minimized window.

## Window placement on smaller screens

Opening a terminal over another window could put its bottom edge outside the screen and block remote input. During remote control of a single display, LaterStep adjusts the initial placement of new windows to help them fit. You can control windows that fit entirely within the shared screen.

## Before granting control

[Desktop Sharing](remote-access.en.md) shares a signed-in desktop with approval on the host for each connection. Choose view-only access for a demonstration. **Apps, including terminals, run with the signed-in user's permissions.** Grant control only to someone you trust.

Use the host to unlock LaterStep, sign out or operate its power controls. Remote wake and remote login are goals for 0.5.0 and later.

## Updating

If you use only the desktop on Ubuntu 26.04 LTS (amd64), [update in Desktop Settings](update.en.md) and sign in again. If you installed the optional package, stop sharing and listening, sign out of LaterStep and [update both packages together](update.en.md#remote-access-packages) from Ubuntu.

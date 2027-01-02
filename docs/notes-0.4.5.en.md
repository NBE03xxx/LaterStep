# LaterStep 0.4.5

[日本語](notes-0.4.5.md) · [Changelog](../CHANGELOG.en.md) · [Installation guide](install-0.4.5.en.md) · [Release files](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.4.5) · 2027-01-02 JST

## Managing Remote Access

Up to 0.4.4, managing the optional package required signing out of LaterStep and using a terminal in Ubuntu. Version 0.4.5 brings those controls to the local desktop.

- Manage the optional `laterstep-rdp` package from **Desktop Settings → Other → Remote Access**. You can install or remove it and update it together with LaterStep. Restore packages from a signed backup under **About LaterStep** without replacing current settings.
- A single sign-in reminder appears when the installed version differs from the running version. History distinguishes adding Remote Access from removing it even when the version stays the same.

## Moving to 0.4.5

**If you already use Remote Access on 0.4.4 or earlier**, stop sharing and listening, sign out and [update both packages in Ubuntu](update.en.md#terminal-instructions). If you only have the desktop on 0.4.x, use About LaterStep.

## Requirements and limits

Use a local LaterStep session on Ubuntu 26.04 LTS amd64 with GDM. Save your work and stop sharing and listening. The app needs GitHub access even for removal or recovery. It checks signatures and the APT plan before asking for administrator authentication. Sign out and back in after a change. If dependencies are missing, see the [terminal instructions](update.en.md#terminal-instructions).

Listening stays off until started manually. [Desktop Sharing](remote-access.en.md) still requires a signed-in user and local approval for each connection. Remote login is planned for 0.5.0 or later. [Debian 13](install-debian.en.md) remains experimental and source-only.

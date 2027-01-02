# LaterStep 0.4.7

[日本語](notes-0.4.7.md) · [Changelog](../CHANGELOG.en.md) · [Installation guide](install-0.4.7.en.md) · [Release files](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.4.7) · 2027-01-03 JST

## Connecting to a shared desktop

Open **Desktop Settings → Other → Remote Access** to find commands for the SSH tunnel, a Windows connection at the selected resolution and a SHA-256 certificate check. Run the copied commands on the client PC.

The host groups the one-time password into blocks of four characters and the fingerprint into blocks of eight digits. A countdown shows the time left for connection, authentication, reconnection and local approval. If you see **Awaiting reconnection** after checking the certificate on Windows, leave the connection window and SSH tunnel open. Check all digits again if the certificate prompt reappears. See [Windows and Remmina instructions](remote-access.en.md).

## Sharing performance

The host does less work on identical frames and sends the first change sooner after an idle period. On compatible Unix clients, vertical scrolling can reuse areas of the previous frame where every pixel matches, reducing traffic.

**Windows Remote Desktop Connection** retains bitmap updates for compatibility. Minimizing the window leaves the session active. Disconnect before leaving your PC.

## Updating to 0.4.7 and rolling back

Save your work and stop listening and sharing. For the desktop alone, update from **About LaterStep**. With Remote Access installed on 0.4.5 or 0.4.6, update both packages together from **Remote Access**. With the add-on on 0.4.0–0.4.4, sign out and update both packages from Ubuntu. Sign back in after the update.

In preparation for 0.5.x, the updater shows which packages will change and explains how it retains your settings before you approve the move. If an update stops halfway, keep your backup and see [Updating and rolling back](update.en.md).

## Requirements and limits

LaterStep targets Ubuntu 26.04 LTS (amd64) with GDM. [Debian 13](install-debian.en.md) has experimental support for source builds.

**Desktop Sharing requires a signed-in session.** Someone at the host must approve each connection. Remote login is planned for 0.5.0 or later.

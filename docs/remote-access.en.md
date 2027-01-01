# Remote Access (0.4.0 unreleased)

[日本語](remote-access.md) · [Installation](install-0.4.0.en.md)

## Desktop Sharing

Use Desktop Sharing to demonstrate a task or get help from another PC. Sign in to LaterStep on the host and open **Desktop Settings → Other → Remote Access**. Under **Desktop Sharing**, you can share your entire screen with one person. You approve each connection on the host.

This page appears after you install a compatible session and the optional `laterstep-rdp` package and sign in again. Close private windows and notifications before sharing.

## Prepare the connection

Check with the administrator that SSH is available on the host. Run the following on the client, replacing `user@host` with your SSH username and the host name.

`ssh -N -o ExitOnForwardFailure=yes -o ServerAliveInterval=5 -o ServerAliveCountMax=3 -L 127.0.0.1:43389:127.0.0.1:43389 user@host`

On first use, verify the SSH host key fingerprint with the administrator. Leave the terminal open. On the host, choose **Start listening** and initiate the connection within five minutes.

## Connect from the client

- On Windows, press `Win + R` and run `mstsc /v:127.0.0.1:43389 /w:1280 /h:800 /prompt`.
- In Remmina, select RDP, server `127.0.0.1:43389`, NLA security and 1280×800.

Use the name `laterstep` and the one-time password shown on the host. Do not save credentials. Compare the certificate SHA-256 with both lines of the host fingerprint in order. If Windows does not show SHA-256, open View Certificate, export a new DER file and run `Get-FileHash -Algorithm SHA256 "$HOME\Downloads\rdp.cer"` in PowerShell, using the actual file path. Cancel if you cannot verify a match.

## Approve and stop on the host

Within 30 seconds of the prompt, press `Alt + Shift + Y` for viewing, `Alt + Shift + R` for control or `Esc` to deny. Choose **Stop listening and sharing** or press `Alt + Shift + S` on the host, then press `Ctrl + C` in the SSH terminal on the client. During remote control a local key or click also stops sharing.

If refused, check the SSH tunnel and listening status. After listening ends, start again with a new password and certificate. Close the client window if the last frame stays visible after a network interruption.

## Before updating

Stop sharing and listening. If Remote Access is installed, sign out of LaterStep and update both packages together. If you only installed the desktop, use About LaterStep as usual.

Use one display. Suspend and resume, multiple displays and prolonged LAN use are still under review. This version requires local approval and cannot sign in remotely.

[Remote login is a goal for 0.5.0 and later.](notes-0.4.0.en.md)

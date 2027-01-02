# Remote Access

[日本語](remote-access.md) · [Installing 0.4.6](install-0.4.6.en.md) · [Installing 0.4.5](install-0.4.5.en.md) · [Installing 0.4.4](install-0.4.4.en.md) · [Installing 0.4.3](install-0.4.3.en.md) · [Installing 0.4.2](install-0.4.2.en.md) · [0.4.7 installation (unreleased)](install-0.4.7.en.md)

## Desktop Sharing

Use Desktop Sharing to demonstrate a task or get help from another PC. Sign in to LaterStep on the host and open **Desktop Settings → Other → Remote Access**. Under **Desktop Sharing**, you can share your entire screen with one person. You approve each connection on the host.

On 0.4.5 or later, select **Install…** on the host if the package is missing, authenticate as an administrator and sign out and back in. Listening stays off until you start it. On 0.4.4 and earlier, this page appears after you [install the package in a terminal](update.en.md#terminal-instructions) and sign back in. Close private windows and notifications before sharing.

## Shared Screen Quality

Starting with 0.4.6, choose **Shared Screen Quality** before listening. Use **Standard** (the default) for everyday tasks, **Low Bandwidth** to reduce traffic, or **High Quality** or **Original Resolution** to read fine text.

The video automatically matches the host screen’s aspect ratio. For example, **Standard** sends a 1920×1080 (16:9) desktop at 1280×720 and a 1920×1200 (16:10) desktop at 1280×800. If the client window has a different aspect ratio, fitting the entire desktop may leave empty space around it.

The selector shows the actual video dimensions. LaterStep does not enlarge small screens and may round the width down to a multiple of four. The host display resolution stays unchanged.

| Host screen | Low Bandwidth | Standard (default) | High Quality | Original Resolution |
|---|---|---|---|---|
| 2560×1440 (16:9) | 1024×576 | 1280×720 | 1920×1080 | 2560×1440 |
| 2560×1600 (16:10) | 1024×640 | 1280×800 | 1920×1200 | 2560×1600 |

Version 0.4.5 uses a fixed video size of 1280×800.

## Connecting with 0.4.7 (unreleased)

On the host, open the connection instructions to find the SSH tunnel command, the Windows command for the selected resolution and the PowerShell command to check the certificate’s SHA-256 fingerprint. Copy places a command on the host clipboard. You still need to run it on the client. Prepare the SSH tunnel first because starting the listener clears the SSH account and address field.

During authentication, check the remaining time. The password has five groups of four characters. The fingerprint spans two lines, each with four groups of eight digits. Hiding the details does not extend the deadline. The three-minute authentication limit includes any wait for reconnection. Connection details disappear when the host asks for permission.

## 1. Start SSH forwarding on the client

The host is the PC sharing its screen. The client is the PC you connect from. Open **How to connect** on the host and expand the first step. Enter the host SSH account and address, for example `guest@192.0.2.3`. Choose **Copy command** and take the command to your client. This only copies text on the host. It does not run SSH or send anything to another PC.

Check with the administrator that SSH is available on the host. Run the following on the client, replacing `user@host` with your SSH username and the host name.

`ssh -N -o ExitOnForwardFailure=yes -o ServerAliveInterval=5 -o ServerAliveCountMax=3 -L 127.0.0.1:43389:127.0.0.1:43389 user@host`

On first use, verify the SSH host key fingerprint with the administrator. Leave the terminal open.

## 2. Prepare the client and start listening

Before listening, expand the second step. Choose **Save .rdp for Windows…** and save a new file, for example `LaterStep.rdp`. Transfer it to the Windows PC using a trusted channel. It includes the tunnel endpoint and video dimensions but no password or certificate. Save a new file if the dimensions change. With Remmina, use the settings below directly.

Choose **Start listening** on the host. Within five minutes, open the file on Windows or connect manually.

The examples below use 1280×800. On 0.4.6 or later, match the dimensions shown under **Shared Screen Quality**. For 1280×720, use `/w:1280 /h:720` on Windows or select 1280×720 in Remmina.

- On Windows, press `Win + R` and run `mstsc /v:127.0.0.1:43389 /w:1280 /h:800 /prompt`.
- In Remmina, select RDP, server `127.0.0.1:43389`, NLA security and 1280×800.

Use the name `laterstep` and the one-time password shown on the host. Enter the five groups of four characters without spaces. Do not save credentials. Choose **Show connection details** on the host. Compare all 64 SHA-256 digits in groups of eight, row 1/2 followed by row 2/2. If Windows does not show SHA-256, open View Certificate, export a new DER file and run `(Get-FileHash -Algorithm SHA256 "$HOME\Downloads\rdp.cer").Hash -replace '(.{8})','$1 '` in PowerShell, using the actual file path. Cancel if you cannot verify a match. Never install the certificate or suppress future warnings.

**After checking the certificate on Windows**  If the host shows **Awaiting reconnection**, keep the SSH tunnel and the connection window open. Windows may reconnect automatically. Avoid starting a second client. If the certificate prompt appears again, compare all 64 digits again.

Only a specific interruption during authentication allows one reconnect. The host waits up to 90 seconds, within the original three-minute authentication limit. If authentication is rejected or time runs out, start listening again.

## 3. Approve and stop on the host

After verifying the certificate, check the **host** immediately, even if the client window is black. The desktop appears only after approval. If the prompt has expired, start listening again.

The host handles approval, unlocking, sign-out and power actions. Menu items marked “host only” are unavailable remotely. Apps, including terminals, run with the signed-in user's permissions. Give control only to someone you trust.

Within 30 seconds of the prompt, press `Alt + Shift + Y` for viewing, `Alt + Shift + R` for control or `Esc` to deny.

### Control the desktop

**0.4.3 and later**  Right-click the background and select **Search Apps**, or press Super if your client forwards it. Use Dock and Clip pins to launch apps and the running icons to restore windows. Click the mixer to open Control Center or right-click it to open the LaterStep menu.

You can control windows that fit entirely on the shared screen. If a window extends beyond an edge, stop sharing, move it fully into view on the host, then reconnect.

Drag the title bar to move a window or drag an edge or corner to resize it. Click × to close the window. Use Alt+F10 to maximize or restore it and Alt+F9 to minimize it.

In 0.4.2, open the apps you need before sharing. Remote control covers app windows that fit entirely on the shared screen.

### Stop sharing

Choose **Stop listening and sharing** or press `Alt + Shift + S` on the host, then press `Ctrl + C` in the SSH terminal on the client. During remote control a local key or click also stops sharing.

## If the connection ends

The status above the buttons shows when listening or approval expires, authentication does not complete or a connection ends. If approval times out, reconnect and approve within 30 seconds. If authentication fails, verify the username, new password and certificate. If the client cannot connect, check the SSH tunnel and listening status. After listening ends, start again with a new password and certificate.

### Stopping sharing and clearing the last image (0.4.4 and later)

When the host locks or sleeps, sharing stops. Unlocking does not restart it. To reconnect, start listening again and approve the new connection on the host.

With both packages at 0.4.4 or later, the host tries to replace the last image with a solid dark gray screen before disconnecting. If the network drops first, the previous image may remain visible. Close the client window before leaving the device.

**0.4.6 and later** — When the client requests a pause in display updates, for example when you minimize the window, the connection stays open. The host sends a full screen when the client requests updates again. If sharing ends during the pause, the host skips the gray screen and the last image may remain visible on the client.

- In Windows Remote Desktop Connection, the last frame may remain visible behind the disconnection dialog. Select **OK** and make sure the session window closes.
- Remmina may show a reconnection message on a black screen. Close the session window when you are finished. To skip retries, turn off automatic reconnection in the connection profile.

## Before updating

Stop sharing and listening. Choose the steps for your installed version and packages.

- **Desktop only** — Use **Other → About LaterStep**.
- **Remote Access installed on 0.4.4 or earlier** — Sign out of LaterStep and [update both packages in Ubuntu](update.en.md#terminal-instructions).
- **Remote Access installed on 0.4.5 or later** — In **Remote Access**, select **Check for updates → Update both…**.

Sign out and back in after the update.

Use one display and stop sharing before putting the host to sleep. Sharing with multiple displays is still under review. This version requires local approval and cannot sign in remotely.

[Remote login is a goal for 0.5.0 and later.](notes-0.4.0.en.md)

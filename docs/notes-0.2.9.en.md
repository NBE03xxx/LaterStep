# LaterStep 0.2.9

[日本語](notes-0.2.9.md) · [Changelog](../CHANGELOG.en.md)

## Improved network controls

In 0.2.8, you could edit saved connections from the network menu, but disconnecting required a separate tool. In 0.2.9, select the network indicator on the Dock or **Network** in Control Center to access these controls.

- **Choose a network.** Compare nearby Wi-Fi networks by name and signal strength. If your network is missing, select **Refresh Nearby Wi-Fi Networks**.
- **Disconnect and reconnect.** Disconnect a single Wi-Fi or Ethernet device without losing its saved settings. To reconnect, select a network from the list.
- **Turn Wi-Fi on or off.** Turning off Wi-Fi disconnects all Wi-Fi devices and leaves Ethernet connections active.

**Disconnect** and **Turn Off Wi-Fi** both ask for confirmation. NetworkManager saves new connections. Use **Advanced Network Settings…** for enterprise authentication or IP addresses.

## Installation and updates

LaterStep targets Ubuntu 26.04 LTS (amd64) with GDM. Once 0.2.9 is available, users of the **official 0.2.8 deb** can open Desktop Settings → Other → About LaterStep → Check Now. Save your work before updating and sign in again. See the [upgrade guide](update.en.md) or [installation guide](install-0.2.9.en.md).

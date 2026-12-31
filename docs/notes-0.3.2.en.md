# LaterStep 0.3.2 (Unreleased)

[日本語](notes-0.3.2.md) · [Changelog](../CHANGELOG.en.md)

## Open and safely remove USB drives

When you connect a USB stick or external SSD, an icon appears at the opposite end of the running apps edge, normally in the bottom right corner. Click to open the volume or hover to check available space. Internal drives stay hidden.

In **Desktop Settings → Dock and Clip → Visibility**, choose a corner, place the icons next to running apps, or hide them.

## Copy files and disconnect

Open the volume, then drag local files from Files (Nautilus) onto its icon. Confirm the destination and wait for the transfer to finish in Files. Right-click the icon and choose **Safely Remove…**. This affects all volumes on the device. Wait for **Safe to remove** before unplugging it.

Media detection uses UDisks2 and python3-dbus. Drag-and-drop copying requires Nautilus.

## Installation and updates

On Ubuntu 26.04 LTS (amd64) with GDM, users of the official 0.3.1 deb can open **Desktop Settings → Other → About LaterStep → Check Now** after release. Save your work before updating and sign back in afterwards. From 0.2.9 or earlier, install [0.2.10](install-0.2.10.en.md) first. See [installation](install-0.3.2.en.md) and [updates and recovery](update.en.md).

Debian 13 (amd64) support remains experimental. Follow the [Debian source build guide](install-debian.en.md). The prebuilt deb is for Ubuntu only.

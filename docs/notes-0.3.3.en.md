# LaterStep 0.3.3 (Unreleased)

[日本語](notes-0.3.3.md) · [Changelog](../CHANGELOG.en.md)

## Inspect a USB drive even when its file system is unrecognized

In 0.3.2, a USB drive without a recognized file system could connect without showing an icon. LaterStep now shows one icon for the device. Click it to check the device name, capacity when available, and encryption status when detected.

An unrecognized drive may still contain data. Choose **Open in Disks…** to inspect the selected device in GNOME Disks (gnome-disk-utility). LaterStep does not format the drive. Formatting erases data.

## Remove the drive

Close files and wait for transfers to finish. Choose **Safely Remove…** and wait for **Safe to remove** before unplugging the device. For encrypted drives or devices that cannot be removed from LaterStep, check the device in Disks.

## Installation and updates

On Ubuntu 26.04 LTS (amd64) with GDM, users of the official 0.3.1 or 0.3.2 deb can open **Desktop Settings → Other → About LaterStep → Check Now** after release. Save your work before updating and sign back in afterwards. From 0.2.9 or earlier, install [0.2.10](install-0.2.10.en.md) first. See [installation](install-0.3.3.en.md) and [updates and recovery](update.en.md).

Debian 13 (amd64) support remains experimental. Follow the [Debian source build guide](install-debian.en.md). The prebuilt deb is for Ubuntu only.

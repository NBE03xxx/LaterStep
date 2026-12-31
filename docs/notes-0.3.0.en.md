# LaterStep 0.3.0

[日本語](notes-0.3.0.md) · [Changelog](../CHANGELOG.en.md)

LaterStep v0.3.0 continues to officially support **Ubuntu 26.04 LTS (amd64) with GDM**. The prebuilt deb package is for Ubuntu only.

This release introduces **experimental support for Debian 13 (amd64) with GDM**. You can try LaterStep on Debian by building it from source.

## Upgrading on Ubuntu 26.04

Users of the official 0.2.10 deb on Ubuntu 26.04 LTS (amd64) can open **Desktop Settings → Other → About LaterStep → Check now**. Review the migration to 0.3.x and save your work before updating. Sign back in to use the new version with your settings. Keep the package and settings backup until you have checked the result.

From 0.2.9 or earlier, upgrade to [0.2.10](install-0.2.10.en.md) first. [Updates and recovery](update.en.md) · [First installation](install-0.3.0.en.md)

## Trying Debian 13

Follow the [Debian guide](install-debian.en.md) to build from source and update manually. Testing so far covers virtual machines.

## Signing back in on Debian 13

On Debian 13, signing out shortly after login could leave the password field unavailable at the next sign-in. LaterStep now tells GDM when it submits the first frame. It adapts the notification to the GDM versions on Ubuntu 26.04 and Debian 13.

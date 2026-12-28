# LaterStep 0.2.3

[日本語](notes-0.2.3.md) · [Changelog](../CHANGELOG.en.md)

## Keep working during an upgrade

Backing up your previous package and settings used to require signing out of LaterStep. With 0.2.3 you can keep your applications open while upgrading between signed 0.2.x distribution packages.

The updater verifies both signatures and packages, then backs up the previous package and settings automatically. When you see the sign-in reminder, finish your work, save it and sign back into LaterStep when convenient.

## Installation and upgrades

For Ubuntu 26.04 LTS (amd64) with GDM, start with [verification and installation](install-0.2.3.en.md). For your first upgrade from 0.2.2 or earlier, run the [updater](update.en.md) from the verified source archive. No build is needed. Sign out before rolling back.

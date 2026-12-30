# LaterStep 0.2.10

[日本語](notes-0.2.10.md) · [Changelog](../CHANGELOG.en.md)

## Prepare for updates to 0.3.x

The updater in 0.2.9 and earlier recognizes only stable 0.2.x releases. We recommend installing 0.2.10 first so you can use Desktop Settings to upgrade when 0.3.x becomes available.

- **Review the move.** Before switching to 0.3.x, check the destination version, how settings carry over and how to return to the previous version. Updates within the same series follow the usual steps.
- **Understand update issues.** The updater distinguishes connection failures from unsupported operating systems, architectures and releases.

The login check only sends a notification. When you choose to update, LaterStep verifies signatures and backs up the previous package and selected settings before asking for administrator authentication.

## Installation and updates

LaterStep targets Ubuntu 26.04 LTS (amd64) with GDM. Once 0.2.10 is available, users of the **official 0.2.9 deb** can open Desktop Settings → Other → About LaterStep → Check Now. Confirm that the target is 0.2.10, save your work, update and sign back in.

If 0.3.x is already the latest release, see the [upgrade and rollback guide](update.en.md). For a new installation, follow the [installation guide](install-0.2.10.en.md).

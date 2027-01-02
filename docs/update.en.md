# Upgrading LaterStep and rolling back

[日本語](update.md) · [Installation and removal](gdm.en.md) · [Debian 13 trial](install-debian.en.md)

[0.4.7 installation](install-0.4.7.en.md)

Save your work and finish or cancel pending restores.

## Update from Desktop Settings (0.2.4 and later)

**If you have Remote Access installed on 0.4.4 or earlier**, sign out of LaterStep and [update both packages in an Ubuntu terminal](#terminal-instructions). On 0.4.5 or later, you can update both packages together in **Remote Access**.

Use the terminal instructions below for the first upgrade from 0.2.3. Through 0.2.9, Desktop Settings supports only stable 0.2.x packages. If offline, check manually after reconnecting. Automatic checks never download packages or request administrator authentication.

Check for updates once at login is on by default. LaterStep contacts GitHub about 30 seconds after login. Changes take effect immediately. You can always use **Check now**, even with automatic checks off.

Click an update notification or open **Other → About LaterStep** in Desktop Settings. Read the release notes, save your work and choose **Update…**. **Download and update** starts signature checks and backs up the previous version and settings. Review the authentication prompt before proceeding. Sign out and back in to use the new version. If you cancel authentication, the backup stays in your home folder.

In 0.2.4–0.2.7, open **Desktop → About LaterStep**. The cleanup options below are available starting with 0.2.8.

Under **Update history**, remove one record or all records. This keeps the previous versions and settings on disk.

Under **Backups**, select a folder, choose **Move to Trash…** and check its path. You can also select backups that no longer appear in the history. Keep any backups needed for recovery. To reclaim disk space, permanently delete the selected folder from Trash.

## Moving from 0.4.x to 0.5.x (in development)

There is no stable 0.5.x release yet. On Ubuntu 26.04 amd64, the following steps apply to a future upgrade from 0.4.7 to 0.5.x. The updater in 0.4.6 and earlier cannot recognize 0.5.x, so [update to 0.4.7](install-0.4.7.en.md) first and sign back in.

1. Stop listening and sharing. Review the target version and release notes in **Other → About LaterStep**. A desktop-only installation stays desktop-only. If you have Remote Access, you can also update both packages to the same version from **Remote Access**.
2. Check which packages will change. Choose **Cancel** to stop or **Download and update** to proceed. The updater checks signatures and compatibility and backs up the old packages and settings before requesting administrator authentication.
3. Sign back in. Check the running and installed versions and your settings, including sharing quality. Upgrading does not enable remote login. Keep the backup until you have verified the new version.

For the command line, put verified old and new release files in `~/old` and `~/new` respectively. For the desktop alone, run `laterstep-update live ~/old ~/new --check-only`. Replace `--check-only` with `--confirm-migration` only after you agree to move to the new series. With Remote Access installed, sign out and preview the paired upgrade using the terminal instructions below. Append `--confirm --confirm-migration` to apply it. Add or remove Remote Access separately.

To roll back, restore the desktop alone or both packages together as described below. Restore settings only if needed.

## Moving from 0.3.x to 0.4.x

Install [0.3.4](install-0.3.4.en.md) first on Ubuntu 26.04 amd64 and sign back in. Open **Other → About LaterStep → Check now**. Review the changes and confirm the new series. Only the desktop is updated. Remote Access requires a separate installation.

Versions through 0.3.3 cannot recognize a 0.4.x release as the latest update. In that case, choose 0.3.4 from [Releases](https://github.com/NBE03xxx/LaterStep/releases) and use the same-series terminal instructions below before signing back in. Keep the backup until you have checked the new version.

For the terminal route from 0.3.4 to 0.4.x, verify the old and new release files as described below. Run `laterstep-update live ~/old ~/new --check-only`. Only after a successful check and review of the release notes, run `laterstep-update live ~/old ~/new --confirm-migration`. If APT needs additional packages, stop and follow the signed release's installation instructions after signing out.

## Moving from 0.2.x to 0.3.x

Once a stable 0.3.x package is available for Ubuntu 26.04 amd64, first upgrade to 0.2.10 and sign back in. Choose **Check now**, review the destination version and release notes, then confirm. Your settings carry over. Keep the backup until you have checked the new version.

Versions through 0.2.9 cannot check for updates when the latest release is 0.3.x. Select 0.2.10 from [Releases](https://github.com/NBE03xxx/LaterStep/releases) and use the terminal instructions below. If you cannot go through 0.2.10, verify the files for both stable releases and extract the verified source archive for the new version. Use `~/old` and `~/new` as described below, then run the following commands.

```bash
python3 -I ~/new/LaterStep/scripts/session-update.py live ~/old ~/new --check-only &&
  python3 -I ~/new/LaterStep/scripts/session-update.py live ~/old ~/new --confirm-migration
```

When using the installed 0.2.10 command to change series, also append `--confirm-migration` to the installation command only. On unsupported systems or architectures, wait for a compatible package.

## Upgrade while using LaterStep

Use the distribution deb for your installed version and a newer release in the same series. Put the old deb, `SHA256SUMS`, `SHA256SUMS.sig` and `laterstep-release.pub` in `~/old`. Save all files for the new release in `~/new` and verify them using the guide for your destination version ([0.2.3](install-0.2.3.en.md), [0.2.4](install-0.2.4.en.md), [0.2.5](install-0.2.5.en.md), [0.2.6](install-0.2.6.en.md), [0.2.7](install-0.2.7.en.md), [0.2.8](install-0.2.8.en.md), [0.2.9](install-0.2.9.en.md), [0.2.10](install-0.2.10.en.md), [0.3.0](install-0.3.0.en.md), [0.3.1](install-0.3.1.en.md), [0.3.2](install-0.3.2.en.md), [0.3.3](install-0.3.3.en.md), [0.3.4](install-0.3.4.en.md), [0.4.0](install-0.4.0.en.md), [0.4.1](install-0.4.1.en.md), [0.4.2](install-0.4.2.en.md), [0.4.3](install-0.4.3.en.md), [0.4.4](install-0.4.4.en.md), [0.4.5](install-0.4.5.en.md), [0.4.6](install-0.4.6.en.md), or [0.4.7](install-0.4.7.en.md)).

**For your first upgrade from 0.2.2 or earlier**, extract the verified source archive for the new version and use the included tool. Run the commands as a regular user. The final line starts the upgrade only if the preflight check succeeds.

```bash
cd ~/new &&
  test ! -e LaterStep &&
  tar -xf LaterStep.tar.gz &&
  python3 -I LaterStep/scripts/session-update.py live ~/old ~/new --check-only &&
  python3 -I LaterStep/scripts/session-update.py live ~/old ~/new
```

**If 0.2.3 or later is already installed**, use the packaged command instead.

```bash
laterstep-update live ~/old ~/new --check-only &&
  laterstep-update live ~/old ~/new
```

The updater verifies both signatures and packages and checks that APT plans to change only LaterStep. It then backs up the previous package and supported settings in a private directory under your home directory. Substitute the printed directory for `LaterStep-rollback` in the recovery examples below. Wait until the upgrade finishes before saving settings. Keep the previous package and the snapshot of eight settings files private. Custom commands, display modes and wallpaper images are excluded. If APT requires changes to other packages, use the signed-out procedure below.

With the 0.2.3 tool, APT may report `Download is performed unsandboxed as root` when `_apt` cannot read the verified local deb in the private temporary directory. APT then reads that file as root. Keep the directory permissions unchanged and check for the sign-in reminder at the end. The 0.2.4 tool gives APT access to the verified public deb while keeping the backup private.

After verification, look for the sign-in reminder in the terminal and on the desktop. You can keep working. The running compositor stays on the old version while newly launched helpers may use the new one. Sign out and back into LaterStep when convenient.

## Upgrade after signing out

Sign in to Ubuntu as the same user.

## Before upgrading

Keep `laterstep-session.deb` and `laterstep-session.deb.sha256` in the previous build’s `target` directory. This guide assumes the old source is in `~/LaterStep-old`. **Building in the same directory overwrites the old package.** Without these files you cannot roll back using this procedure.

[Verify 0.2.0](install-0.2.0.en.md), [0.2.1](install-0.2.1.en.md), [0.2.2](install-0.2.2.en.md), [0.2.3](install-0.2.3.en.md), [0.2.4](install-0.2.4.en.md), [0.2.5](install-0.2.5.en.md), [0.2.6](install-0.2.6.en.md), [0.2.7](install-0.2.7.en.md), [0.2.8](install-0.2.8.en.md), [0.2.9](install-0.2.9.en.md), [0.2.10](install-0.2.10.en.md), [0.3.0](install-0.3.0.en.md), [0.3.1](install-0.3.1.en.md), [0.3.2](install-0.3.2.en.md), [0.3.3](install-0.3.3.en.md), [0.3.4](install-0.3.4.en.md), [0.4.0](install-0.4.0.en.md), [0.4.1](install-0.4.1.en.md), [0.4.2](install-0.4.2.en.md), [0.4.3](install-0.4.3.en.md), [0.4.4](install-0.4.4.en.md), [0.4.5](install-0.4.5.en.md), [0.4.6](install-0.4.6.en.md), or [0.4.7](install-0.4.7.en.md), then choose **one** of the following methods.

### Use the prebuilt deb

Run this block in the verified download directory. It extracts the source for the backup tool and copies the deb under the name that tool expects. On success, your shell enters the new `LaterStep` directory. Stop if any step fails.

```bash
(
  set -eu
  test ! -e LaterStep
  tar -xf LaterStep.tar.gz
  mkdir LaterStep/target
  deb=$(awk '$2 ~ /^laterstep-session_0[.][2345]\.(0|[1-9][0-9]{0,8})_amd64[.]deb$/ {print $2}' SHA256SUMS)
  test -f "$deb"
  sha256sum --strict -c SHA256SUMS
  cp "$deb" LaterStep/target/laterstep-session.deb
  cd LaterStep/target
  sha256sum laterstep-session.deb >laterstep-session.deb.sha256
) && cd LaterStep
```

### Build from source

[Build the package in a separate directory](gdm.en.md#build-from-source). Return here before installing it.

## Back up the package and settings

For either method, run this command without sudo from the new directory containing `Cargo.toml`. Back up settings for each user and upgrade the package once per machine.

```bash
python3 -I scripts/session-update.py prepare "$HOME/LaterStep-old/target" target "$HOME/LaterStep-rollback"
```

Continue only if you see **Ready**. If the backup directory already exists, choose a new private directory and use that same path throughout recovery.

The backup contains the old package, its checksum and `settings.json` covering eight settings files, including pin layout, appearance, workspaces and input. It excludes per-pin commands in `pin-options.ini`, display modes, wallpaper images and documents. Keep the backup private.

## Install and check the update

```bash
(cd target && sha256sum -c laterstep-session.deb.sha256) &&
  sudo apt install ./target/laterstep-session.deb &&
  laterstep-check
```

Review APT’s proposed changes. Stop if you see unexpected removals. After the checks pass, sign in to LaterStep and check the Dock, Clip, workspaces, appearance and input. A normal upgrade requires no restore.

## If the upgrade fails

Return to Ubuntu. Check the installed version with `dpkg-query -W laterstep-session` and run `laterstep-check`. If the old version still works, you can keep using it. If APT reports an incomplete transaction, run `sudo dpkg --audit` and resolve it before continuing.

**If a paired upgrade stops halfway**, run `dpkg-query -W -f='${Package} ${Version} ${db:Status-Status}\n' laterstep-session laterstep-rdp`. If the versions differ or a package is still unpacked, keep the backup and settings. Both the graphical updater and its rollback action require a consistent installation.

From Ubuntu, [check the signing key fingerprint independently](signing.en.md) and follow the previous version’s installation guide to verify the manifest signature. Compare the filenames and SHA-256 hashes of **both versioned deb files** in the backup against that signed manifest. The backup omits other assets such as the source archive, so the full release check will not work here. Stop if either package is missing or mismatched. Check that both belong to the same previous version. Preview the recovery with `apt-get -s install --allow-downgrades --no-remove` followed by the absolute paths to both files. Proceed only if the plan restores the intended versions without removals or other package changes. Replace `apt-get -s` with `sudo apt-get` and keep the same arguments. Check `dpkg --audit` and both installed versions before signing back in.

### Reinstall the previous version

Sign out of LaterStep. From Ubuntu, verify the saved package and reinstall it. If this resolves the issue, stop here.

```bash
(cd "$HOME/LaterStep-rollback" && sha256sum -c laterstep-session.deb.sha256) &&
  sudo apt install --allow-downgrades "$HOME/LaterStep-rollback/laterstep-session.deb" &&
  laterstep-check
```

### Restore settings only if necessary

This command **replaces settings at the next LaterStep sign-in**. Skip it if you want to keep changes made after upgrading. After reinstalling the saved package, run this without sudo from the new source directory.

```bash
python3 -I scripts/session-update.py restore "$HOME/LaterStep-rollback" --confirm
```

LaterStep saves the settings it replaces. To undo the restore, open Desktop Settings → Session, confirm the option to return to the previous settings and sign in again. If the old version also fails, return to Ubuntu and see [Remove LaterStep](gdm.en.md#remove-laterstep).

## Remote Access packages

### Desktop Settings (0.4.5 and later)

On 0.4.4 and earlier use the terminal instructions below. In a normal Ubuntu 26.04 amd64 session, save your work, stop listening and sharing, and open **Desktop Settings → Other → Remote Access** on the local PC.

- **Install…** adds the version of `laterstep-rdp` matching LaterStep. Listening remains off after you sign back in.
- **Check for updates → Update both…** updates the pair. About LaterStep includes Remote Access only if already installed.
- **Remove…** removes only the optional package, keeping LaterStep and your settings.
- Select a signed backup under **Other → About LaterStep → Backups**. If **Restore packages…** appears, check the proposed change. Undo an installation or removal at the same version, or restore both packages to an earlier version. Your current settings are preserved.

Even for removal or recovery, LaterStep downloads the current release from GitHub for backup alongside your settings. Administrator authentication follows signature, version, compatibility and APT checks. Leave settings unchanged until the operation finishes, then sign out and back in. If other packages would change, the operation stops. Use the terminal instructions below to add missing dependencies, recover offline or return to 0.3.4.

A single sign-in reminder appears when the installed version differs from the running version. History distinguishes adding Remote Access from removing it even when the version stays the same. For older records without an action label, LaterStep uses the matching backup when available. Otherwise it shows a generic package change.

### Terminal instructions

Starting with 0.4.0, stop listening and sharing, log out of all LaterStep sessions and use an Ubuntu terminal. Place verified release files for the current version in `~/old` and the target in `~/new`. For an add-on change alone, put the current release in `~/new`.

If dependencies are missing, review and install them with `sudo apt install --no-install-recommends libei1 libfreerdp3-3 libwinpr3-3 python3-cairo openssl gstreamer1.0-tools gstreamer1.0-plugins-base`. Choose one command to preview the change. Append ` --confirm` to the same command only when ready to apply it.

- Add Remote Access with `laterstep-update bundle ~/new ~/new --with-rdp`
- Remove it with `laterstep-update bundle ~/new ~/new --without-rdp`
- Update both with `laterstep-update bundle ~/old ~/new --with-rdp`
- Restore both with `laterstep-update bundle ~/new ~/old --with-rdp --rollback`
- Return to 0.3.4 with `laterstep-update bundle ~/new ~/old --without-rdp --rollback`

For rollback, use current files in `~/new` and the previous release or its matching backup in `~/old`. To restore settings too, follow the recovery instructions above with the pre-migration backup. Log in again to check the version.

# Upgrading to LaterStep 0.2.x and rolling back

[日本語](update.md) · [Installation and removal](gdm.en.md)

Save your work and complete or cancel pending restores. Sign out of LaterStep and sign in to Ubuntu as the same user.

## Before upgrading

Keep `laterstep-session.deb` and `laterstep-session.deb.sha256` in the previous build’s `target` directory. This guide assumes the old source is in `~/LaterStep-old`. **Building in the same directory overwrites the old package.** Without these files you cannot roll back using this procedure.

[Verify 0.2.0](install-0.2.0.en.md), [0.2.1](install-0.2.1.en.md), or [0.2.2](install-0.2.2.en.md), then choose **one** of the following methods.

### Use the prebuilt deb

Run this block in the verified download directory. It extracts the source for the backup tool and copies the deb under the name that tool expects. On success, your shell enters the new `LaterStep` directory. Stop if any step fails.

```bash
(
  set -eu
  test ! -e LaterStep
  tar -xf LaterStep.tar.gz
  mkdir LaterStep/target
  deb=$(awk '$2 ~ /^laterstep-session_0[.]2[.][0-9]+_amd64[.]deb$/ {print $2}' SHA256SUMS)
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

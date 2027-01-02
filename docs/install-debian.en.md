# Try LaterStep on Debian 13

[日本語](install-debian.md) · [Rebuild instructions](rebuild-debian.en.md)

**Experimental support for Debian 13 amd64 with GDM.** Use a virtual machine where you can sign back into GNOME. Take a snapshot first. Physical GPU, suspend and resume, and peripheral testing on hardware are pending.

Full development of the Debian version will begin once remote login on Ubuntu is complete and stable. There is no target date for official Debian support.

Use a Debian package you build locally. Ubuntu release packages and online updates are unsuitable for this trial. Stop and investigate any error before continuing.

## 1. Prepare and build

[Install the development packages](rebuild-debian.en.md#preparation). Use a trusted development tree whose build script supports `--debian13`. Run these commands at the root of that tree. Fetching dependencies and the authentication agent requires network access.

```bash
bash scripts/build-session.sh --debian13 &&
  bash scripts/test-session-package.sh
```

Use the following destination for your first build. When you build an update, change only `old` to `new` in the first line and run the same block. An existing directory will stop the copy.

```bash
dest="$HOME/LaterStep-old"
mkdir -m 700 "$dest" &&
  cp target/laterstep-session.deb target/laterstep-session.deb.sha256 "$dest/" &&
  (cd "$dest" && sha256sum -c laterstep-session.deb.sha256 &&
    dpkg-deb -f laterstep-session.deb Package Version Architecture X-LaterStep-Platform)
```

For both builds check for `laterstep-session`, a version ending in `+deb13`, `amd64` and `debian-13`. The checksum checks the copy only. It cannot authenticate a publisher.

## 2. Install for the first time

Run this in a GNOME terminal and review the proposed APT changes. Keep the original deb and checksum for recovery.

```bash
sudo apt-get --no-remove install "$HOME/LaterStep-old/laterstep-session.deb" &&
  sudo apt-get check && laterstep-check
```

Sign out, select your user in GDM, choose **LaterStep** from the gear menu and sign in. To return, sign out and choose **GNOME**. If the session list is stale, save your work and restart the test VM.

## 3. Update manually

Save the newer build in `LaterStep-new` as described in step 1. Complete any pending restore. Sign out of LaterStep, sign into GNOME as the same user and run the following commands. Choose a fresh rollback directory.

```bash
laterstep-update prepare "$HOME/LaterStep-old" "$HOME/LaterStep-new" "$HOME/LaterStep-rollback" &&
  sudo apt-get --no-remove install "$HOME/LaterStep-new/laterstep-session.deb" &&
  sudo apt-get check && laterstep-check
```

The rollback folder holds the previous deb, its checksum and a snapshot covering eight settings files. Save custom commands and wallpaper images separately. Sign back into LaterStep and check your settings. For another update, use the currently installed build as the old version and choose new destination and rollback directories.

## 4. Restore the previous version and settings

Return to GNOME as the same user. Install the saved package first and check its version. Review the APT prompt to confirm that LaterStep will return to the intended version.

```bash
(cd "$HOME/LaterStep-rollback" && sha256sum -c laterstep-session.deb.sha256) &&
  sudo apt-get --no-remove --allow-downgrades install "$HOME/LaterStep-rollback/laterstep-session.deb" &&
  sudo apt-get check && laterstep-check
```

Only if you want the earlier settings, run this as your regular user.

```bash
laterstep-update restore "$HOME/LaterStep-rollback" --confirm
```

The settings take effect at your next LaterStep login. The settings just before restoration are normally saved in `~/.config/laterstep/before-restore.json`. If GDM stops accepting input, avoid repeated password attempts. Save your work and restart the test VM.

## 5. Remove LaterStep

Run this from GNOME. Your settings and rollback directory remain available.

```bash
sudo apt-get remove laterstep-session && sudo apt-get check
```

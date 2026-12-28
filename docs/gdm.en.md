# Add LaterStep to Ubuntu

On Ubuntu 26.04 (amd64), you can choose **LaterStep** or your usual Ubuntu desktop each time you sign in.

## Installation

For the 0.2.0 deb, [verify and install the package](install-0.2.0.md#english). The steps below describe 0.1.0.

### 1. Build the package

Download the source archive and the three verification files from the [v0.1.0 release](https://github.com/NBE03xxx/LaterStep/releases/tag/v0.1.0). [Verify the signature and checksum](signing.md) before extracting the archive. If you have already built the deb and generated its checksum locally, skip to step 2.

Open an Ubuntu terminal and run `sudo apt update` to refresh the package list. If you need Rust and Cargo, run `sudo apt install rustc cargo`. Then install the build dependencies.

```bash
sudo apt install build-essential pkg-config libwayland-dev libxkbcommon-dev \
  libegl1-mesa-dev libgles-dev libglib2.0-dev libcairo2-dev libpango1.0-dev \
  libgdk-pixbuf-2.0-dev libseat-dev libinput-dev libudev-dev libpixman-1-dev \
  libgbm-dev libdrm-dev dpkg-dev desktop-file-utils python3 gzip
```

The build downloads `mate-polkit` through Ubuntu APT. Use an internet connection and the standard Ubuntu repositories including universe. The package includes a private authentication agent for LaterStep. You do not need to install the MATE desktop.

Run the build script in the LaterStep source folder containing `Cargo.toml`.

```bash
bash scripts/build-session.sh
```

### 2. Check and install the package

From the same folder, verify the checksum.

```bash
(cd target && sha256sum -c laterstep-session.deb.sha256)
```

Once you see `laterstep-session.deb: OK`, install the package and check the installation. Keep the recommended packages for your first installation to include Japanese input support.

```bash
sudo apt install ./target/laterstep-session.deb
laterstep-check
```

Look for **OK** next to each required item. You can add optional packages later.

### 3. Choose LaterStep at sign-in

Save your work. Signing out of Ubuntu closes this page, so take a look at the gear menu below first.

![Login screen diagram showing account selection, the gear in the bottom right and the LaterStep option](images/gdm-login.en.svg)

1. Sign out of Ubuntu and select your account on the login screen.
2. Click the gear in the bottom right and choose **LaterStep**.
3. Enter your password on the login screen and sign in.

If you cannot find the gear or LaterStep, sign in to Ubuntu and run `laterstep-check`. If the required checks pass, save your work, restart the computer and select your account again.

## Your first desktop

Tap **Super** to open the launcher. Click the search box or press `/`, then start typing an app name.

![The LaterStep launcher with the Clip in the top left and the Dock on the right](images/desktop.en.png)

Click the mixer at the top right to adjust the volume or brightness. You can also right-click the desktop and choose **Control Center**.

[Learn about pins and windows](quickstart.en.md) · [Image credits](images/README.md)

## Return to Ubuntu

Save your work and choose **Power → Sign Out** in Control Center. Confirm **Sign Out**, select your account on the login screen and choose **Ubuntu** from the gear menu.

## Update

Keep the previous deb and checksum elsewhere before rebuilding. See [backup and rollback](update.md#english) to save your settings as well.

To update LaterStep, repeat steps 1 and 2 with the new source, then sign out and back in. If you already have the recommended packages, you can use the following command for the installation in step 2.

```bash
sudo apt install --no-install-recommends ./target/laterstep-session.deb
```

### Restart after a system update

When GNOME Software requests a restart, LaterStep asks you to confirm. Save your work and choose **Restart**, or choose **Cancel** to postpone it.

## Remove LaterStep

Return to Ubuntu and run the following command in a terminal.

```bash
sudo apt remove laterstep-session
```

This removes LaterStep from the login screen and keeps your personal settings and logs.

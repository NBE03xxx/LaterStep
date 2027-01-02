# Add LaterStep to Ubuntu

[日本語](gdm.md) · [Debian 13 trial](install-debian.en.md)

[0.4.6 installation](install-0.4.6.en.md) · [0.4.7 installation (unreleased)](install-0.4.7.en.md)

On Ubuntu 26.04 (amd64), you can choose **LaterStep** or your usual Ubuntu desktop each time you sign in.

## Installation

Use the guide for the version you downloaded ([0.2.3](install-0.2.3.en.md), [0.2.4](install-0.2.4.en.md), [0.2.5](install-0.2.5.en.md), [0.2.6](install-0.2.6.en.md), [0.2.7](install-0.2.7.en.md), [0.2.8](install-0.2.8.en.md), [0.2.9](install-0.2.9.en.md), [0.2.10](install-0.2.10.en.md), [0.3.0](install-0.3.0.en.md), [0.3.1](install-0.3.1.en.md), [0.3.2](install-0.3.2.en.md), [0.3.3](install-0.3.3.en.md), [0.3.4](install-0.3.4.en.md), [0.4.0](install-0.4.0.en.md), [0.4.1](install-0.4.1.en.md), [0.4.2](install-0.4.2.en.md), [0.4.3](install-0.4.3.en.md), [0.4.4](install-0.4.4.en.md), [0.4.5](install-0.4.5.en.md), [0.4.6](install-0.4.6.en.md), or [0.4.7 (unreleased)](install-0.4.7.en.md)) to verify the signature and files. We recommend the prebuilt deb. To build your own package, follow the steps below after verification. To rebuild the executable from source, use the [rebuild kit](rebuild.en.md).

For earlier releases, use the guide for [0.2.2](install-0.2.2.en.md), [0.2.1](install-0.2.1.en.md) or [0.2.0](install-0.2.0.en.md).

For 0.1.0, follow the [archived instructions](https://github.com/NBE03xxx/LaterStep/blob/v0.1.0/docs/gdm.en.md#installation).

## Build from source

In the verified download directory, extract `LaterStep.tar.gz` into a new folder. Run the following commands only if each preceding command succeeds.

```bash
mkdir build-laterstep && tar -xzf LaterStep.tar.gz -C build-laterstep && cd build-laterstep/LaterStep
```

### Build dependencies

Open an Ubuntu terminal and run `sudo apt update` to refresh the package list. If you need Rust and Cargo, run `sudo apt install rustc cargo`. Then install the build dependencies.

```bash
sudo apt install build-essential pkg-config libwayland-dev libxkbcommon-dev \
  libegl1-mesa-dev libgles-dev libglib2.0-dev libcairo2-dev libpango1.0-dev \
  libgdk-pixbuf-2.0-dev libseat-dev libinput-dev libudev-dev libpixman-1-dev \
  libgbm-dev libdrm-dev libeis-dev dpkg-dev desktop-file-utils python3 gzip
```

The build downloads `mate-polkit` through Ubuntu APT. Use an internet connection and the standard Ubuntu repositories including universe. The package includes a private authentication agent for LaterStep. You do not need to install the MATE desktop.

Run the build script in the LaterStep source folder containing `Cargo.toml`.

```bash
bash scripts/build-session.sh
```

### Install the locally built deb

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

## Choose LaterStep at sign-in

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

[Learn about pins and windows](quickstart.en.md) · [Image credits](images/README.en.md)

## Return to Ubuntu

Save your work and choose **Power → Sign Out** in Control Center. Confirm **Sign Out**, select your account on the login screen and choose **Ubuntu** from the gear menu.

## Update

You can [upgrade while working](update.en.md) between signed 0.2.x distribution packages. The updater backs up the previous package and settings automatically. Sign out and back in when convenient.

### Restart after a system update

When GNOME Software requests a restart, LaterStep asks you to confirm. Save your work and choose **Restart**, or choose **Cancel** to postpone it.

## Remove LaterStep

Return to Ubuntu and run the following command in a terminal.

```bash
sudo apt remove laterstep-session
```

This removes LaterStep from the login screen and keeps your personal settings and logs.

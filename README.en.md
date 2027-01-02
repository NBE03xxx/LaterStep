# LaterStep

[日本語](README.md) · [Quick start](docs/quickstart.en.md) · [Installation](docs/gdm.en.md#installation)

LaterStep is a lightweight Wayland desktop inspired by Window Maker, built with Rust and Smithay. You can run Wayland apps and use X11 apps through XWayland.

![LaterStep with the Clip at the top left, the Dock on the right and the application launcher in the center](docs/images/desktop.en.png)

Press **Super** to browse apps. Click the search field or press `/` to search by name.

Pin everyday apps to the **Dock**. Drag a pin to the **Clip** to keep it on just one workspace.

Right-click the desktop to switch workspaces or open the Control Center to customize colors and icon placement.

![The desktop menu in light mode](docs/images/system-menu.en.png)

Right-click the desktop and choose **Help** to read the offline guide. In Desktop Settings, press **F1** for help with the current page.

## Get started

On Ubuntu 26.04 LTS (amd64), [verify and install the 0.4.7 deb or build from source](docs/install-0.4.7.en.md). At the GDM login screen, select your account and choose **LaterStep** from the gear menu.

[Debian 13 experimental installation guide](docs/install-debian.en.md)

## Remote Access

On Ubuntu, [manage the optional package](docs/update.en.md#remote-access-packages) in **Desktop Settings → Other → Remote Access**. After installing it, sign out and back in, then choose a quality setting under [Desktop Sharing](docs/remote-access.en.md) and open the connection instructions. Start SSH forwarding on the client, then start listening on the host. The host approves each connection to view the signed-in desktop or control apps. Remote wake and remote login are goals for 0.5.0 and later.

[MIT license](LICENSE) · [Smithay](third_party/Smithay-MIT.txt) · [Release notes](docs/notes-0.4.7.en.md) · [Changelog](CHANGELOG.en.md) · [Image credits](docs/images/README.en.md) · [Rebuild guide](docs/rebuild.en.md) · [DockApp development](docs/dockapp-api.en.md)

# Getting started with LaterStep

[日本語](quickstart.ja.md)

On the Ubuntu 26.04 login screen, select your account. Click the gear in the bottom right, choose **LaterStep** and sign in.

Right-click the desktop and choose **Help** to read the offline guide. In Desktop Settings, press **F1** for help with the current page. You can also press **F1** in Pin Properties. Search the guide or switch languages at the top of the page.

## Open an app

Tap **Super** to open the launcher. Click the search box or press `/` and type part of an app name. Use the arrow keys to select an app and **Enter** to open it. Press **Esc** to close the launcher.

If you remember what the app does but not its name, right-click the desktop and choose **Applications** to browse by category.

![Default layout with the Clip at the top left, the mixer and Dock on the right and running windows at the bottom](quickstart.en.svg)

## Pin your favorite apps

- **On every workspace** — Right-click an app in the launcher and choose **Add to Dock**, or drag it to the Dock on the right.
- **On this workspace** — Drag a pin from its center on the Dock to the Clip in the top left. Drag it back to make it available everywhere.
- **Already running** — Drag the window icon at the bottom of the screen to the Dock or Clip.

Drag the center of a pin onto another pin to swap just those two. Drop it on a free slot to move it. To undo the last move or swap once, right-click an app pin and choose **Undo Last Pin Move**.

If the app is already pinned at the destination, both pins keep their settings. To remove one, right-click that pin, choose the unpin option and confirm.

## Switch workspaces and windows

Right-click the desktop and choose a workspace number. Select the workspace name to see the full list.

| Action | Shortcut |
|---|---|
| Open the desktop menu | Super+F10 |
| Open the window menu | Alt+Space |
| Minimize a window | Alt+F9 |
| Maximize a window or restore its size | Alt+F10 |
| Show the desktop or bring the windows back | Super+D |

Use ↑ and ↓ to move through a menu, Home and End to jump to the first and last items, and Enter to select. Press → to open a submenu or ← or Esc to go back.

## Adjust sound and appearance

Click the **mixer** at the top right to open Control Center. You can also right-click the desktop and choose **Control Center**.

- **Volume and brightness** — Drag a slider and release to apply. Press Esc while dragging to cancel. You can also enter a volume level under **Sound & Display**.
- **Colors and layout** — Open **Desktop Settings**. Choose **Dark** or **Light** under **Appearance** to change the desktop and the settings window together.
- **Title bars** — Under **Window Decorations**, choose **LaterStep + app** for a supported GTK 4 app. Save, sign out and sign back in, then open the app from LaterStep.

Right-click the mixer and choose **Manage Dock** to collapse the Dock, add a DockApp or unpin the mixer. Click the clock to open the calendar. Use the wheel or the arrows to change months.

## Lock the screen or sign out

Press **Alt+Shift+L** to lock. Enter your password only when the lock screen is visible. If the authentication screen disappears, try the shortcut again.

Save your work and click the mixer to open Control Center. Choose **Power** at the bottom, select **Sign Out** in the lower right, then confirm. To return to Ubuntu, choose **Ubuntu** from the gear menu on the login screen.

## If you have trouble signing in

Sign in to Ubuntu and run `laterstep-check` in a terminal. If the required checks pass but the gear or LaterStep is missing, save your work, restart the computer and select your account again.

Choose optional packages according to the features you use. Japanese input uses IBus and Mozc. Session logs normally live in `~/.local/state/laterstep/session-*.log`. Start LaterStep from the login screen as a regular user.

## Update or remove LaterStep

Follow the [update instructions](update.en.md) to back up your package and settings, install the new version and sign in again.

To remove LaterStep, return to Ubuntu and run `sudo apt remove laterstep-session`. Your settings normally remain in `~/.config/laterstep`.

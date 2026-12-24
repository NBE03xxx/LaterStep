# Getting started with LaterStep

This local test build targets GDM on Ubuntu 26.04. Save your work and log out. Select your account, choose LaterStep from the gear menu and sign in. Start the session from the login screen. Desktop menus follow the session language and support Japanese and English.

If the gear menu or LaterStep is missing after installation, run laterstep-check in Ubuntu. If all required checks pass, save your work, restart the computer and select your account again at the login screen.

## Everyday controls

- Tap Super to open the launcher. Click the search field or press `/` to start typing an app name, select it with the arrow keys and press Enter to launch. Escape closes the launcher. Right-click and choose Add to Dock or drag an app to the Dock.
- Right-click the desktop or press Super+F10. Browse Applications by category or choose Search Apps. Use Up, Down, Home and End to select, Enter to activate, Right to open a submenu, and Left or Escape to go back.
- Right-click the mixer and choose Manage Dock to collapse the Dock, add a DockApp or unpin the mixer. Click the clock to see the calendar. Use the wheel or the arrows to change months.
- On the desktop menu, select a workspace number or click the workspace name for the list. More includes the editor, window cycling, Show Desktop and settings.
- In Control Center, select a category on the left. Release the volume or brightness slider to apply, or press Esc while dragging to cancel. Sound & Display also offers numeric volume entry.
- Open Control Center (コントロールセンター) from that menu or the mixer at the top right. Choose Desktop Settings (デスクトップ設定) for appearance and layout.
- In Appearance, choose Dark or Light. The entire settings window follows this choice. In Window Decorations, choose LaterStep + app for a supported GTK 4 app. Save and sign in again, then launch it from LaterStep to see the shared title bar.
- Drag a running application icon from the bottom to the Dock on the right for all workspaces or to the Clip at the top left for this workspace. Right-click a pin to remove it after confirmation.
- Alt+Space opens the window menu. Alt+F9 minimizes, Alt+F10 toggles maximization and Super+D shows or restores the desktop.
- Alt+Shift+L locks the screen. Enter your password only on the lock screen. If the authentication screen disappears, try the same shortcut again.
- Save your work. In Control Center, choose Power (電源), then Sign Out (ログアウト) and confirm. Select Ubuntu in the gear menu to return to your usual desktop.

## Check, update or remove

Run laterstep-check in a terminal to check installation integrity and optional packages. Missing optional components do not fail the basic check. Japanese input requires IBus and Mozc.

If login fails, select Ubuntu and run laterstep-check there. Session logs normally live in ~/.local/state/laterstep/session-*.log. Never start LaterStep as root.

Run sudo apt install ./laterstep-session.deb from the directory containing the update and sign in again. To remove LaterStep, return to Ubuntu and run sudo apt remove laterstep-session. Personal preferences normally remain in ~/.config/laterstep.

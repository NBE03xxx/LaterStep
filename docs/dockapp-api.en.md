# External DockApps

[日本語](dockapp-api.md)

From 0.2.1, choose **Color Picker** in **Add DockApp…** to pick colors without copying the examples. Existing external pickers still work. The counter remains an external sample.

Only add programs you trust. External DockApps run with your user privileges, including access to files and the network. The API does not sandbox them. Adding a pin and enabling automatic startup are separate choices.

## Try the samples

From the source directory in a desktop terminal, run the preview in a temporary window.

```bash
bash scripts/menu-preview.sh external
```

Click the color picker below the mixer, then click the desired pixel. Esc or right-click cancels. The preview uses its own clipboard. Click the counter once to start it and again to count. Press Enter in the terminal to restart the preview and check that the count persists. Press Enter again to finish.

## Add the samples to your Dock

The [Python picker](../examples/dockapps/eyedropper/picker.py) uses Python 3.11 or later, Pycairo, PyGObject and Rsvg 2.0. On Ubuntu, install `python3-cairo`, `python3-gi` and `gir1.2-rsvg-2.0`. The [Rust counter](../examples/dockapps/counter/main.rs) requires `rustc`. Run the following from the source directory. Existing folders are skipped.

```bash
base="${XDG_DATA_HOME:-$HOME/.local/share}/laterstep/dockapps"
mkdir -p "$base"
if mkdir "$base/eyedropper"; then
    cp examples/dockapps/eyedropper/* "$base/eyedropper/"
fi
if mkdir "$base/counter"; then
    cp examples/dockapps/counter/* "$base/counter/"
    rustc --edition=2021 "$base/counter/main.rs" -o "$base/counter/counter"
fi
```

Right-click the mixer and open Dock management to add a DockApp. Choose Color Picker or Click Counter, review the command and save. Click the center of a pin to start it or drag it to an empty Clip cell. Right-click to stop or unpin it. Confirming removal leaves the program and its settings on disk.

## Registration

Use one directory per ID under the sample base path. Start with an ASCII letter or digit and use up to 64 ASCII letters, digits, periods, hyphens or underscores. Avoid symlinks for the directory and [dockapp.toml](../examples/dockapps/eyedropper/dockapp.toml).

```toml
[DockApp]
API = 1
Name = "Color Picker"
Version = "1.0"
Exec = "/usr/bin/python3 -I picker.py"
Icon = "pipette.svg"

[Permissions]
PickColor = true
```

Use UTF-8, up to 16 KiB. API, Name and Exec are required. Version is descriptive. Exec splits quoted arguments in the app directory without shell expansion. Use `./counter` for a local executable. Icon can name an SVG, PNG, JPG or XPM in that directory. Omit Permissions for ordinary clicks. API 1 supports only PickColor.

## Drawing and input

Each pin has a process with `LATERSTEP_DOCKAPP_API=1`. Write 60×60 pixels in row order from the top left, four bytes per pixel (blue, green, red, unused). Flush each 14,400-byte frame. Do not write headers or logs to stdout.

```python
import sys

def paint(rgb):
    sys.stdout.buffer.write(bytes([*rgb[::-1], 0]) * 3600)
    sys.stdout.buffer.flush()

paint((35, 65, 80))
for line in sys.stdin:
    if line.startswith("CLICK "):
        _, x, y = line.split()
        paint((int(x) * 4, int(y) * 4, 150))
```

Each stdin line contains either a click such as `CLICK 27 36` (coordinates 0–59) or a confirmed selection such as `COLOR #CE802A`. Click a PickColor pin to start picking. LaterStep magnifies a 9×9 area and copies the center color. The app receives only the color. Canceling, locking or changing the display layout aborts selection.

## Settings and troubleshooting

Save changes in `LATERSTEP_DOCKAPP_CONFIG`, normally `~/.config/laterstep/dockapps/<ID>/`. Pins sharing an ID share settings. Send the first frame within eight seconds. Update on demand at up to about 20 frames per second. Input may be dropped if the app stalls. LaterStep sends SIGTERM to the process group and SIGKILL after about 0.3 seconds if necessary.

If an app is missing, check the ID, TOML, API, permissions and icon, then reopen the list. If startup fails, check executable permissions, dependencies and frame size. After editing the registration file, select the app again in pin settings and save. LaterStep checks the registration file’s hash at startup. This check does not cover the executable or its dependencies.

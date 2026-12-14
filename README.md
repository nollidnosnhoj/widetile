Disclaimer: This program is 100% vibe-coded. I have not looked at the code, nor I will ever look at the code. Use at your own risk.

---

<img src="assets/icon.svg" width="64" height="64" alt="">

# WideTile

WideTile is an automatic tiling window manager for Windows, tuned for ultrawide displays. It tiles windows within each monitor’s available work area and works on standard 16∶9 displays too. The default layout keeps your main window centered at half width, even when it’s the only window. New windows alternate between the left and right stacks. The taskbar stays accessible.

```text
┌────────────┬────────────────────────┬────────────┐
│     2      │                        │     3      │
├────────────┤       1 · Master       ├────────────┤
│     4      │                        │     5      │
└────────────┴────────────────────────┴────────────┘
```

[Settings](#configuration) · [Controls](#controls) · [Layouts](#layouts-and-workspaces) · [Ignore list](#ignore-entire-applications) · [Window rules](#discover-windows-and-create-rules) · [Troubleshooting](#troubleshooting)

## First run

If you have the portable x64 build, extract it and open PowerShell in its directory. To build from source, install stable Rust with the Windows MSVC toolchain, Visual Studio C++ Build Tools and a Windows SDK. Run these commands from the repository root.

```powershell
cargo build --release --locked
Set-Location .\target\release
```

From the directory containing `widetile.exe`, create the configuration, inspect your desktop and start the tray application paused.

```powershell
.\widetile.exe init
.\widetile.exe windows
.\widetile.exe processes
.\widetile.exe start --paused
.\widetile.exe status
```

When you’re ready to tile existing windows, right-click the tray icon and choose **Resume**, or run

```powershell
.\widetile.exe resume
```

Use `start` for automatic tiling on launch. The tray menu also lets you pause, reload the configuration or exit. **Ctrl+Alt+Shift+Escape** exits by default. You can also run `.\widetile.exe stop`.

## Configuration

Right-click the WideTile tray icon and choose **Settings...**. You can also open the editor while the manager is stopped.

```powershell
.\widetile.exe settings
```

- **General** controls startup, focus behavior and the number of workspaces per monitor.
- **Appearance** and **Layouts** preview five windows on a sample 5120 × 1440 desktop. The preview uses the default layout and ignores workspace overrides.
- **Workspaces** lets you name a workspace and override its layout or master settings.
- **Shortcuts** lets you search for an action or select **Disabled**. To move a shortcut, disable the old combination, add the new one and choose its action.
- **Window rules** matches windows by process, title or class. Use the arrows to change priority. **Add default rules** appends missing Windows utility rules.
- **Ignored apps** lists one executable per line. The defaults cover Windows shell dialogs and overlays.

**Save changes** validates your edits and writes them to the active configuration. The running manager reloads the file automatically. If the manager is stopped, it applies the settings, including Windows startup registration, on its next run. **Reload** reads the file again. If another editor changed the file, reload before saving to avoid overwriting those changes.

### Editing TOML directly

New installs use `%APPDATA%\WideTile\config.toml`. If you’re upgrading from WinWideMan and the WideTile folder does not exist yet, WideTile uses your existing `%APPDATA%\WinWideMan` folder for configuration, session state and logs. The [bundled example](config.toml) lists defaults and can be used as a template. `init` prints the active configuration path and preserves existing settings. To edit and validate your configuration in PowerShell, run

```powershell
$configPath = .\widetile.exe init
notepad $configPath
.\widetile.exe check
```

Saving the file triggers a reload. Invalid edits leave the last working configuration active. Set `start_with_windows = true` in the general section to register the current executable under the current user's Run key. Keep the executable in a stable location. Set this option back to false before removing it.

## Controls

| Default shortcut | Action |
| --- | --- |
| Alt + H / J / K / L | Focus left / down / up / right |
| Alt + Shift + H / J / K / L | Swap with a neighboring tile |
| Alt + Ctrl + H / J / K / L | Narrow / grow taller / grow shorter / widen |
| Alt + Enter | Promote the focused tile to master |
| Alt + M | Cycle center, right and left master positions |
| Alt + [ or ] | Decrease or increase the number of master windows |
| Alt + / | Cycle master, dwindle and columns |
| Alt + Space | Toggle floating for a normal window |
| Alt + F | Toggle work-area monocle |
| Alt + Shift + F | Toggle centered monocle, 16∶9 by default |
| Alt + 1–9 | Switch workspace on the focused monitor |
| Alt + Shift + 1–9 | Send the focused window to another workspace |
| Alt + Numpad 1–9 | Reposition a floating or borderless window |
| Alt + Shift + P | Pause or resume |
| Alt + Shift + R | Reload configuration |
| Ctrl + Alt + Shift + Escape | Exit and reveal managed windows |

With Num Lock on, 7/8/9 anchor to the top, 4/5/6 to the middle, and 1/2/3 to the bottom. The center key is 5. Anchoring preserves size and uses the monitor work area. Oversized windows can extend outside that area.

In `[keybindings]`, put the quoted shortcut on the left and the action on the right.

```toml
[keybindings]
"Alt+Enter" = "promote_master"
"Alt+Space" = "toggle_float"
"Alt+3" = "workspace_switch_3"
"Alt+Shift+3" = "workspace_send_3"
```

Omitted shortcuts keep their defaults. To move floating to Alt+Shift+T, set `"Alt+Space" = ""` and add `"Alt+Shift+T" = "toggle_float"`. Leave both assigned if you want both shortcuts to work. The `bindings` command and its JSON output use the same shortcut-first order.

Use Alt, Ctrl, Shift or Win plus a letter, digit, function key, numpad digit, arrow or one of the named keys in the template. Alt+Space can conflict with application launchers. Alt+Tab stays native.

Drag a title bar over another tile to swap. Hold Shift when starting or finishing a drag to float. Drag across monitors to transfer a window, or drag an edge to change the layout proportions. Set `focus_follows_mouse` or `mouse_follows_focus` independently in `[general]`. Both default to false.

## Layouts and workspaces

- **Master** uses a primary stack and one or two secondary stacks. At 5120 × 1440 with zero gaps, a centered 50% master leaves 1280 pixels per side. The first secondary opens on the left by default. Left and right masters use all available width when alone.
- **Dwindle** splits the previously focused tile along its longest dimension. The split tree keeps its shape when windows are minimized and restored.
- **Columns** distributes windows from left to right, then starts the next row. Each column uses its available height. The default limit is three columns.
- **Monocle** temporarily hides the other tiles in a workspace. Toggle the same shortcut to bring them back. Floating windows stay accessible.

If the centered master leaves the side stacks too narrow on your monitor, use **Alt + M** to move the master to one side or **Alt + /** to try Dwindle.

Example overrides for a 32∶9 display follow. Edit existing sections in the generated file to avoid duplicate TOML tables.

```toml
[layout.master]
position = "center"
width = "50%"
master_count = 1
first_side = "left"
new_window_as_master = false

[[workspaces]]
id = 2
name = "Communication"
layout = "columns"

[[workspaces]]
id = 3
name = "Development"
layout = "master"
position = "right"
width = "2560px"
master_count = 2
```

Widths accept a percentage of the work area after outer gaps, physical pixels, or an aspect ratio like `"16:9"` computed from the usable height. Windows may enforce their own minimum sizes. WideTile avoids repeated resize attempts for a rejected target.

Each monitor has its own set of one to nine workspaces, configured with `general.workspaces`. They are independent of Windows Virtual Desktops. WideTile hides inactive workspaces. Minimized windows keep a place in the order and reclaim it when restored. If a master closes, the next eligible tile moves up.

## Ignore entire applications

Use **Settings → Ignored apps** or edit `ignore_apps` in the existing `[general]` section. Use the executable names shown by `widetile processes`. For example, this configuration leaves Discord and Steam unmanaged.

```toml
[general]
ignore_apps = ["Discord.exe", "steam.exe"]
```

Matching uses the complete executable name and ignores capitalization. The list takes priority over all `[[rules]]`. Ignored windows keep their size and position, stay visible across WideTile workspaces, and are excluded from window actions. Adding an app while WideTile is running also reveals any of its windows hidden by WideTile. Both `windows` and `inspect` report `ignored by app list`.

Your array replaces the defaults. Add entries to the existing array to keep them, or set `ignore_apps = []` to clear the list. For a single popup, use a window rule with `action = "ignore"` and a title or class match.

The bundled list covers Windows shell dialogs and overlays, including file and print pickers and the screen capture overlay. The executable names were checked against installed Windows components and [Microsoft’s documentation for Windows Search](https://learn.microsoft.com/en-us/troubleshoot/windows-client/shell-experience/fix-problems-in-windows-search). Snipping Tool has a separate floating rule.

An upgrade preserves any `ignore_apps` array already in your configuration. Remove that setting to inherit the bundled list, or edit your array to keep your own exclusions.

## Discover windows and create rules

The initial configuration floats Task Manager, Resource Monitor, Windows Settings, Calculator, Snipping Tool, Volume Mixer, Character Map, Magnifier and On-Screen Keyboard. Each keeps its own size and position. The rules match executable names, so a browser tab with the same title stays tiled.

Edit rules in **Settings → Window rules** or use one `[[rules]]` entry per rule. The first match wins, so put specific rules first. **Add default rules** appends missing utility rules after your existing rules. It preserves any rule that already covers the entire executable. To apply a rule to an ignored app, remove it from **Ignored apps**.

A custom rule list replaces the defaults. To disable all rules in TOML, remove all `[[rules]]` entries and put `rules = []` at the top of the file before any table headers.

Use the CLI to find the executable, title, class, window handle (HWND) and reason a window is managed or excluded. Listing commands work while the manager is stopped. A process may own many windows or none.

```powershell
.\widetile.exe processes firefox
.\widetile.exe windows bitwarden
.\widetile.exe windows --json | ConvertFrom-Json | Select-Object hwnd, process, title, class, reason
.\widetile.exe inspect 123456
```

Replace the example handle with one from `windows`. To capture a transient title, run the filtered list while the prompt is open. Use the following examples to add or edit rules in the active configuration. Adapt the first pattern to your browser and the exact prompt title.

```toml
[[rules]]
process = "firefox.exe"
title = "(?i)^Bitwarden"
action = "float"
position = "center"
sticky = true

[[rules]]
process = "Code.exe"
workspace = 1
action = "tile"
master = true

[[rules]]
process = "Discord.exe"
workspace = 2

[[rules]]
process = "CalculatorApp.exe"
action = "float"
position = "top-right"
width = 400
height = 600

[[rules]]
process = "game.exe"
action = "ignore"
```

The first matching rule wins. All supplied match fields must agree. Process names are exact and case-insensitive unless prefixed with `re:`. Title and class use Rust regular expressions. Use `(?i)` for case-insensitive matching. A broad title pattern can match a normal browser tab.

A title-change event can float a previously tiled window. Floating rules default to sticky, so a subsequent title change leaves the popup floating. Use `sticky = false` to reevaluate and retile when the match ends. A manual toggle overrides the automatic float decision for that window. Rules are reevaluated on configuration reload. Use `x` and `y` for pixel offsets from the work area's top-left corner, or `position` for a named anchor such as `bottom-left`.

Fullscreen, maximized, minimized, cloaked and system windows are excluded from automatic positioning. Borderless windows, dialogs, owned windows and fixed-size windows stay out of tiling. A borderless window can be positioned explicitly while retaining its size. Use `ignore` to exclude an application from all WideTile controls.

## CLI and recovery

```powershell
.\widetile.exe status --json
.\widetile.exe bindings
.\widetile.exe action layout dwindle
.\widetile.exe action master-position center
.\widetile.exe action workspace-switch 3
.\widetile.exe action workspace-send 2
.\widetile.exe action toggle-float
.\widetile.exe action move center
.\widetile.exe action --help
.\widetile.exe help
```

Use `action workspace-switch 3` to switch to workspace 3 and `action workspace-send 3` to send the focused window there without switching. The matching TOML actions are `workspace_switch_3` and `workspace_send_3`. You can also write `"workspace-switch 3"` and `"workspace-send 3"` in TOML. The CLI accepts `action toggle-float` for `toggle_float`. Manager controls such as `pause`, `resume`, `reload` and `stop` remain available at the top level.

Actions target the current foreground window or monitor. When run from a terminal that window may be the terminal itself. Use global shortcuts for direct control. Windows can restrict focus changes and management of elevated applications.

A separate recovery process waits for the manager to exit and reveals windows it marked as hidden. If both processes are terminated, run `widetile recover` while the manager is stopped. A normal exit also attempts to restore original window rectangles. The `state.json` file next to your active `config.toml` stores workspace assignments and layout proportions. Restoration uses live handles and unambiguous application/class matches. It does not launch applications. Stop the manager and rename the state file to reset remembered layouts.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| The tray icon is missing or unresponsive | Run `.\widetile.exe status`. If the manager is running, you can still use `pause`, `resume`, `reload` and `stop` from the CLI. |
| A shortcut does nothing | Check `last-error.txt` next to your active `config.toml` for shortcuts Windows could not register. Choose another combination in `[keybindings]`. |
| A window stays out of the layout | Find its handle with `.\widetile.exe windows`, then run `.\widetile.exe inspect <HWND>` and check `reason` and `rule`. |
| Changes to the configuration have no effect | Run `.\widetile.exe check` to validate the active file. Check `last-error.txt` for reload errors. |

For live diagnostics, stop the tray application and run `.\widetile.exe run` in a terminal.

## Development

The settings window uses [GPUI](https://gpui.rs/) through [GPUI Kit](https://gpui-kit.com/). The tray starts the editor in a separate process using the same executable. Regular tests include a headless GPUI interaction test that writes to a temporary directory.

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The Windows integration test shares the manager’s single-instance lock. Run it in an interactive Windows session with WideTile and any older WinWideMan instance stopped.

```powershell
cargo test --locked --test desktop -- --ignored --nocapture
```

The test creates a private desktop with test windows and a temporary configuration. It opens and closes the native settings window and exercises sent and posted tray clicks, custom hotkeys, layout changes, application exclusions, late title matching, configuration reload, workspace switching and recovery after normal exit or forced termination. It never switches the input desktop.

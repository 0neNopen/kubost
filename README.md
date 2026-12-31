<p align="center"><img src="assets/kubost-logo.svg" width="92" alt="Kubost"></p>

# Kubost

Kubost sits flush against the top of your primary Windows 11 display. A centered clock and the **Horizon Power Edge** show time and charge while you work. With playback active, a miniature cover and three moving bars take their place.

Meet **Kubo**, the living isometric cube in the app icon and the default **Prism** style. The paired visors also identify Kubost in its shield logo, adaptive tray icon and Control Panel. Kubo unfolds from the bezel at startup, hops, blinks twice and looks around. After ten seconds without input, Kubo returns for a curious glance, a hopping quarter turn or a double blink. The two visors turn with the cube’s faces. After three minutes of stillness, Kubo settles down to sleep. Move the mouse or type to bring the clock back.

The same faceted mark appears in the tray and Control Panel. Choose **Orbit** for three moving orbs, **Silk** for a traveling wave or **Minimal** to keep the clock.

The **Horizon Power Edge** forms a **Beveled Diving Ribbon** along the lower rim. The two tapered tips travel equally far from the center and wrap up both corners at full charge. The edge turns emerald on connection or at full charge. On battery power, it pulses amber below 20% and coral at 10% or less. When Kubo is visible, a charging sweep brings a quick smile and an emerald crown. Low charge warms the crown and lowers the visors. Five small ticks show charge in the expanded header. The notch omits percentage text in both views. Find the exact reading under **Control Panel → Appearance**.

Hover for 120 ms by default or click to open the panel. Moving away closes it. A file drag opens **Shelf** immediately.

| Action | Result |
| --- | --- |
| Drop local files | Keep up to 64 path references. Persistence is on by default. Scroll through four cards at a time with the wheel. |
| Click an unselected card or right-click a card | Open the file or reveal it in Explorer. |
| Click a checkbox or Ctrl+click | Toggle a card. **Select all** includes cards outside the visible row. **Deselect** or Escape clears the selection. |
| Drag a selected card | Offer all selected files to another app in a single OLE drag. Dragging an unselected card offers just that file. |
| Click ×, Remove or Clear all | Forget one reference, the selection or the entire shelf. Confirm within three seconds for multiple entries. Source files stay in place. |
| Open Music | View the current Windows media session and use previous, play/pause and next. Artwork, seeking information and available commands depend on the player. |
| Click the gear | Open the Kubost Control Panel. The tray offers the same shortcut. |
| Left-click the tray icon | Toggle visibility. Right-click for the full menu, including Reload Config and Exit. |

## Kubost Control Panel

| Page | What you can do |
| --- | --- |
| General | Set startup, scale, fullscreen hiding and hover delay. Click reset twice to restore defaults. |
| Appearance | Choose Prism, Orbit, Silk or Minimal. Replay Kubo or another motif in the live preview, set idle delay, switch power animations on or off and check exact charge. |
| Music | Toggle album color and see the current Windows track and artist. |
| Shelf | Choose persistence, see the pinned count, clear the list with confirmation or open the configuration folder. |
| About | Check the version, native technology and license, or open `config.toml`. |

## Build and run

Use stable Rust with the Windows MSVC toolchain, Visual Studio C++ build tools and a Windows SDK. The SDK resource compiler embeds the executable icon when available. A missing compiler leaves the runtime icons available.

```powershell
cargo build --release --offline --target-dir target/phase1-release
.\target\phase1-release\release\kubost.exe
```

Offline builds require the crates in `Cargo.lock` to be present in the local Cargo cache. To populate a fresh cache on a connected build machine, run `cargo fetch --locked` once. Kubost itself runs offline. Its UI uses Rust, Win32, DirectComposition, Direct2D, DirectWrite and Taffy.

## Local data

Settings are stored in `%APPDATA%\kubost\config.toml`. The defaults are shown below.

```toml
idle_style = "prism"
idle_delay_secs = 10
scale_percent = 100
hide_in_fullscreen = true
dynamic_album_color = true
hover_delay_ms = 120
power_animations = true
persist_shelf = true
```

Use `prism`, `orbit`, `silk` or `minimal`. Choose a delay of 5, 10, 20 or 30 seconds and a scale of 90, 100, 115 or 130 percent. Hover delays are 80, 120 or 220 ms. Turning off power animations leaves the curved gauge visible. Changes apply immediately. After editing the file manually, choose **Reload Config** in the tray.

`%APPDATA%\kubost\shelf.json` holds file paths when persistence is on. Turning persistence off removes this saved list and keeps the current files available until exit. Turning it back on saves the current list. Kubost stores no file payloads. Selection lasts only for the current session. Missing paths are pruned on reload, while Shelf is open and before a drag. Browser downloads must already expose a filesystem path through OLE. Virtual or remote items supplied only as data streams cannot go on the shelf.

**Start with Windows** is off by default. Its source of truth is the per-user Run value named `Kubost`. To uninstall, turn it off, exit from the tray and remove the executable. Remove the Kubost data directory if you also want to discard preferences and references.

## Project guide

- [Agent guide](AGENTS.md)
- [Product behavior](docs/PRD.md)
- [Architecture and lifetimes](docs/ARCHITECTURE.md)
- [Visual design and motion](docs/DESIGN_SYSTEM.md)
- [Implementation and validation](docs/IMPLEMENTATION_PLAN.md)
- [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changes](CHANGELOG.md) · [MIT license](LICENSE)

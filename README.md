<p align="center"><img src="assets/kubost-logo.svg" width="92" alt="Kubost"></p>

# Kubost 1.1.0

Kubost sits flush against the top of your primary Windows 11 display. Check the time and battery while working, hover to reach your files and music, or let it shrink out of the way of maximized tabs.

**Stealth Bezel Sliver** reduces the notch to an 11 DIP lip above maximized apps. The battery ribbon stays visible. Three tiny pulses indicate playback. Click or hover on the lip to expand it. Drag a file there to open Shelf immediately. Fullscreen apps can still hide the notch completely.

**Kubo** is the living cube in the app icon. At launch Kubo unfolds, hops, blinks twice and looks around. After ten seconds without input, Kubo returns for occasional gestures. After three minutes, Kubo settles into sleep with drifting geometric letters. The crown warms late at night. Move the mouse or type to bring the clock back. The former style picker has been retired.

During playback the cover, clock, equalizer and charge ribbon share a compact 208 DIP notch. At rest Kubo wears headphones and nods when the track changes. With a timed line available, the notch widens to show the line alongside the clock. Open Music for the current and next lines.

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
| General | Set startup, scale, automatic shrinking, fullscreen hiding and hover delay. Click reset twice to restore defaults. |
| Appearance | Replay Kubo’s wake, headphones and sleep scenes. Set idle delay, switch power animations on or off and check exact charge. |
| Music | See the current session and control album color, synced lyrics and online cover fallback. |
| Shelf | Choose persistence, see the pinned count, clear the list with confirmation or open the configuration folder. |
| About | Check the version, native technology and license, or open `config.toml`. |

## Music and privacy

Local playback controls use Windows media sessions. Kubost rechecks thumbnail bytes when metadata changes, retries stale art twice and filters app icons. A music note stands in for missing or rejected art.

- **Real-time synced lyrics** starts **off**. Enable it to look up the track and artist through LRCLIB, including duration when available. Lyrics need a usable Windows timeline and a matching timed result.
- **Online album art fallback** starts **on**. If no valid local cover arrives after 750 ms, Kubost can send the artist and title to iTunes Search, then Deezer if necessary. Only a closely matched result with a valid image is used.
- To prevent Kubost music requests, turn **both** switches off. The rest of the app works offline. The switches are independent of **Dynamic album color**. Network requests use native WinHTTP over HTTPS with no extra Cargo dependencies.

Kubost stores up to 250 lyric entries and 200 cover entries under `%APPDATA%\kubost\lyrics` and `%APPDATA%\kubost\art-cache`. Confirmed misses expire after 24 hours. Disabling a lookup stops its use and leaves existing files on disk. To clear the caches, exit Kubost and remove those two subdirectories.

## Build and run

Use stable Rust with the Windows MSVC toolchain, Visual Studio C++ build tools and a Windows SDK. The SDK resource compiler embeds the executable icon when available. A missing compiler leaves the runtime icons available.

```powershell
cargo build --release --offline --target-dir target/phase2-release
.\target\phase2-release\release\kubost.exe
```

Offline builds require the crates in `Cargo.lock` to be present in the local Cargo cache. To populate a fresh cache on a connected build machine, run `cargo fetch --locked` once. Its UI uses Rust, Win32, DirectComposition, Direct2D, DirectWrite and Taffy.

## Local data

Settings are stored in `%APPDATA%\kubost\config.toml`. The defaults are shown below.

```toml
shrink_on_maximized = true
show_synced_lyrics = false
online_album_art = true
idle_delay_secs = 10
scale_percent = 100
hide_in_fullscreen = true
dynamic_album_color = true
hover_delay_ms = 120
power_animations = true
persist_shelf = true
```

Older style preferences are ignored and omitted on save. Choose a delay of 5, 10, 20 or 30 seconds and a scale of 90, 100, 115 or 130 percent. Hover delays are 80, 120 or 220 ms. Turning off power animations leaves the curved gauge visible. Changes apply immediately. After editing the file manually, choose **Reload Config** in the tray.

`%APPDATA%\kubost\shelf.json` holds file paths when persistence is on. Turning persistence off removes this saved list and keeps the current files available until exit. Turning it back on saves the current list. Kubost stores no file payloads. Selection lasts only for the current session. Missing paths are pruned on reload, while Shelf is open and before a drag. Browser downloads must already expose a filesystem path through OLE. Virtual or remote items supplied only as data streams cannot go on the shelf.

**Start with Windows** is off by default. Its source of truth is the per-user Run value named `Kubost`. To uninstall, turn it off, exit from the tray and remove the executable. Remove the Kubost data directory if you also want to discard preferences and references.

## Project guide

- [Agent guide](AGENTS.md)
- [Product behavior](docs/PRD.md)
- [Architecture and lifetimes](docs/ARCHITECTURE.md)
- [Visual design and motion](docs/DESIGN_SYSTEM.md)
- [Implementation and validation](docs/IMPLEMENTATION_PLAN.md)
- [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changes](CHANGELOG.md) · [MIT license](LICENSE)

<p align="center"><img src="assets/kubost-logo.svg" width="92" alt="Kubost"></p>

# Kubost 1.5.0

Kubost lives at the top of your primary Windows 11 display. Choose an attached notch or floating island in Sculpted Obsidian or Clear Liquid Glass. Check the time and battery while working, hover to reach your files and music, or let it shrink out of the way of maximized tabs.

**Clear Liquid Glass** follows the outline of the island, notch or sliver as it moves. The GPU clips the backdrop to the same shape as the frosted rim. Windows controls which pixels are available to the backdrop. A translucent tint remains when the effect is unavailable. Kubost never takes a screenshot.

**Stealth Bezel Sliver** reduces the notch to an 11 DIP lip above maximized apps. The floating option uses a 10 DIP capsule with a 4 DIP gap. The battery ribbon stays visible. Three tiny pulses indicate playback. Click or hover on the lip to expand it. Drag a file there to open Shelf immediately. Fullscreen apps can still hide the notch completely.

**Kubo** is the living cube in the app icon. At launch Kubo unfolds, hops, blinks twice and looks around. After ten seconds without input, Kubo returns for occasional gestures. After three minutes, Kubo settles into sleep with drifting geometric letters. The crown warms late at night. Move the mouse or type to bring the clock back. The former style picker has been retired.

During playback the cover, clock, equalizer and charge ribbon share a compact 208 DIP notch. At rest Kubo wears headphones and nods when the track changes. With a timed line available, the notch widens to show the line alongside the clock. Open Music for the current and next lines.

The **Horizon Power Edge** forms a **Beveled Diving Ribbon** along the lower rim. The two tapered tips travel equally far from the center and wrap up both corners at full charge. The edge turns emerald on connection or at full charge. On battery power, it pulses amber below 20% and coral at 10% or less. When Kubo is visible, a charging sweep brings a quick smile and an emerald crown. Low charge warms the crown and lowers the visors. Five small ticks show charge in the expanded header. The notch omits the computer’s battery percentage in both views. Find the exact reading under **Control Panel → Appearance**.

Hover for 120 ms by default or click to open the panel. Moving away closes it except during QR sharing. A file drag opens **Shelf** immediately.

| Action | Result |
| --- | --- |
| Drop local files | Keep up to 64 path references. Persistence is on by default. Swipe horizontally or roll the wheel across the cards or gaps. With five or more files, use ‹ › beside the count to page four at a time. |
| Click an unselected card or right-click a card | Open the file or reveal it in Explorer. |
| Click a checkbox or Ctrl+click | Toggle a card. **Select all** includes cards outside the visible row. **Deselect** or Escape clears the selection. |
| Drag a selected card | Offer all selected files to another app in a single OLE drag. Dragging an unselected card offers just that file. |
| Click ×, Remove or Clear all | Forget one reference, the selection or the entire shelf. Confirm within three seconds for multiple entries. Source files stay in place. |
| Open Music | View the selected player and use previous, play/pause and next. Artwork, seeking information and available commands depend on the player. |
| Click QR in Shelf | Share the selection or all pinned files for five minutes. The phone can send files, links and notes back. |
| Use the outer arrows or scroll the header | Cycle through enabled tabs. Over a scrollable file row the wheel scrolls cards. |
| Open Weather or Prayer | Check current conditions or your next prayer and the five daily times. |
| Open Live | Start a focus timer, set a music stop time, dismiss agent cards or safely eject a removable drive. |
| Click the gear | Open the Kubost Control Panel. The tray offers the same shortcut. |
| Left-click the tray icon | Toggle visibility. Right-click for the full menu, including Reload Config and Exit. |

## Kubost Control Panel

| Page | What you can do |
| --- | --- |
| General | Set startup, scale, automatic shrinking, fullscreen hiding and hover delay. Click reset twice to restore defaults. |
| Appearance | Choose shape and material. Replay Kubo’s wake, headphones and sleep scenes. Set idle delay, switch power animations on or off and check exact charge. |
| Music | See the current session and control album color, synced lyrics and online cover fallback. |
| Shelf | Choose persistence, see the pinned count, clear the list with confirmation or open the configuration folder. |
| Sky & Prayer | Select your city, enable weather and atmospheric motion, choose the prayer method and set the reminder. |
| Live | Toggle USB & Eject alerts, the Caps Lock indicator, Bluetooth battery alerts and the coding agent monitor. |
| About | Check the version, native technology and license, or open `config.toml`. |

## Live

Choose **Live** after Prayer. Pick **15m**, **25m** or **45m**, fine-tune with **−5** or **+5**, then press **Start**. Pause and resume at any time. Reset restores the selected duration. Turn on **Sleep music** to request a pause at the end if the selected player is playing. The cyan ribbon counts down, then briefly shimmers green. The timer runs in this session and continues while the notch is hidden.

A removable volume appears for 4.5 seconds with **Eject**. Hover to keep the button visible. Mounted removable drives also appear under **Activity**. If you see “Drive busy”, close open files and retry. Caps Lock changes appear for 1.8 seconds. A Bluetooth connection shows the battery for 3.5 seconds if the driver provides a valid reading. Opening Live also refreshes connected battery levels.

### Send a local update

With Kubost running, use the same Windows logon. For example, from the release directory in PowerShell run one of these commands.

```powershell
.\kubost.exe --notify "Build ready" --detail "All tests passed" --tone success
.\kubost.exe --agent Codex --state working --summary "Checking tests" --step 3/5
.\kubost.exe --agent Antigravity --state waiting
.\kubost.exe --agent "Claude Code" --state done
.\kubost.exe --clear-agent Codex
```

Use `info`, `success` or `warn` for tone and `working`, `waiting`, `done` or `error` for state. Waiting means “Needs input”. Summary and progress are optional. Exit code 0 means queued, 1 means delivery failed and 2 means invalid arguments. These commands never start a new UI or open a port. A local notification remains available with agent monitoring off.

### Optional status hooks

The monitor starts enabled. Kubost receives only statuses you explicitly send. It does not inspect coding tools or their histories. Configure your own local completion or progress hook to invoke a command above or atomically replace a UTF-8 file such as `%APPDATA%\kubost\agents\Codex.json` with this schema.

```json
{"name":"Codex","state":"working","summary":"Checking tests","step":3,"total":5}
```

Use a matching filename and name of up to 32 ASCII letters, digits, spaces, underscores or hyphens, starting with a letter or digit. Optional `updated_at` is Unix time in seconds. Omit it to use file modification time. Keep each message at or below 4 KiB. Never include prompts, secrets or private paths. Only the latest 16 agents appear. Use the page chip for more rows, × for one agent or Clear for all. Dismissing a card leaves the hook file alone. Working expires after 30 minutes without updates. Disable **Coding agent monitor** to stop the watcher and ignore agent messages.

## Share with a phone

Open **Shelf**, select the files to share and click **QR**. With nothing selected, all pinned files are offered. Check the count before scanning. Raster images up to 25 MiB get a cropped thumbnail when Windows can decode them. Other cards use file icons.

| Mode | When to use it |
| --- | --- |
| **Wi-Fi** (default) | Both devices are on the same trusted network. Local HTTP is unencrypted. Client isolation or firewall rules can block access. |
| **Internet** | The phone uses cellular data or another network. Install the optional helper with `winget install Cloudflare.cloudflared`, choose Internet and wait for the HTTPS QR. Kubost runs a temporary Cloudflare Quick Tunnel to a loopback listener. It never installs the helper for you. |

Scan with the phone camera. No phone app is required. Filter by category or search filenames when more than eight files are shared. Tap a photo to zoom or use **Preview** to view supported media, text or PDFs. Browser and codec support varies. **Download** saves the original file in any format.

- **Send to laptop** lists your choices and total size. Tap **Send files** and watch the progress bar. Allow up to 64 files per request and 100 MiB per file. Tunnel providers can impose lower request limits. Received files get unique names in `%USERPROFILE%\Downloads\Kubost` and join Shelf while space remains.
- **Send link or note to laptop** replaces the Windows clipboard with up to 16 KiB of UTF-8 text. Check the laptop for confirmation before pasting. Kubost never opens the link.

**Keep the QR private.** Anyone who can reach the link can read the shared files, upload files and replace your clipboard. Cloudflare terminates HTTPS in Internet mode and can see the URL and transferred content. Use **Stop**, leave Shelf or hide the notch to end the session early. Each link expires after five minutes. Changing mode closes the previous session and generates a new link. Verify received files and text before using them.

## Sky, location and prayer times

**Automatic** is the default. GeoJS or the fallback ipwho.is estimates a city from your IP. Kubost caches the result for six hours. **Refresh** can request a fresh estimate. For **Manual**, click the city and choose among 14 built-in cities offline, or type a name and submit it to Open-Meteo Geocoding for up to five matches.

Weather starts on. Open-Meteo receives coordinates and supplies Celsius readings, daily highs and lows, and sky conditions. A location normally refreshes every 30 minutes. The last available result may appear while offline. Kubost stores `location.json` and `weather.json` beside the config. The Weather effects switch controls occasional atmospheric motion and Kubo’s weather accessories.

The **Midnight Astrolabe** in Prayer shows the time left until the next prayer. The blue ring fills clockwise between prayers. The illuminated row marks the next one. After Isya, the dial and first row show tomorrow’s Subuh.

Prayer times start on. The five times are calculated locally from the date and selected coordinates. Kemenag RI uses 20° and 18° twilight angles, a one-shadow Ashar and a two-minute buffer. MWL and ISNA are available. These are calculated estimates. Check local guidance where official times differ. The ribbon can remind you 5, 10 or 15 minutes ahead, or you can turn the advance glow off. A compact announcement lasts 15 seconds.

For local-only use choose a built-in manual city, switch weather and both online music lookups off, and skip city search and QR sharing.

## Music and privacy

Kubost prefers a playing Windows media session, even when the current session is paused. If none is playing, it can recognize an audible desktop player on the default audio output from a track and artist in the player’s visible window title. It reads peak levels without recording audio. A two-second hold smooths short silences. Unrecognized captions, muted streams, system sounds and many non-music apps are ignored.

For players identified by title, controls depend on the window accepting media commands. Lyrics start at first detection and can drift after a seek or when joining mid-song. No duration or seek bar is guessed. Both online options below can use the parsed artist and title, including a second check in reverse order after a miss. Turn both off to keep these fields local.

For Windows media sessions, Kubost rechecks thumbnail bytes when metadata changes, retries stale art twice and filters app icons. A music note stands in for missing or rejected art.

- **Real-time synced lyrics** starts **off**. Enable it to look up the track and artist through LRCLIB, including duration when available. Lyrics need a usable Windows timeline and a matching timed result.
- **Online album art fallback** starts **on**. If no valid local cover arrives after 750 ms, Kubost can send the artist and title to iTunes Search, then Deezer if necessary. Only a closely matched result with a valid image is used.
- To prevent Kubost music requests, turn **both** switches off. The switches are independent of **Dynamic album color**. Network requests use native WinHTTP over HTTPS with no extra Cargo dependencies.

Kubost stores up to 250 lyric entries and 200 cover entries under `%APPDATA%\kubost\lyrics` and `%APPDATA%\kubost\art-cache`. Confirmed misses expire after 24 hours. Disabling a lookup stops its use and leaves existing files on disk. To clear the caches, exit Kubost and remove those two subdirectories.

## Build and run

Use stable Rust with the Windows MSVC toolchain, Visual Studio C++ build tools and a Windows SDK. The SDK resource compiler embeds the executable icon when available. A missing compiler leaves the runtime icons available.

```powershell
cargo build --release --offline --target-dir target/phase5-release
.\target\phase5-release\release\kubost.exe
```

Offline builds require the crates in `Cargo.lock` to be present in the local Cargo cache. To populate a fresh cache on a connected build machine, run `cargo fetch --locked` once. Its UI uses Rust, Win32, Windows.UI.Composition, DirectComposition, Direct2D, DirectWrite and Taffy.

## Local data

Settings are stored in `%APPDATA%\kubost\config.toml`. The defaults are shown below.

```toml
notch_shape = "attached"
material = "obsidian"
location_mode = "auto"
manual_city = "Surakarta"
manual_lat = -7.5755
manual_lon = 110.8243
manual_timezone = "Asia/Jakarta"
weather_enabled = true
weather_effects = true
prayer_enabled = true
prayer_method = "kemenag"
prayer_reminder_mins = 10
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
usb_alerts = true
caps_alerts = true
bluetooth_alerts = true
agent_monitor = true
```

Older style preferences are ignored and omitted on save. Choose a delay of 5, 10, 20 or 30 seconds and a scale of 90, 100, 115 or 130 percent. Hover delays are 80, 120 or 220 ms. Turning off power animations leaves the curved gauge visible. Changes apply immediately. After editing the file manually, choose **Reload Config** in the tray.

`%APPDATA%\kubost\shelf.json` holds file paths when persistence is on. Turning persistence off removes this saved list and keeps the current files available until exit. Turning it back on saves the current list. Shelf JSON contains references only. Received transfers remain in Downloads even after unpinning. Selection lasts only for the current session. Missing paths are pruned on reload, while Shelf is open and before a drag. Browser downloads must already expose a filesystem path through OLE. Virtual or remote items supplied only as data streams cannot go on the shelf.

**Start with Windows** is off by default. Its source of truth is the per-user Run value named `Kubost`. To uninstall, turn it off, exit from the tray and remove the executable. Remove the Kubost data directory if you also want to discard preferences and references.

## Project guide

- [Agent guide](AGENTS.md)
- [Product behavior](docs/PRD.md)
- [Architecture and lifetimes](docs/ARCHITECTURE.md)
- [Visual design and motion](docs/DESIGN_SYSTEM.md)
- [Implementation and validation](docs/IMPLEMENTATION_PLAN.md)
- [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changes](CHANGELOG.md) · [MIT license](LICENSE)

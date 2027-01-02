# Kubost 1.5.0 product requirements · Phase 5

## Purpose

Keep time, power, playback and a temporary file shelf within reach on a Windows 11 laptop. The primary display owns one attached notch or floating capsule. Opening the notch should preserve focus in the application underneath it.

## Interaction contract

| Situation | Expected result |
| --- | --- |
| Launch | Grow from the bezel and sweep the lip. Kubo unfolds from a line, hops, blinks twice, looks both ways and yields to the clock by about 1.35 seconds. Stay with Kubo if already idle. |
| User input, collapsed | Center the 24-hour clock above the curved Horizon Power Edge. Omit the computer’s battery percentage from compact and expanded views. Hide power details if Windows reports no battery. |
| Still for the configured delay | Show Kubo while collapsed. Music adds headphones unless an active lyric takes the center. The sliver suppresses both. |
| Still for 180 seconds without music | Kubo settles lower with a dim crown, two closed visors and an occasional breath with drifting sleep letters. Check input age every 250 ms during rest. |
| New input | Cross-fade to utility. Direct hover and file drag wake the interaction immediately. |
| Windows playback starts | Keep the charge ribbon. Show the cover, tinted clock and three bars. Pause settles the bars and releases compact media after three seconds. |
| Hover or click | Apply `hover_delay_ms` of 80, 120 or 220 ms, initially 120. A click opens immediately. Leaving starts a 330 ms grace period. |
| File drag | Open Shelf, indicate a valid path drop and store path references according to the persistence setting. |
| Maximized window over the primary top center | With automatic shrinking on, use the Stealth Bezel Sliver. Keep clicks below its 11 DIP edge available to other apps. Hover, click or drag to expand. With shrinking off, compact playback keeps the 208 DIP clock layout and reserves lyrics for expanded Music. |
| Fullscreen on the primary monitor | With hiding enabled, disable input, slide upward, then hide. Restore when fullscreen ends. |

Manual hiding takes precedence. A zoomed window with a caption is maximized even when the taskbar is hidden. Also consider visible maximized windows behind floating windows when they span the top center within 16 pixels of the primary monitor top. Ignore minimized, cloaked, invisible and desktop shell windows. Maintain the underlying state when Kubost takes focus. Fullscreen on a different monitor must leave the notch alone. Hidden windows must not consume pointer events.

## Kubo

The single companion shares its faceted crown, central ridge and paired visors with the shield, ICO, tray and Control Panel. The former style picker has been removed. After 4.5–8.5 seconds at rest, play a 320–500 ms glance and blink, hopping quarter turn, double blink or stretch. Between 23:00 and 04:59 local time warm the resting crown and occasionally combine a stretch with a yawn. After three minutes without music, leave 9–13 seconds between short sleeping breaths.

When the user is still during compact playback, show headphones with a gentle sway. A new track while listening triggers a 220 ms nod. Input restores the clock. In Shelf, a drag raises an inquisitive sapphire-crowned Kubo in the header. A drop triggers a short smiling bounce. Keep the header controls and cards clear.

## Music, lyrics and privacy

Keep the 208 DIP compact music pill while active. With a current timed line, grow to 356 DIP, keep a small clock on the right and animate each text change over 220 ms. Grow expanded Music from 206 to 224 DIP for the current and next lines. Respect seeks and pauses. Without timed text use the standard layout. For title-derived playback, estimate lyric position from the first audible sample and freeze it on pause. Never show a simulated seek position.

Revalidate each Windows thumbnail by content. Suppress exact carryover, check again at 500 and 1500 ms, and filter transparent logos and matching Shell icons. Prefer valid local art over any downloaded result. Display a note when no suitable image is available.

The two lookups are independent and use native WinHTTP. Lyrics are opt-in. Online fallback for missing artwork starts enabled. On cache misses, send the filtered artist and title to LRCLIB for lyrics or iTunes Search then Deezer for art. Send duration to LRCLIB when known. Require normalized artist and title agreement and reject duration mismatches over four seconds. Keep the product usable with both switches off. Store at most 250 lyric and 200 art entries, including 24-hour negative results.

## Shape and material

Attached is flush at y = 0. Floating starts 7 DIP down, has fully rounded ends and a light contact shadow. Both support opaque Obsidian by default and translucent Liquid Glass with a pointer reflection and a clipped compositor backdrop. Both glass sprites follow the current animated silhouette, including lean and vertical translation. No tint, rim or blur may escape the outline. Preserve the native Control Panel and a translucent fallback when effects are unavailable. Never sample the desktop. On maximization, Floating changes to a 10 DIP capsule at y = 4. Keep the gap and pixels below the sliver outside the input region.

## QR and Shelf motion

Drag pulls the lower edge horizontally up to four units. A drop triggers a decaying 480 ms ripple and smiling Kubo. QR sharing stays open when the pointer leaves to allow scanning. Show the local address or tunnel domain, a QR with a four-module quiet zone, mm:ss remaining, completed transfers and Stop. Only selected files or all files when none are selected are available. Share the list as it existed at activation. Do not expose filesystem paths. Incoming files use safe, unique names in the user’s Downloads\\Kubost directory and trigger the same feedback.

Only an explicit QR action opens a TCP listener. A new 128-bit secret gates all routes. Reject unknown URLs with 404. Stop or exit the view to close it. The hard lifetime is five minutes. Limit uploads to 100 MiB per file. Never open an incoming file automatically. Support smartphone browsers without external assets.

- Wi-Fi is the initial mode. Internet requires a separately installed cloudflared helper and starts a Quick Tunnel to loopback only. Show connecting, installation advice or retry feedback inline. Switches close the previous session before starting a new one. Always show the selected scope. Never start a tunnel at launch.
- Allow downloads of every format. Separate the preview target from Download. Support image zoom, seekable audio and video, sandboxed PDFs and 256 KiB plain-text previews. Show eight results at most, counted filters, page navigation and search above eight files.
- Before upload show file count, names, thumbnails where applicable and total bytes. Limit requests to 64 files and show progress or failure without losing the current page. Accept links and notes up to 16 KiB. Strip unsafe controls, copy on the UI thread and show a 3.5-second confirmation only for a successful copy.

## Sky and prayer

Automatic IP lookup can use GeoJS and ipwho.is at six-hour intervals or explicit refresh. Offer fourteen built-in cities and an explicit Open-Meteo search in Manual mode. Use Open-Meteo forecasts for the selected coordinates at 30-minute intervals. Show Celsius temperature, condition, location, apparent temperature and daily range. Use day, night, cloud, fog, precipitation and thunderstorm scenes. Disable ambient compact effects while hidden or maximized.

Compute Subuh, Dzuhur, Ashar, Maghrib and Isya locally. Kemenag RI uses 20° and 18° twilight angles, a single-shadow Ashar and two minutes of precaution after rounding up. Use 18° and 17° for MWL or 15° and 15° for ISNA. Show the next name, time, city, countdown and progress. After Isya use tomorrow’s Subuh. The Midnight Astrolabe shows the fraction of the interval completed clockwise from the 12 o’clock mark. Use one ice-blue tip and five aligned schedule rows that distinguish passed, next and future prayers. Keep the city outside the ring and clear of the page dots. The optional lead time is 0, 5, 10 or 15 minutes. At arrival display the name and time for 15 seconds in the normal compact view. Keep the sliver free of text.

## Charge feedback

The Horizon Power Edge is a Beveled Diving Ribbon. Its outer boundary follows the lower lip. Both ends narrow to a point and fade along the shell, wrapping 79.2° around each corner at full charge. Each half fills from the center in proportion to the battery reading. It stays visible during stillness. A new connection sends paired emerald sweeps toward the charged endpoints. Reaching full or connecting at 100% sends a pair of sweeps from the center. Low power triggers a double heartbeat when crossing into 11–19% or 0–10% on discharge. Repeat every eight or 4.5 seconds respectively. When Kubo is visible, the emerald sweep lifts the cube into a smile and lights the crown. Warning levels relax the visors, tip the cube forward and warm the crown. Keep the current charge visible between events. Expanded views use five fractional Precision Micro-Ticks. Disabling `power_animations` keeps the static level and semantic color while canceling both current and future bursts.

## Expanded panel

Shelf, Music and Live are always available. Weather and Prayer are independently optional. Use the left and right arrows or wheel to cycle in the displayed order, skipping disabled tabs and wrapping at either end. The wheel over the Shelf row including gaps scrolls files. Horizontal touchpad deltas move the cards throughout expanded Shelf outside QR. With more than four references, show clamped page controls and a proportional track. Use cropped raster thumbnails when available. The elongated dot marks the current page. The header places the clock, power ticks and settings beside the tab switcher. Shelf holds at most 64 distinct references, with wheel scrolling and four visible cards.

- Click a checkbox or Ctrl+click a card to toggle it. Show the selection count immediately. **Select all** includes offscreen items and changes to **Deselect** when all are checked.
- A plain click opens an unselected path. A selected card stays selected on a plain click. Right-click reveals the file. Escape clears selection before dismissing the panel.
- Moving more than five physical pixels starts one outbound copy/link drag. A selected card offers every selected path in shelf order. An unselected card offers only itself. The receiver decides how to use the paths.
- **Remove** applies to the selection. With no selection, **Clear all** applies to the list. Both require a second click within three seconds for multiple entries. The × removes only its card. Removing a reference never deletes the source file.

Prefer the current playing Windows media session, then another playing session. With no playing session, accept an audible default-output WASAPI session with a plausible music title in a visible player window. Ignore system audio, the app itself, browsers, communication tools, editors and fullscreen games. Reject bare app names. Check eligible active streams once a second with a two-second silence hold. Use player-directed previous, toggle and next commands without changing focus. Only title-derived metadata can retry a confirmed lookup miss in the opposite order. Music can display a paused session in the expanded view. Missing art gets a vector note. Missing timelines omit the progress strip. Show “Nothing playing” when the session disappears. A source application identifier must never substitute for track metadata.

## Live · Phase 3B

After Prayer, provide a two-column Live view. The timer starts at 25 minutes. Selecting 15, 25 or 45 resets the duration. Adjust by five minutes between 5 and 95 while preserving elapsed time. Start resumes a paused countdown. Reset returns to the selected duration. Sleep music is initially off and lasts for the session. On expiry show “Timer done” for six seconds. If Sleep music is on and the player reports playback, request one pause and show “Music paused · Timer done”. Keep running through fullscreen hiding without visible ticks.

Show up to three activity rows at once, newest agent first, then USB and Bluetooth. A page chip reaches additional rows. Use “All quiet” for an empty list. An attached removable volume shows its label, drive letter and Eject for 4.5 seconds. Hover pauses dismissal. Leave resumes the unused time. Eject is also available from Live. A failed lock or veto reports “Drive busy”. Show Caps Lock changes for 1.8 seconds and newly connected devices with a valid battery reading for 3.5 seconds. Never invent a battery level.

Support explicit local notifications, and working, waiting, done and error from Codex, Antigravity, Claude Code and other named hooks. Working may carry a step count. Waiting displays “Needs input”. Expire working after 30 minutes without updates. Keep at most 16 recent agents. Dismiss one with × or dismiss all with Clear. Turning monitoring off clears agent cards and stops file observation. Generic notifications remain available.

## Preferences and constraints

The tray and gear open the **Kubost Control Panel**. Its seven pages apply changes immediately.

- **General** controls sign-in, scale, fullscreen hiding, automatic shrinking and hover delay. Reset restores defaults including sign-in off.
- **Appearance** offers Attached or Floating and Obsidian or Liquid Glass. It previews the real compact shell, motifs and charge contour. Show the exact battery percentage and connection state here. Replay wake, headphones and sleep. Set idle delay and power motion here.
- **Music** controls album color, synced lyrics and online cover fallback. It reads the existing track and artist without polling.
- **Shelf** shows the pinned count and opens the data folder. Clear shelf requires confirmation for any nonempty list. With `persist_shelf = false`, remove the saved list, retain in-memory references until exit and skip subsequent writes. Re-enabling saves the current list.
- **Sky & Prayer** defaults to Automatic location, enabled weather and effects, enabled prayer, Kemenag RI and a ten-minute warning. Support manual offline cities and explicit query submission. Weather and Prayer switches govern their tabs.
- **Live** has independent default-on switches for USB alerts and ejection, Caps Lock, Bluetooth battery alerts and the coding agent monitor. Show read-only CLI examples.
- **About** shows the version, technology, optional online services and MIT license, and opens the local configuration file.

Both Control Panel confirmations expire after 3.5 seconds. Defaults enable persistence, power animations, `shrink_on_maximized` and `online_album_art`. `show_synced_lyrics` defaults to false. Config and shelf writes replace local files atomically. The tray also offers visibility, Shelf, sign-in, fullscreen hiding, reload and Exit.

Keep the UI native, support offline operation and leave desktop-wide preferences unchanged. The steady-state budget targets less than 16 MiB resident for active and resting compact views, no presentations between expressions and zero measured CPU time over quiet five-second idle and fullscreen-hidden windows. Report observations with the test environment and sampling scope.

# Kubost 1.5.0 architecture

## Ownership

The main thread holds the single-instance mutex and initializes an OLE STA. It creates the overlay, notification icon, registered drop target and optional Control Panel. The dispatcher translates window messages and worker events into state changes. Controls run on this thread, including the modal OLE drag. A flag guards against accepting our own outbound drag.

| Component | Responsibility |
| --- | --- |
| `src/core/agents.rs`, `src/core/live.rs`, `src/core/timer.rs` | Validate status inputs, derive transient and activity views, and schedule countdown boundaries. |
| `src/platform/agents.rs` | Deliver same-logon window messages and observe a bounded status folder. |
| `src/platform/hardware.rs` | Filter raw input, decode broadcasts, query PnP and serialize removable volume operations. |
| `src/core/state.rs` | Derive a mode, continuous frame values and the next deadline from monotonic time, input age and explicit events. |
| `src/core/motif.rs` | Schedule Kubo’s seeded gestures. Compose Kubo’s boot, motion, sleep and power expressions in `Pose`. |
| `src/core/power.rs` | Convert power transitions to timed completion, surge and heartbeat effects. |
| `src/ui/kinetic.rs` and `src/ui/power.rs` | Project Kubo and the headset and fill the Beveled Diving Ribbon or header ticks. |
| `src/shelf_store.rs` | Persist ordered references and track a session-only set of selected paths. |
| `src/platform/window.rs` | Create the windows, apply DPI, update the hit region, route notifications and manage the Win32 timer. |
| `src/platform/system.rs` | Read power, local time and last input age. Classify primary windows and listen for visibility, focus and geometry events. |
| `src/platform/media.rs` | Own SMTC event tokens and async operations on an MTA worker. Filter labels, sample the timeline and decode bounded artwork. |
| `src/core/lyrics.rs` | Parse LRC, interpolate position and schedule cue transitions. |
| `src/platform/http.rs` | Own HTTPS handles, UTF-8 query escaping, response bounds and backoff. |
| `src/platform/enrichment.rs` | Dispatch replaceable music requests, match providers and maintain two bounded caches. |
| `src/platform/icons.rs` | Extract Shell images on a separate STA. Normalize premultiplied BGRA and release temporary GDI objects. |
| `src/platform/drag_drop.rs` | Implement the drop target, data object, format enumeration and drop source. |
| `src/ui/ribbon.rs` | Coalesce updates, manage image lifetimes and present changed frames. |
| `src/ui/settings_window.rs` | Own the Control Panel, seven page layouts, shared targets, preview deadlines and confirmation state. |
| `src/ui/layout.rs` | Share logical positions between hit-testing and drawing. Taffy distributes the four Shelf columns. |
| `src/core/qr.rs` and `src/platform/qr_transfer.rs` | Encode byte data at level M and handle one temporary browser session. |
| `src/core/weather.rs` and `src/platform/location.rs` | Map forecast fields, resolve cities, cache HTTPS data and resolve UTC offsets with Windows ICU. |
| `src/core/prayer.rs` and `src/ui/sky.rs` | Compute offline solar events and draw the forecast, arc, navigation and QR. |

Worker channels carry owned values. A posted wake message releases the UI from GetMessage. Workers unsubscribe or stop and join before window destruction. The drop guard revokes registration before the OLE apartment shuts down. The Control Panel owns a separate graphics target and releases it before destroying its HWND.


## Scheduling

State priority is hidden, expanded, maximized sliver, boot, compact media including its grace period, then stillness or active utility. Spring segments use a closed-form critically damped response and settle to exact endpoints. The scheduler requests 16 ms updates only during motion and playing bars. Expanded playback without lyrics advances available elapsed time at one-second intervals. An active lyric holds EQ and progress steady between transitions. The sliver uses a 420 ms music pulse every 7.2 seconds. Clock updates align with minute boundaries and power broadcasts can request an earlier sample.

The frame deadline is the earliest pending spring, motif or charge event. Idle uses a separate 250 ms `GetLastInputInfo` check between bursts. Unchanged input can return a deadline without rebuilding a frame. Panel expansion and hidden states suspend compact effects. Playback keeps power events active. Only the optional Caps Lock indicator uses raw input. There are no keyboard or pointer hooks. After a fullscreen slide, the ribbon has no visual timer. The dispatcher still honors a running timer’s end and stale agent expiry. Out-of-context accessibility events detect restoration. If notification registration fails the dispatcher falls back to a one-second monitor check.

The seeded scheduler picks a look with a blink, a hopping quarter turn, a double blink or a stretch. Gestures last 320–500 ms with 4.5–8.5 seconds at rest. After 180 seconds the state interpolates into sleep and switches to 840 ms breaths separated by 9–13 seconds. `Pose::express` applies warning pitch and partial lid closure, or a smile and lift using the existing surge or completion time. Mood has no timer of its own. Sampling stops on the exact resting frame.

## Live inputs and scheduling

The timer stores monotonic milliseconds, an optional end and a selected duration. Pause preserves sub-second time. Remaining seconds round upward. Only the next second boundary changes the countdown and contour. Suppress compact lyric movement, EQ and companion animation while they are covered. The dispatcher consumes completion once. It submits `MediaCommand::TogglePlayPause` only if Sleep music is set and the current media state is playing. The media worker verifies playback again before sending. External playback also needs a current peak above the silence threshold. The confirmation indicates the request, and the player can decline. Reset and pause restore the battery edge.

The window procedure copies a volume mask during WM_DEVICECHANGE. A single worker enumerates mounted letters on enable, then handles arrival and removal masks in order. Only DRIVE_REMOVABLE with readable volume metadata qualifies. Press and release must match the same letter and serial. Revalidate the volume, disk number and mount before locking. FSCTL_LOCK_VOLUME precedes FSCTL_DISMOUNT_VOLUME, IOCTL_STORAGE_MEDIA_REMOVAL with prevention disabled and IOCTL_STORAGE_EJECT_MEDIA. Lock or dismount failure stops immediately. Check that the disk layout has a single populated partition before any direct dismount. If the layout is unknown or shared, direct writable access is denied or media ejection is unsupported, close all handles before asking Configuration Manager to eject the matched disk’s single-child USB parent. Respect all vetoes. No forced removal.

WM_DEVICECHANGE device-tree changes, registered BLE, GATT and audio interface notifications and opening Live schedule a coalesced Bluetooth snapshot. SetupDiGetClassDevsW enumerates present nodes. Read the Bluetooth battery property with CM_Get_DevNode_PropertyW and accept one byte from 0 through 100. Query the device container’s connection flag, collapse duplicate service nodes by container and show only newly observed connections as pills. There is no BLE scan loop.

The Caps Lock switch registers keyboard usage 6 on usage page 1 with RIDEV_INPUTSINK. RIDEV_REMOVE unregisters with a null target. In the message pump, WM_INPUT reads a stack RAWINPUT. Other keys return directly to GetMessage without translating, scheduling or allocating. Only VK_CAPITAL can call GetKeyState and a changed toggle bit emits CapsLockChanged. Foreground input retains the required DefWindowProc cleanup.

## Local notifications and status hooks

CLI mode parses arguments before the instance lock, profile, logger or UI. Serialize a validated message as UTF-8 JSON padded to 16-byte blocks, at most 4096 bytes. CryptProtectMemory scopes delivery to the same Windows logon. SendMessageTimeoutW addresses `Kubost.Ribbon` on the current desktop with a 750 ms timeout. The receiving procedure copies the tagged WM_COPYDATA bytes synchronously, unprotects and validates them, then queues at most 32 messages for the dispatcher. Only status, notification and clear actions exist. The probe uses a different class and injects its own HWND.

A producer can invoke `kubost.exe --agent Codex --state working --step 3/5` or publish `Codex.json` by renaming a sibling temporary file into `%APPDATA%\kubost\agents`. See the [hook example](../README.md#optional-status-hooks). Required fields are name and state. Optional fields are summary, paired step and total, and updated_at in Unix seconds. Use a total of 1–9999 and a step of 0 through total. Missing timestamps use file modification time. Ignore stale drops at 30 minutes, reserved names, reparse points, unknown fields and oversized data. Keep summaries to 120 characters and titles to 64. Strip controls and directional overrides.

The worker arms overlapped ReadDirectoryChangesW before taking a nonrecursive snapshot of up to 128 directory entries. Compare validated snapshots to avoid replay on unrelated writes. An explicit stop event cancels pending I/O, waits for completion and joins before releasing handles. Disabling the monitor stops both agent channels and clears memory. Dismissal never modifies producer files. No prompts are collected, no message bodies are logged and no network listener is needed.

## Primary window state

A zoomed captioned app is Maximized even if its DWM frame covers the monitor. Only a foreground primary window can trigger Fullscreen through coverage or the D3D notification state. If necessary, enumerate visible top-level windows and stop at a qualifying maximized window spanning the top center. Filter iconic, cloaked and shell windows. Preserve the previous classification on overlay or Control Panel focus. The shared corner geometry and SetWindowRgn keep the Stealth Bezel Sliver’s native region within the attached 11 DIP lip or the floating 10 DIP capsule at y = 4. `shrink_on_maximized` defaults to true.

## Control Panel

General changes `hover_delay_ms` for the next pointer entry. The state machine uses a single dwell deadline. Click and OLE entry bypass it. Appearance renders the same compact scene at a translated origin. It reads the current status, shows exact charge and schedules a short preview only on replay through wake, headphones and sleep. `power_animations = false` cancels charge event deadlines without hiding the reading. Music reuses filtered `MediaState` updates. Shelf reads live membership and invalidates clear confirmation on changes. Sky & Prayer submits explicit city searches, and updates the local method and two optional tabs. Live changes the four event preferences immediately. About opens the config file through the shell.

Drawing and clicks use the same per-page rectangles. General reset and Shelf clear are separate actions with 3.5-second deadlines. Navigation cancels both. A closed Control Panel owns no presentation target or pending preview timer. The probe tracks application-owned composition targets independently of driver memory.

## Shelf input and transfer

Mouse-down records the path, hit target, Ctrl state and physical position. Motion over five physical pixels from a card body releases capture and rechecks the path after pruning. A selected origin resolves to the ordered selection, including offscreen paths. An unselected origin resolves to one path. One `DoDragDrop` call exposes a double-NUL-terminated UTF-16 `CF_HDROP` list with copy and link effects. Click release checks that the card identity still matches.

Checkboxes and Ctrl+click toggle membership. Select all and Deselect affect the entire set. Selection changes cancel pending removal. While the non-activating Shelf is open outside a drag, the dispatcher checks Escape every 40 ms and prunes missing paths every two seconds. The first Escape clears any selection. The next dismisses the panel. Keyboard focus remains with the foreground app, which may receive the same key.

## Shelf navigation and thumbnails

Accumulate signed horizontal and vertical wheel deltas independently at 120 units per card. Positive horizontal input advances, positive vertical input retreats. The shared card zone includes gaps. Reset the remainder on leaving Shelf or entering QR. Page actions clamp by four and use the same offset as the scrollbar.

The icon worker opens eligible PNG, JPEG, GIF, WebP and BMP paths with reparse following disabled on the final component. Check the handle for a regular file up to 25 MiB. WIC decodes frame zero under the existing dimension and pixel caps. Center-clip before scaling to 96 × 96 premultiplied BGRA. Use Shell file-type icons on failure.

## QR transfer lifetime

Shelf snapshots selected paths or all references, then opens the default Wi-Fi session. Switching modes drops the old worker and rotates the token. Each session uses 16 bytes from BCryptGenRandom, a fixed-length comparison over every byte and a five-minute monotonic deadline. The byte-mode QR chooses versions 2–8 at level M, interleaves Reed–Solomon blocks and scores eight masks. Versions 7 and 8 duplicate the BCH version field. The maximum payload is 152 bytes.

Wi-Fi binds an ephemeral port on the outbound IPv4 address selected by a UDP route to a documentation address. No datagram is sent. Internet binds only `127.0.0.1:0`. The worker checks Program Files, the per-user WinGet links directory and absolute drive paths on PATH. It never downloads the helper. A Rust Command describes `cloudflared.exe tunnel --url http://127.0.0.1:<port> --no-autoupdate`. CreateProcessW uses that program and fixed arguments with CREATE_NO_WINDOW. The startup attribute list restricts inherited handles and assigns the process to a kill-on-close job atomically. Job setup failure prevents startup.

Drain stderr in bounded chunks without logging. Accept only an entire HTTPS origin with one lowercase DNS label under trycloudflare.com. Publish the URL after appending the private path. Wait up to 12 seconds for the origin. The worker waits on Stop, FD_ACCEPT, process exit, readiness and the nearest timeout. Stop, failure, navigation, hiding and expiry release the job, close the listener, interrupt active sockets and join workers. At most 12 clients run together. The session owns a bounded UI queue so switching mode discards stale clipboard events.

| Route under `/t/<secret>` | Behavior |
| --- | --- |
| GET root | Embed escaped file metadata and the complete mobile client. Same-origin connections allow upload progress and text requests. Page locally in groups of eight. |
| GET or HEAD `/d/<index>` | Reopen an existing regular-file handle with independent offsets. Force attachment regardless of extension. |
| GET or HEAD `/p/<index>` | Allowlisted rasters, audio, video, sandboxed PDF or up to 256 KiB as plain text. No sniffing or caching. Support single closed, open and suffix byte ranges with 206 or 416. |
| POST `/upload` | Stream multipart with 16 KiB header bounds, at most 64 files and 100 MiB each. Publish a complete temporary file with a unique hard link, then remove the partial name. Pin completed uploads up to Shelf capacity. |
| POST `/text` | Require plain UTF-8 up to 16 KiB. Remove unsafe controls and send TextReceived to the active UI queue. Transfer CF_UNICODETEXT ownership only on success. Report copy status without displaying the text. |

## Sky data and offline calculations

A separate worker serializes location, search and forecast jobs. Ignore stale generation results. Use `location.json` for IP-derived coordinates and time zone, `weather.json` for the last forecast keyed by city. Atomic writes keep the last valid snapshots available on failures. Automatic lookup tries GeoJS then ipwho.is. Respect six hours between automatic attempts and 30 minutes for weather. Refresh bypasses location age. Geocoding requests at most five results on submission. The curated picker needs no provider. Resolve time zones with system ICU, falling back to forecast offsets and known city offsets. The selected city drives prayer times and the device clock remains in the header.

Compute Julian day at approximate local transit, solar longitude, anomaly, right ascension, declination and the equation of time. Use hour angles for twilight, one-shadow Ashar and sunset at −0.833°. Kemenag uses 20° and 18° depressions and adds two minutes after rounding upward. MWL and ISNA use 18°/17° and 15°/15°. When twilight is unreachable use a fraction of the night proportional to the angle. If the sun does not rise or set, report unavailable. Use the previous or following day across midnight. Minute boundaries update the countdown. The Midnight Astrolabe orb springs to the elapsed fraction between consecutive prayers, then stops. The dial and five strips share layout bounds. After Isya the highlighted Subuh time comes from the following day. The pre-prayer glow is static and the arrival label expires after 15 seconds.

## Rendering

The attached profile and floating island interpolate with a spring. Use the same corner radii, offset and drag displacement for the rendered contour and native region. Liquid Glass uses a clipped composition effect. The translucent Direct2D backing, smoke layer, Fresnel rim and cursor highlight also work without the compositor. Weather effects use 1.08-second compact bursts every 14.2 seconds or 1.6-second Weather bursts every 10.5 seconds. Suppress compact weather while maximized or hidden. A drop adds a 480 ms ripple and the existing Kubo reaction.

A BGRA D3D11 device feeds a premultiplied two-buffer DXGI composition swap chain. The overlay uses a current-thread dispatcher queue and a Windows.UI.Composition desktop target. A container keeps a backdrop sprite under the foreground swap chain surface. The Control Panel retains its own DirectComposition target. The overlay keeps one desktop target across device or DPI changes and detaches the root before closing the compositor and owned queue.

The bottom sprite starts hidden. A Direct2D interop effect graph feeds CreateBackdropBrush through a hard-border balanced 14 DIP Gaussian blur and 1.12 saturation. Wrap the shell path through IGeometrySource2D and its interop interface. Apply the top and slide offset and DIP-to-pixel scaling before creating the CompositionPathGeometry and geometric clip. Update it only when the profile changes. Enable the sprite only after brush and clip succeed, and hide it for opaque and hidden frames. A matching Direct2D layer bounds the foreground rim and paint. The backdrop samples content available to that compositor. Sampling unrelated windows behind the HWND depends on what Windows exposes. Offscreen verification checks geometry and alpha independently of desktop contents.

Direct2D draws in DIPs with per-primitive antialiasing and grayscale DirectWrite text. A native region follows the animated profile with a small antialias margin. The overlay is topmost and non-activating.

In compact music, the centered clock yields to Kubo after stillness or moves right when a lyric is active. The sliver suppresses all text. The Horizon Power Edge measures signed distance from the bottom center along the shell’s straight lip and circular arcs. The Beveled Diving Ribbon closes the outside path with an inset return path. Sample its curved portion at intervals of at most 0.4 DIP and include the exact tangent and taper breakpoints. Both 2.2 DIP edges taper to zero thickness and opacity. The track and active fill each use a single geometry. Project gradient stops from arc distance into brush space to keep symmetric sweeps and warning highlights inside the fill. Expanded utility uses five fractional ticks. Neither view formats a host battery percentage.

Kubo uses an orthographic projection. Rotate four vertical cube edges by yaw and pitch, then reuse their endpoints for the glass crown, walls and seams. Map the visor silhouette through the four corners of each wall in local UV coordinates. The wall midpoint gives the facing component of its normal. Cull visors at or below 0.15, easing to full opacity at 0.4. Identical local marks make a 90° turn seamless. The Control Panel preview calls the same renderer.

The Kubo shield shares its proportions and paired visors across the SVG, Control Panel emblems and icon generator. `src/platform/brand_icon.rs` supplies the mark geometry and the adaptive monochrome tray DIB. At small sizes the tray uses solid faces and transparent visor cutouts. The build script embeds the seven-size icon group with the Windows resource compiler when present.

Hardware creation falls back to WARP. Bitmap tests use WARP. The clip test also creates a desktop target on a private offscreen HWND. The probe reads the actual swap-chain target before Present. Scale changes and a failed draw recreate device resources from retained CPU images. Eviction follows shelf membership and the current media key. Startup, expanded views and the Control Panel can fault in cold pages. Opening a new media session or closing either panel schedules a one-time request to Windows to release cold working-set pages while compact. The first glass compilation and first media session can each release cold pages once at settle. Recurring session and close requests wait at least 30 seconds after the previous trim. Resident memory varies as pages return.

## Data and failure behavior

The config reader defaults invalid or absent fields and restricts idle delay, hover delay and scale to the UI presets. Serde skips the retired style setting and omits it on save. Invalid TOML falls back to defaults without a repair write. Shelf JSON is an array of absolute paths. Missing and duplicate entries are pruned on load. With `persist_shelf = false`, startup ignores the saved list and removes it. Switching off keeps live references and selection, skips writes and removes the saved list. Switching on writes current paths. Both stores write a sibling temporary file, sync it and rename it. Removal only changes the list.

## Selecting a player

The MTA observes the SMTC manager’s current session and session list. Subscribe to playback changes on alternative sessions too. A playing current session wins ties. Another playing session outranks a paused current session. Drop the entire audio monitor when SMTC plays. A paused session remains available when no external source is selected.

`src/platform/media/external.rs` registers for default console render endpoint changes, session creation and per-session state, mute and disconnect events. It reads executable basenames from a process snapshot at discovery, then checks owner PID, visibility, cloaking, tool and fullscreen flags before parsing a bounded caption. Ignore own, system, browser, meeting and editor sessions. Only unmuted active candidates arm the one-second meter deadline. If a caption is missing at activation or between tracks, allow two more samples for it to arrive. Then wait for a session or state notification. A peak over 0.001 and a valid title renew a two-second hold. Once inactive, only a pending hold expiry can wake this path. Reuse the same blocking receive as thumbnail retries.

Strip player suffixes. Interpret the last comma and long dashes as title first, and a spaced ASCII hyphen as artist first. Allow a single title only for a recognized player. For each enabled service group, a confirmed absence allows one reversed external lookup. Preserve transport failures and keep external cache keys distinct. Estimate lyric timing from detection, freeze during pauses and omit seek progress. SMTC retains native timing.

Recheck the HWND owner before posting a media app command. A successful post means queued delivery. If posting fails, send a paired media key only when that same window already owns the foreground. Never focus a player or retry a queued toggle. Event tokens and endpoint callbacks detach on replacement and shutdown.

## Music integrity and online services

1. The SMTC MTA reads fresh raw thumbnail bytes on each properties refresh and computes FNV-1a. A new identity clears previous art. Exact carryover is held back. Timed receives on the command channel schedule checks at 500 and 1500 ms without sleeping through commands. Fresh accepted bytes cancel the pending checks.
2. WIC limits decoded output to 128 px on its longest side. Check transparent corners and borders, browser identity and a normalized Shell image fingerprint before publishing premultiplied BGRA. If no accepted image is available, render a note. The pixel test is heuristic.
3. A separate worker owns WinHTTP and disk caches. A generation counter invalidates old jobs immediately. Check it around I/O and again at the UI event boundary. Valid SMTC art overrides fallback. A missing cover with `online_album_art = true` gets a 750 ms settling window. Query iTunes Search then Deezer, with artist and title, and request only a matching image from an allowlisted HTTPS CDN. Revalidate cached and downloaded art through WIC. `show_synced_lyrics` is opt-in. Ask LRCLIB for a track including duration in seconds when known. On 404 or absent timed text, search once. Require normalized artist/title equality and a duration within four seconds when both are available. Prefer the closest duration.

No added crates are needed. Every native HTTPS transaction sets 4 s connect and 5 s receive timeouts and caps the body at 512 KiB. Disable cookies, authentication and redirects. A 429 pauses the host, respecting numeric Retry-After with a minimum 60 seconds and default 120 seconds. Cancellation is cooperative across blocking calls. Turning off both music switches suppresses music requests.

Normalize the artist/title pair and hash it to a hexadecimal filename. Under the configuration directory, keep 250 entries in `lyrics` and 200 in `art-cache`. Touch modification time on use and evict least-recent entries on atomic writes. A miss sentinel stores its own timestamp and expires after 24 hours. Transport failures stay retryable.

## Timed lines

Convert SMTC ticks to milliseconds, accounting for the provider’s last update. Anchor to the UI’s monotonic clock on receipt. Interpolate only during playback and clamp at duration. Parse multiple timestamps and signed offsets, stably sort, then binary-search the active line. A positive offset advances the display. The next boundary sets an absolute deadline. Only line changes need 220 ms of transition frames. Paused, hidden and sliver scenes have no advancing lyric deadline. Independent charge, clock and input deadlines remain in force.

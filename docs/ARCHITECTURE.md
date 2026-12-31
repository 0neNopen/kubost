# Architecture

## Ownership

The main thread holds the single-instance mutex and initializes an OLE STA. It creates the overlay, notification icon, registered drop target and optional Control Panel. The dispatcher translates window messages and worker events into state changes. Controls run on this thread, including the modal OLE drag. A flag guards against accepting our own outbound drag.

| Component | Responsibility |
| --- | --- |
| `src/core/state.rs` | Derive a mode, continuous frame values and the next deadline from monotonic time, input age and explicit events. |
| `src/core/motif.rs` | Schedule seeded Prism, Orbit and Silk bursts. Compose Kubo’s boot, motion, sleep and power expressions in `Pose`. |
| `src/core/power.rs` | Convert power transitions to timed completion, surge and heartbeat effects. |
| `src/ui/kinetic.rs` and `src/ui/power.rs` | Project Kubo, animate the orbits and wave, and fill the Beveled Diving Ribbon or header ticks. |
| `src/shelf_store.rs` | Persist ordered references and track a session-only set of selected paths. |
| `src/platform/window.rs` | Create the windows, apply DPI, update the hit region, route notifications and manage the Win32 timer. |
| `src/platform/system.rs` | Read power, local time and last input age. Watch foreground changes and the foreground thread’s window geometry. |
| `src/platform/media.rs` | Own SMTC event tokens and async operations on an MTA worker. Filter labels, sample the timeline and decode bounded artwork. |
| `src/platform/icons.rs` | Extract Shell images on a separate STA. Normalize premultiplied BGRA and release temporary GDI objects. |
| `src/platform/drag_drop.rs` | Implement the drop target, data object, format enumeration and drop source. |
| `src/ui/ribbon.rs` | Coalesce updates, manage image lifetimes and present changed frames. |
| `src/ui/settings_window.rs` | Own the Control Panel, five page layouts, shared targets, preview deadlines and confirmation state. |
| `src/ui/layout.rs` | Share logical positions between hit-testing and drawing. Taffy distributes the four Shelf columns. |

Worker channels carry owned values. A posted wake message releases the UI from GetMessage. Workers unsubscribe or stop and join before window destruction. The drop guard revokes registration before the OLE apartment shuts down. The Control Panel owns a separate graphics target and releases it before destroying its HWND.

## Scheduling

State priority is hidden, expanded, boot, compact media including its grace period, then stillness or active utility. Spring segments use a closed-form critically damped response and settle to exact endpoints. The scheduler requests 16 ms updates only during motion and playing bars. Expanded playback advances available elapsed time at one-second intervals. Clock updates align with minute boundaries and power broadcasts can request an earlier sample.

The frame deadline is the earliest pending spring, motif or charge event. Idle uses a separate 250 ms `GetLastInputInfo` check between bursts. Unchanged input can return a deadline without rebuilding a frame. Minimal skips the motif scheduler. Playback, panel expansion and hidden states suspend compact effects. No raw input registration, keyboard hook or pointer hook is involved. After a fullscreen slide, the ribbon has no pending timer. Out-of-context accessibility events detect restoration. If notification registration fails the dispatcher falls back to a one-second monitor check.

For Prism, the seeded scheduler picks a look with a blink, a hopping quarter turn or a double blink. Gestures last 320–500 ms with 4.5–8.5 seconds at rest. After 180 seconds the state interpolates into sleep and switches to 480 ms breaths separated by 9–13 seconds. `Pose::express` applies warning pitch and partial lid closure, or a smile and lift using the existing surge or completion time. Mood has no timer of its own. Sampling stops on the exact resting frame.

## Control Panel

General changes `hover_delay_ms` for the next pointer entry. The state machine uses a single dwell deadline. Click and OLE entry bypass it. Appearance renders the same compact scene at a translated origin. It reads the current status, shows exact charge and schedules a short preview only in response to a choice or replay. `power_animations = false` cancels charge event deadlines without hiding the reading. Music reuses filtered `MediaState` updates. Shelf reads live membership and invalidates clear confirmation on changes. About opens the config file through the shell.

Drawing and clicks use the same per-page rectangles. General reset and Shelf clear are separate actions with 3.5-second deadlines. Navigation cancels both. A closed Control Panel owns no presentation target or pending preview timer. The probe tracks application-owned composition targets independently of driver memory.

## Shelf input and transfer

Mouse-down records the path, hit target, Ctrl state and physical position. Motion over five physical pixels from a card body releases capture and rechecks the path after pruning. A selected origin resolves to the ordered selection, including offscreen paths. An unselected origin resolves to one path. One `DoDragDrop` call exposes a double-NUL-terminated UTF-16 `CF_HDROP` list with copy and link effects. Click release checks that the card identity still matches.

Checkboxes and Ctrl+click toggle membership. Select all and Deselect affect the entire set. Selection changes cancel pending removal. While the non-activating Shelf is open outside a drag, the dispatcher checks Escape every 40 ms and prunes missing paths every two seconds. The first Escape clears any selection. The next dismisses the panel. Keyboard focus remains with the foreground app, which may receive the same key.

## Rendering

A BGRA D3D11 device feeds a premultiplied two-buffer DXGI composition swap chain. DirectComposition attaches the chain to a non-redirected HWND. Direct2D draws in DIPs with per-primitive antialiasing and grayscale DirectWrite text. A native region follows the animated profile with a small antialias margin. The overlay is topmost and non-activating.

The compact clock is centered at every charge level. The Horizon Power Edge measures signed distance from the bottom center along the shell’s straight lip and circular arcs. The Beveled Diving Ribbon closes the outside path with an inset return path. Sample its curved portion at intervals of at most 0.4 DIP and include the exact tangent and taper breakpoints. Both 2.2 DIP edges taper to zero thickness and opacity. The track and active fill each use a single geometry. Project gradient stops from arc distance into brush space to keep symmetric sweeps and warning highlights inside the fill. Expanded utility uses five fractional ticks. Neither view formats a battery percentage.

Kubo uses an orthographic projection. Rotate four vertical cube edges by yaw and pitch, then reuse their endpoints for the glass crown, walls and seams. Map the visor silhouette through the four corners of each wall in local UV coordinates. The wall midpoint gives the facing component of its normal. Cull visors at or below 0.15, easing to full opacity at 0.4. Identical local marks make a 90° turn seamless. The Control Panel preview calls the same renderer.

The Kubo shield shares its proportions and paired visors across the SVG, Control Panel emblems and icon generator. `src/platform/brand_icon.rs` supplies the mark geometry and the adaptive monochrome tray DIB. At small sizes the tray uses solid faces and transparent visor cutouts. The build script embeds the seven-size icon group with the Windows resource compiler when present.

Hardware creation falls back to WARP. Unit tests force WARP on a bitmap target independent of DWM. The probe reads the actual swap-chain target before Present. Scale changes and a failed draw recreate device resources from retained CPU images. Eviction follows shelf membership and the current media key. Startup, expanded views and the Control Panel can fault in cold pages. Closing either panel schedules a one-time request to Windows to release cold working-set pages while compact. Requests during a cooldown wait until at least 30 seconds have elapsed since the previous trim. Resident memory varies as pages return.

## Data and failure behavior

The config reader defaults invalid or absent fields and restricts idle delay, hover delay and scale to the UI presets. Earlier idle preset strings are accepted as aliases for Prism and Silk. Saving writes lowercase preset names. Invalid TOML falls back to defaults without a repair write. Shelf JSON is an array of absolute paths. Missing and duplicate entries are pruned on load. With `persist_shelf = false`, startup ignores the saved list and removes it. Switching off keeps live references and selection, skips writes and removes the saved list. Switching on writes current paths. Both stores write a sibling temporary file, sync it and rename it. Removal only changes the list.

SMTC thumbnail decode is capped at 128 pixels on the longest edge. Event subscriptions are released on session change. Async waits are bounded and interruptible on shutdown. Source IDs are used for track identity only. Neither media metadata nor image pixels are written to application storage.

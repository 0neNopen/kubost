# Kubost engineering contract

Kubost is an MIT-licensed, offline-capable Windows 11 Dynamic Notch written in Rust. Start with [the product contract](docs/PRD.md), [design system](docs/DESIGN_SYSTEM.md) and [architecture](docs/ARCHITECTURE.md). Keep the package, assets, tests and documentation standalone.

## Working tree and host

1. Inspect `git status --short --branch` and `git rev-parse HEAD main` before editing. Branch new work from local main. Continue on the assigned feature branch when it already exists. Phase 5 (1.5.0) starts on `feat/phase5-shelf-qr-powerhouse` at base `5d8baf0`.
2. Preserve existing work, including untracked source files. Leave changes unstaged and uncommitted for the lead reviewer. Never edit main, commit, push, merge, rebase or discard another contributor’s changes.
3. Leave other running apps, the real roaming profile, Registry Run values, taskbar visibility and system animation preferences alone. Never launch the normal executable for automated verification. Build releases under `target/phase5-release`.
4. Use temporary directories, synthetic data, the offscreen probe and PID-scoped observations. Capture only Kubost’s own render targets. Do not send real commands to players, launch files, register sign-in, interact with third-party drop targets or capture the desktop during tests. Let the probe clean up its own disposable files, windows, workers and COM objects.

## Product and visual scope

- Use the locked native stack. Keep Windows bindings at 0.62 and Taffy at 0.7. Retain offline builds. Avoid new crates. Use Win32, DirectComposition, Direct2D, DirectWrite and native OLE. No WebView2, Electron, DLL injection or new networking crates. Only the music and sky workers may use native WinHTTP. Keep tests, Clippy and the isolated probe offline with synthetic fixtures. Never query live providers during verification.
- Default to attached Sculpted Obsidian at y = 0 with concave ears. Support an independent floating capsule 7 DIP down and translucent Liquid Glass. Use Windows.UI.Composition for the overlay. Clip its backdrop and all glass paint to the same animated path. Retain a translucent fallback on WARP. Never capture the desktop or apply blur to the entire window.
- Prefer a playing SMTC session across all sessions. Use WASAPI only when no SMTC session is playing. Keep the endpoint event-driven and stop periodic peak checks on inactivity. Test with synthetic session states, captions and provider replies. Never send real transport commands in tests.
- Keep the Midnight Astrolabe dial, city, five schedule strips, header and navigation clear of one another. Test tomorrow’s Subuh against the next day. Keep color semantic. Avoid generic AI styling, neon outlines, rainbow gradients, widgets, unrelated dashboard metrics and paywalls.
- Center the 24-hour clock. Render the **Horizon Power Edge** as a filled **Beveled Diving Ribbon**. Follow the shell from bottom center through 79.2° of both lower corners. Taper the 2.2 DIP core to zero along the surface normal over the final `min(14, span × 0.38)` DIPs on each side. Fade the tips and the 7% white track. Clip paired sweeps and heartbeats to the same geometry. The compact pill omits the host battery percentage. Bluetooth alerts may show a peripheral percentage. The expanded header has five fractional ticks. Exact charge belongs in Control Panel → Appearance.
- External power or full is emerald. Discharging at 20–99% is silver, 11–19% amber and 0–10% coral. Disable burst deadlines when `power_animations` is false. Compact playback retains the ribbon. At 208 DIP, show art, a gently tinted clock and EQ. Headphone Kubo replaces the clock after stillness. A timed line takes priority in a 356 DIP layout. The expanded Music tab grows to 224 DIP for two lyric rows.
- Use Normal, Maximized and Fullscreen on the primary monitor. A maximized captioned window always wins over fullscreen geometry. Ignore cloaked, invisible, minimized and shell windows. Preserve the last classification on own focus. The Stealth Bezel Sliver is 104 × 11 DIP or 118 × 11 during playback. Keep the native region within the lip. Use 1.9 DIP of ribbon, no text and no companion. Hover respects dwell. Click and drag expand directly.
- Defaults enable `shrink_on_maximized` and `online_album_art`. Lyrics require explicit `show_synced_lyrics` opt-in. These settings govern music requests only. Disclose the defaults, providers and local caches. Hash every SMTC thumbnail refresh, retry stale carryover at 500 and 1500 ms, reject icon lookalikes, and allow a matched cover fallback after 750 ms. Validate the request generation before publishing or applying results.
- **Kubo** is the only companion. Ignore the retired style key on load and omit it on save. Project visors in wall-local UV space and cull at facing ≤ 0.15. Keep the glass crown and visor pair consistent in the SVG, seven ICO sizes, tray, Control Panel and preview. Use separate wake, idle, sleep, headphones, power and drag reactions. Avoid competing gestures and preserve late-night warmth.
- The overlay keeps Shelf and Music, optional Weather and Prayer, then Live. Share tab ordering across targets, arrows, wheel and indicators. Music uses filtered Windows media metadata and one calibrated artwork accent. Shelf stores up to 64 path references. Respect `persist_shelf`. Support Ctrl+click, Select all, Escape, guarded removal and a single native copy/link drag for the ordered selection. Never delete source files.
- Keep General, Appearance, Music, Shelf, Sky & Prayer, Live and About in the dedicated native Control Panel. Draw and hit-test with shared bounds. Keep the preview on the production rendering path. Use the validated 80, 120 or 220 ms `hover_delay_ms` for entry. Click and drag bypass dwell.

- The floating sliver is 10 DIP high at y = 4. Keep its native hit region within those bounds. Match shape transitions, input offsets, glints and drag lean to the drawn shell.
- Keep Shelf paging and fractional scrolling separate from tab navigation. Limit WIC to regular non-reparse rasters of at most 25 MiB. Reuse the shared 96 px crop and fall back to a Shell icon.
- QR starts explicitly for five minutes on Wi-Fi. On Internet, bind only to loopback and own the optional Quick Tunnel in a kill-on-close job from creation. Rotate the 128-bit secret on mode changes. Use index-only downloads, allowlisted previews, single byte ranges, bounded uploads and notes. Keep all phone assets local. Stop closes sockets and workers.
- Verification uses temporary files and `127.0.0.1:0` only. Never launch a tunnel, access the system clipboard, or contact live endpoints in tests or the probe. Independently decode both synthetic URLs from the rendered QR pixels. Run `node tools/check-mobile.mjs` for offline client checks.
- Automatic city detection, weather, weather effects and local prayer calculation start enabled. Protect IP-derived location and forecast caches. Automatic lookup uses a six-hour interval, weather 30 minutes. Manual selection and the prayer calculation must work without network access. Use the city time zone, Kemenag RI by default and a ten-minute reminder. Keep the alternate methods selectable.
- Live uses four independent default-on switches. Handle volume changes from WM_DEVICECHANGE, never poll for USB or Bluetooth and keep device I/O off the UI thread. Use RIDEV_INPUTSINK only while the Caps Lock switch is enabled. Ignore other keys inside the message loop. Never hook global input, log keystrokes, inject code or open other app processes.
- Keep Live notifications local to the desktop logon. Accept bounded, sanitized status messages only. Never read agent histories, log message contents or execute hooks. Tests use temporary directories and send WM_COPYDATA only to the isolated probe HWND. Never eject real hardware or control a real player during verification.
- Keep all release artifacts including the probe under `target/phase5-release`. Keep verification offline and all captures outside the repository.

## Module map

| Path | Responsibility |
| --- | --- |
| `src/main.rs` | UI dispatcher, window ownership, worker events, input and side effects |
| `src/core/agents.rs`, `live.rs`, `timer.rs` | Bounded messages, activity, transient feedback, monotonic countdown and completion decision |
| `src/platform/agents.rs`, `hardware.rs` | Same-logon IPC, directory notifications, raw Caps Lock gate and serialized device I/O |
| `src/core/` | Pure state machine, springs, power and motif schedules, events, millisecond lyric timing, QR symbols, weather, solar timing and color |
| `src/config.rs`, `src/shelf_store.rs` | Validated preferences, atomic local storage, stable selection and pruning |
| `src/platform/` | Windows API boundaries, media worker, WinHTTP, enrichment, location caches and temporary QR transfer, Shell STA, OLE, tray, icons, DPI, power and fullscreen |
| `src/ui/` | Renderer, ribbon, contour, kinetic geometry, weather and prayer scenes, QR, shared layout and Control Panel |
| `assets/`, `build.rs`, `examples/brand.rs` | Kubo shield SVG, seven-size ICO, executable resources and reproducible icon generation |
| `docs/` | Behavior, visual rules, architecture and verification procedure |
| `examples/probe.rs`, `tools/verify.ps1` | Synthetic captures, CPU and memory samples, GPU stress and teardown |

## Zero-waste scheduling

Target zero redraws and 0 ms measured CPU between bursts and while fullscreen-hidden. Block in the message pump until an event or the next deadline. Use 16 ms updates only for visible motion. Never introduce continuous 60 fps idle polling or global keyboard or mouse hooks. Use `GetLastInputInfo` for stillness with a 250 ms wake check during rest. Keep the Escape check scoped to the open Shelf. A static lyric line requests only the next boundary, plus 220 ms for the transition. Keep the EQ and progress still between lines. Preserve independent power, input and clock deadlines. End every burst at an exact resting frame. Keep ambient weather bursts finite and suppress them on the maximized strip and hidden notch. Liquid Ripple runs for 480 ms. The QR and focus countdowns only need changes at second boundaries. A paused timer has no deadline. Fullscreen hiding leaves only nonvisual deadlines such as timer completion and working-status expiry. The clock and playback yield to a brief live alert. Release the Control Panel target and its deadlines on close. Keep the settled compact working set below 16 MiB. Report counter resolution, timing windows, trim behavior and any nonzero readings. Record both independent observer and full in-process CPU deltas across the 16 quiet samples.

## Quality gates

Run from the root using a populated Cargo cache. Preserve WARP compatibility on Windows CI. Keep deterministic timing, geometry and storage tests independent of live host state.

```powershell
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
cargo build --release --offline --target-dir target/phase5-release
git diff --check
```

Run the standalone hygiene scan across tracked and untracked sources, tests, documentation, assets and package metadata. Check the reviewer's forbidden names, retired branding and machine-specific identifiers. Report the match count. Keep legacy preference strings confined to migration code and its tests.

For visual or scheduling changes, run the [isolated probe](docs/IMPLEMENTATION_PLAN.md), inspect the native captures, high-DPI ribbon and visor details and 16/20 px tray glyphs and include external paths, test outputs, exact binary size and resource measurements in the handoff. Verify branch pointers, staged files and untracked additions before handing off.

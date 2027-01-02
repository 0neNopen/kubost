# Kubost 1.5.0 implementation and validation

## Delivery sequence

1. Establish the Kubost package, locked native dependencies, icon resources, Windows build and local data formats.
2. Specify separate motif and power deadlines with injected time and deterministic seeds. Check the 20% and 10% boundaries, completion, replug, pause and interrupted transitions.
3. Connect the Win32 dispatcher, composition targets, Direct2D shell and shared layout. Exercise drawing with WARP.
4. Integrate foreground geometry, multi-session SMTC events and native audio fallback, bounded decoding and Shell image extraction.
5. Connect Select all, Ctrl+click and ordered multi-path OLE transfer. Check single and batch removal, Escape, the Control Panel and the tray. Validate teardown and temporary-file cleanup.
6. Run the [contributor gates](../CONTRIBUTING.md) and inspect isolated captures before review.

## Acceptance checks

- Verify the Beveled Diving Ribbon on the Horizon Power Edge at 0, 8, 18, 20, 50, 60, 85 and 100 percent. Test both joins, signed symmetry, 79.2° bounds, shell containment and a monotonic taper from 2.2 DIP to zero. Inspect the opacity fade on both curved tips. Compare rendered clock pixels between levels to catch any battery label on the notch.
- Check Kubo’s startup, four gestures and sleep against deterministic timestamps. Rotate through 360° to test the wall mapping, foreshortening, quarter-turn symmetry and visor culling at 0.15. Check warning lids, charging smiles, crown color and sleep lines. Verify that the power expression adds no deadline.
- Round-trip `hover_delay_ms`, `power_animations` and `persist_shelf` with temporary files. Check the retired percentage key, invalid delays, disabled motion and switching storage in both directions.
- Test all seven Control Panel pages with WARP. Check that every target is disjoint, each preview changes on replay, the two confirmations are independent and deadlines stop at rest.

## Phase 5 checks

- Build 1.5.0 under `target/phase5-release` with the offline cache. Compare Cargo.lock with main allowing only the package version to change.
- Decode both rendered QR samples using the independent reader in `tools/qr_check.rs`. Check function patterns, format, version fields, parity per block, URL bytes and the 152-byte boundary. Test tunnel origin parsing and fixed arguments with synthetic input. Never start cloudflared or write the host clipboard during verification.
- Use temporary files and loopback only for preview allowlists, Range responses, attachment access, metadata escaping, uploads, text limits and interruption. Run `node tools/check-mobile.mjs` with no packages or browser to exercise the embedded JavaScript against synthetic elements, file lists and upload progress.
- Inspect the ten Shelf captures in the gallery. Check first and last positions in both materials, real WIC thumbnails from generated rasters, both QR modes, connecting and missing-helper states, and compact link and note feedback. Check fractional scrolling, clamping and disjoint hit regions. Repeat the full quiet, teardown and GPU gates.

## Phase 4 regression checks
- Exercise the real composition path adapter at fractional and double scale. Read the installed clip back from the sprite, rasterize its physical geometry and compare it with the independent DIP shell and foreground alpha. Require zero paint in all transparent exterior pixels and nonempty coverage. Check attached ears, floating gap, both slivers, lean and slide. This does not test cross-window backdrop availability on a live desktop.
- Use fixtures only for selection, exclusion, suffixes, dashes, commas, silence, mute, swapped matches, errors and cached misses. Never enumerate host sessions or send transport keys during verification.
- Check the dial and all five strips at three times of day, including tomorrow’s Subuh. Assert disjoint text, city, divider, rows, header and navigation. Compare repeat captures byte for byte.

## Phase 3B checks

- Run the checks in [Quality gates](../AGENTS.md#quality-gates) including the standalone hygiene scan. Confirm the only lockfile version change is the local package. Keep all review artifacts outside the tree.
- Test status parsing, control stripping, size and filename rejection, stale timestamps, drop replacement in a temporary directory, watcher cancellation and single-use sleep music decisions. Use synthetic drive masks, byte properties, Caps transitions and a stub storage sequence. Never register a raw sink, enumerate real hardware, eject media or connect to a player in the probe.
- Verify the five shared tab rectangles, clock, each tick, Kubo, gear, two-column controls and seven sidebar targets at rest. Check single-second boundaries during playback, no visual ticks while hidden and no paused timer deadlines. Inspect long labels and high-DPI captures.
- The isolated window receives three WM_COPYDATA round trips with synthetic CLI input. The resource process includes an idle hardware worker and a watcher rooted at a disposable directory. LivePaused measures a paused countdown beside a working status. AgentRest measures compact rest after the transient. The script also checks the original settled samples, child counts, trim cooldown and 120-cycle GPU pass. Open `index.html` in its external output directory.

## Phase 3A checks

- Compare attached and floating shells over white and dark test mattes with each material. Confirm the floating sliver occupies y = 4 through 14 DIP and leaves the upper gap open. Verify cursor glint and contour lean with synthetic positions.
- Encode versions 2–8 and verify format, quiet zones, deterministic output and parity. Test the server only at `127.0.0.1:0` with temporary files. Verify wrong links, indexed downloads, split multipart delimiters, safe naming, per-file limits, interruption, Stop and expiry. The probe uses a reserved test URL without binding a socket.
- Verify six moods, offline zone conversion, cache intervals, solar order, date rollover, countdown, arrival and the optional tab order. Cover all six expanded layouts and both city picker layouts with disjoint bounds.
- The build retains the locked dependency graph. Windows features add cryptographic randomness and native time-zone support. Run the offline gates with `target/phase5-release` and the extended GPU check.

## Playback and input regression checks

- Classify decorated maximization, top-center coverage behind a floating window, shell classes, hidden and cloaked windows, secondary displays and fullscreen. Verify the Stealth Bezel Sliver’s native polygon at several scales and bloom on hover, click or drag.
- Check Kubo’s projected headset, nod, sleep letters, low-power moods and drag response. Check the removed style setting loads without resetting unrelated preferences.
- Verify compact and expanded timed lines at rest and during the 220 ms transition. WARP compares pixels outside lyric rows and layout tests check disjoint rectangles. Keep the 1.9 DIP sliver and 2.2 DIP regular ribbon visible in music.
- Use synthetic LRC, JSON replies, WIC pixels, byte hashes, cache entries and injected timelines. Exercise 404 fallback, 429 backoff, stale retries, icon rejection, generation invalidation, matching and cache expiry. Never call a provider or inspect a real player in tests or the probe. The production worker uses native WinHTTP with no additional crate. Synced lyrics require opt-in. Art fallback starts enabled.

## Brand assets

Run `cargo run --offline --release --example brand --target-dir target/phase5-release` after changing Kubo’s icon geometry. Keep the SVG shield and Control Panel emblems in sync. Compare the paired visors across all seven sizes and check the 16 and 20 px tray cutouts at actual size. Rebuild the release executable and inspect resource group 101 and its referenced icon payloads. Verify light and dark tray contrast.

## Isolated probe

From the repository root in PowerShell, run the following after the normal release build.

```powershell
cargo build --offline --release --example probe --target-dir target/phase5-release
.\tools\verify.ps1
```

The script prints a temporary output directory. The capture process creates synthetic files in a disposable directory, checks Shell icon decoding separately, then renders fixed landscape thumbnails, native paper glyphs and generated album art. Use `-CapturesOnly` to skip the resource phase when iterating on a drawing. The numbered PNGs and `kubo-*` frames come from the application’s own render targets at 2× on a neutral matte. The `detail-*` PNGs redraw the same scenes with WARP at 6× for inspection. Tray PNGs show the native DIB on synthetic backgrounds. No desktop pixels are captured.

| Captures | Review |
| --- | --- |
| astrolabe-* | Obsidian and glass before Subuh, before Ashar and after Isya |
| clip-* | Six silhouettes against a white matte, paired with the installed geometry check |
| external-player | Synthetic title with generated cover and estimated lyric clock |
| live-* | USB with Eject and both outcomes, Caps on and off, headset charge, long labels, agent states, local notification, countdown, completion, idle and active materials and Live settings |
| attached-*, floating-*, hover-glint | Both materials over dark and white, sliver gap and reflection |
| qr-*, magnet, ripple | Synthetic transfer, count and drop motion |
| weather-*, kubo-sunglasses, kubo-umbrella | Weather scenes, accessories and splashes |
| prayer-*, pre-adhan | Dawn, noon, dusk, night, reminder and arrival |
| sky-*, city-list, appearance-glass | Location modes, built-in choices, shape and material |
| 01–05 | Boot line, unfolding cube, blink, hop, glance, centered clock and 60% ribbon |
| 06–13 | Surge, full shimmer and rest, 20% boundary and both warnings at peak and rest |
| 14–21 | Kubo at rest and in warning states |
| kubo-* | Rest, glance, blink, turn, double blink, charging, full, low, critical and sleep |
| detail-* | Both diving tips at 8%, 18%, 60% and 100%, sweep around the corners and Kubo, headset and sliver views |
| 23–27 | Media lip, album tint, timeline, missing art, missing session and empty Shelf |
| 28–32 | Select all, partial and full selection, confirmation, separated corner controls and drop highlight |
| 33–35 | Precision Micro-Ticks with no battery percentage text |
| 36–40 | General, Appearance with Kubo, Music, Shelf and About with the unified mark |
| 41–43 | Wake, listening and sleep preview states |
| sliver-* | Full, 60%, critical and playing |
| phones-* | Headphones and track-change nod |
| lyrics-* | Active compact line, transition and expanded two-line layout |
| tray-* | Light and dark tray marks at 16, 20 and 32 px |

A fresh process creates a noninteractive offscreen window with the production ribbon, OLE target, icon worker, device, timer and message pump. It reads the idle API but substitutes deterministic ages for the state transitions. A fixed seed leaves enough rest for five-second samples of Active, charging, full, low, idle Kubo, deep sleep, both maximized slivers, static compact and expanded lyrics and fullscreen-hidden states. For the static lyric sample, include synthetic album art, open a session, respect the normal working-set trim cooldown and render another line before starting the measurement. The critical state has a three-second sample to fit between its 4.5-second warning deadlines. After Live closes, the normal working-set trim runs at 800 ms. Record CPU and redraws separately for the next 800 ms as pages return. Assert no redraws there, then measure a full five seconds of settled AgentRest with the independent observer. Fullscreen is simulated by setting the state input. The process does not install a tray icon, access sign-in settings, inspect live sessions or load roaming data.

During capture, a separate copy of the probe owns the receiver window. Its PID is checked before sending each synthetic CLI message. The receiver checks all three decoded payloads and exits before resource sampling.

The harness reports process CPU deltas from GetProcessTimes, presentation and message counts, working set and private resident pages via QueryWorkingSet. It also reports UI thread time and raw process and thread cycles for diagnosis. The separate observer reads the entire probe’s CPU counter 500 ms into each sample and again four seconds later (two seconds for Critical). Reject missing samples, measurements that overrun the blocked pump, any nonzero observer delta, redraws, browser children or a settled compact working set of 16 MiB or more. Also fail on any nonzero full five- or three-second in-process CPU delta and report both sets of readings. Initial glass compilation and the first media session can each schedule a one-time trim at settle (+800 ms). Subsequent session starts and panel closes share the normal 30-second cooldown. There is no periodic trim. It checks for browser runtime child processes scoped to the probe PID. DXGI reports process-local and non-local video memory during 50 expand/collapse cycles with four selected cards and changing album art. The harness checks the image count on every cycle and after clearing. Four target rebuilds exercise scale changes. Five Control Panel lifetimes exercise all seven pages on native targets. Verify the target count returns to baseline and each window is destroyed. Measure five seconds soon after closing, let the 30-second working-set cooldown elapse on the live message pump, then measure five more seconds after returning to active utility. Report both working sets. The probe exits by itself, releasing its windows, COM objects and threads.

Interpret CPU zero at the operating system counter’s resolution. A single scheduler quantum can change a short sample. Record nonzero readings and redraw counts. Working-set results include the application’s normal post-settle trim and exclude live provider services. Compare GPU allocations after warm-up rather than requiring identical byte counts on every driver.

### Extended GPU check

The verification script also runs `.\target\phase5-release\release\examples\probe.exe --gpu` for a longer stress pass. It omits the quiet samples and Control Panel teardown check, cycles through all five tabs 120 times in floating glass with alternating Shelf and synthetic QR views, discards all images, then samples DXGI again after six seconds on the same device. This separates application cache counts from driver-reported allocations.

## Integration review

In a disposable Windows account, check real player session changes, a browser download that exposes a local file, Explorer copy/link drops, display hot-plug, notification-area restart, sign-in registration and fullscreen transitions on both monitors. The synthetic harness cannot establish compatibility with each receiver or player.

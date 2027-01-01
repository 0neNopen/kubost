# Kubost 1.2.0 implementation and validation

## Delivery sequence

1. Establish the Kubost package, locked native dependencies, icon resources, Windows build and local data formats.
2. Specify separate motif and power deadlines with injected time and deterministic seeds. Check the 20% and 10% boundaries, completion, replug, pause and interrupted transitions.
3. Connect the Win32 dispatcher, DirectComposition target, Direct2D shell and shared layout. Exercise drawing with WARP.
4. Integrate foreground geometry, current-session SMTC events, bounded decoding and Shell image extraction.
5. Connect Select all, Ctrl+click and ordered multi-path OLE transfer. Check single and batch removal, Escape, the Control Panel and the tray. Validate teardown and temporary-file cleanup.
6. Run the [contributor gates](../CONTRIBUTING.md) and inspect isolated captures before review.

## Acceptance checks

- Verify the Beveled Diving Ribbon on the Horizon Power Edge at 0, 8, 18, 20, 50, 60, 85 and 100 percent. Test both joins, signed symmetry, 79.2° bounds, shell containment and a monotonic taper from 2.2 DIP to zero. Inspect the opacity fade on both curved tips. Compare rendered clock pixels between levels to catch any battery label on the notch.
- Check Kubo’s startup, four gestures and sleep against deterministic timestamps. Rotate through 360° to test the wall mapping, foreshortening, quarter-turn symmetry and visor culling at 0.15. Check warning lids, charging smiles, crown color and sleep lines. Verify that the power expression adds no deadline.
- Round-trip `hover_delay_ms`, `power_animations` and `persist_shelf` with temporary files. Check the retired percentage key, invalid delays, disabled motion and switching storage in both directions.
- Test all six Control Panel pages with WARP. Check that every target is disjoint, each preview changes on replay, the two confirmations are independent and deadlines stop at rest.

## Phase 3A checks

- Compare attached and floating shells over white and dark test mattes with each material. Confirm the floating sliver occupies y = 4 through 14 DIP and leaves the upper gap open. Verify cursor glint and contour lean with synthetic positions.
- Encode versions 2–6 and verify format, quiet zones, deterministic output and parity. Test the server only at `127.0.0.1:0` with temporary files. Verify wrong links, indexed downloads, split multipart delimiters, safe naming, per-file limits, interruption, Stop and expiry. The probe uses a reserved test URL without binding a socket.
- Verify six moods, offline zone conversion, cache intervals, solar order, date rollover, countdown, arrival and the optional tab order. Cover all six expanded layouts and both city picker layouts with disjoint bounds.
- The build retains the locked dependency graph. Windows features add cryptographic randomness and native time-zone support. Run the offline gates with `target/phase3a-release` and the extended GPU check.

## Playback and input regression checks

- Classify decorated maximization, top-center coverage behind a floating window, shell classes, hidden and cloaked windows, secondary displays and fullscreen. Verify the Stealth Bezel Sliver’s native polygon at several scales and bloom on hover, click or drag.
- Check Kubo’s projected headset, nod, sleep letters, low-power moods and drag response. Check the removed style setting loads without resetting unrelated preferences.
- Verify compact and expanded timed lines at rest and during the 220 ms transition. WARP compares pixels outside lyric rows and layout tests check disjoint rectangles. Keep the 1.9 DIP sliver and 2.2 DIP regular ribbon visible in music.
- Use synthetic LRC, JSON replies, WIC pixels, byte hashes, cache entries and injected timelines. Exercise 404 fallback, 429 backoff, stale retries, icon rejection, generation invalidation, matching and cache expiry. Never call a provider or inspect a real player in tests or the probe. The production worker uses native WinHTTP with no additional crate. Synced lyrics require opt-in. Art fallback starts enabled.

## Brand assets

Run `cargo run --offline --release --example brand --target-dir target/phase3a-release` after changing Kubo’s icon geometry. Keep the SVG shield and Control Panel emblems in sync. Compare the paired visors across all seven sizes and check the 16 and 20 px tray cutouts at actual size. Rebuild the release executable and inspect resource group 101 and its referenced icon payloads. Verify light and dark tray contrast.

## Isolated probe

From the repository root in PowerShell, run the following after the normal release build.

```powershell
cargo build --offline --release --example probe --target-dir target/phase3a-release
.\tools\verify.ps1
```

The script prints a temporary output directory. The capture process creates synthetic files in a disposable directory, decodes Shell icons and draws a generated landscape as album art. Use `-CapturesOnly` to skip the resource phase when iterating on a drawing. The numbered PNGs and `kubo-*` frames come from the application’s own render targets at 2× on a neutral matte. The `detail-*` PNGs redraw the same scenes with WARP at 6× for inspection. Tray PNGs show the native DIB on synthetic backgrounds. No desktop pixels are captured.

| Captures | Review |
| --- | --- |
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

A fresh process creates a noninteractive offscreen window with the production ribbon, OLE target, icon worker, device, timer and message pump. It reads the idle API but substitutes deterministic ages for the state transitions. A fixed seed leaves enough rest for five-second samples of Active, charging, full, low, idle Kubo, deep sleep, both maximized slivers, static compact and expanded lyrics and fullscreen-hidden states. For the static lyric sample, include synthetic album art, open a session, let the normal working-set trim occur and render another line before starting the measurement. The critical state has a three-second sample to fit between its 4.5-second warning deadlines. Fullscreen is simulated by setting the state input. The process does not install a tray icon, access sign-in settings, inspect live sessions or load roaming data.

The harness reports process CPU deltas from GetProcessTimes, presentation and message counts, working set and private resident pages via QueryWorkingSet. It checks for browser runtime child processes scoped to the probe PID. DXGI reports process-local and non-local video memory during 50 expand/collapse cycles with four selected cards and changing album art. The harness checks the image count on every cycle and after clearing. Four target rebuilds exercise scale changes. Five Control Panel lifetimes exercise all six pages on native targets. Verify the target count returns to baseline and each window is destroyed. Measure five seconds soon after closing, let the 30-second working-set cooldown elapse on the live message pump, then measure five more seconds after returning to active utility. Report both working sets. The probe exits by itself, releasing its windows, COM objects and threads.

Interpret CPU zero at the operating system counter’s resolution. A single scheduler quantum can change a short sample. Record nonzero readings and redraw counts. Working-set results include the application’s normal post-settle trim and exclude live provider services. Compare GPU allocations after warm-up rather than requiring identical byte counts on every driver.

### Extended GPU check

Run `.\target\phase3a-release\release\examples\probe.exe --gpu` for a longer stress pass. It omits the quiet samples and Control Panel teardown check, cycles through all four tabs 120 times in floating glass with alternating Shelf and synthetic QR views, discards all images, then samples DXGI again after six seconds on the same device. This separates application cache counts from driver-reported allocations.

## Integration review

In a disposable Windows account, check real player session changes, a browser download that exposes a local file, Explorer copy/link drops, display hot-plug, notification-area restart, sign-in registration and fullscreen transitions on both monitors. The synthetic harness cannot establish compatibility with each receiver or player.

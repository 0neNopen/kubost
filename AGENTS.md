# Kubost engineering contract

Kubost is an MIT-licensed, offline Windows 11 Dynamic Notch written in Rust. Start with [the product contract](docs/PRD.md), [design system](docs/DESIGN_SYSTEM.md) and [architecture](docs/ARCHITECTURE.md). Keep the package, assets, tests and documentation standalone.

## Working tree and host

1. Inspect `git status --short --branch` and `git rev-parse HEAD main` before editing. Branch new work from local main. Continue on the assigned feature branch when it already exists. Phase 1 lives on `feat/phase1-kubost-rebuild` at base `b4ce13e`.
2. Preserve existing work, including untracked source files. Leave changes unstaged and uncommitted for the lead reviewer. Never edit main, commit, push, merge, rebase or discard another contributor’s changes.
3. Leave other running apps, the real roaming profile, Registry Run values, taskbar visibility and system animation preferences alone. Never launch the normal executable for automated verification. Build releases under `target/phase1-release`.
4. Use temporary directories, synthetic data, the offscreen probe and PID-scoped observations. Capture only Kubost’s own render targets. Do not send real commands to players, launch files, register sign-in, interact with third-party drop targets or capture the desktop during tests. Let the probe clean up its own disposable files, windows, workers and COM objects.

## Product and visual scope

- Use the locked native stack. Keep Windows bindings at 0.62 and Taffy at 0.7. Retain offline builds. Avoid new crates. Use Win32, DirectComposition, Direct2D, DirectWrite and native OLE. No WebView2, Electron, DLL injection or network dependency.
- Preserve Sculpted Obsidian, a top edge at y = 0, concave ears, antialiased corners and subtle depth. Keep color semantic. Avoid generic AI styling, neon outlines, rainbow gradients, widgets, unrelated dashboard metrics and paywalls.
- Center the 24-hour clock. Render the **Horizon Power Edge** as a filled **Beveled Diving Ribbon**. Follow the shell from bottom center through 79.2° of both lower corners. Taper the 2.2 DIP core to zero along the surface normal over the final `min(14, span × 0.38)` DIPs on each side. Fade the tips and the 7% white track. Clip paired sweeps and heartbeats to the same geometry. The compact pill has zero percentage text. The expanded header has five fractional ticks. Exact charge belongs in Control Panel → Appearance.
- External power or full is emerald. Discharging at 20–99% is silver, 11–19% amber and 0–10% coral. Disable burst deadlines when `power_animations` is false. Compact playback owns the lip.
- Prism is **Kubo**, the living isometric cube. Project visors in wall-local UV space, cull at facing ≤ 0.15 and preserve four-way rotational symmetry. Keep the glass crown and paired visors consistent across the app, SVG, seven ICO sizes, adaptive tray cutouts, Control Panel and preview. Preserve Orbit, Silk and Minimal. Motifs belong to startup and true stillness, plus the explicit Control Panel preview. Active work returns to utility. Choose a look and blink, a hopping quarter turn or a double blink for 320–500 ms after 4.5–8.5 seconds at rest. Sync joy to charging and full sweeps. Low charge relaxes the lids. After 180 seconds Kubo settles lower with both walls visible and breathes every 9–13 seconds.
- The overlay has two tabs. Music uses filtered Windows media metadata and one calibrated artwork accent. Shelf stores up to 64 path references. Respect `persist_shelf`. Support Ctrl+click, Select all, Escape, guarded removal and a single native copy/link drag for the ordered selection. Never delete source files.
- Keep General, Appearance, Music, Shelf and About in the dedicated native Control Panel. Draw and hit-test with shared bounds. Keep the preview on the production rendering path. Use the validated 80, 120 or 220 ms `hover_delay_ms` for entry. Click and drag bypass dwell.

## Module map

| Path | Responsibility |
| --- | --- |
| `src/main.rs` | UI dispatcher, window ownership, worker events, input and side effects |
| `src/core/` | Pure state machine, springs, power and motif schedules, events and color |
| `src/config.rs`, `src/shelf_store.rs` | Validated preferences, atomic local storage, stable selection and pruning |
| `src/platform/` | Windows API boundaries, media worker, Shell STA, OLE, tray, icons, DPI, power and fullscreen |
| `src/ui/` | Renderer, ribbon, contour, kinetic geometry, shared layout and Control Panel |
| `assets/`, `build.rs`, `examples/brand.rs` | Kubo shield SVG, seven-size ICO, executable resources and reproducible icon generation |
| `docs/` | Behavior, visual rules, architecture and verification procedure |
| `examples/probe.rs`, `tools/verify.ps1` | Synthetic captures, CPU and memory samples, GPU stress and teardown |

## Zero-waste scheduling

Target zero redraws and 0 ms measured CPU between bursts and while fullscreen-hidden. Block in the message pump until an event or the next deadline. Use 16 ms updates only for visible motion. Never introduce continuous 60 fps idle polling or global keyboard or mouse hooks. Use `GetLastInputInfo` for stillness with a 250 ms wake check during rest. Keep the Escape check scoped to the open Shelf. End every burst at an exact resting frame. Release the Control Panel target and its deadlines on close. Keep the settled compact working set below 15 MiB. Report counter resolution, timing windows, trim behavior and any nonzero readings.

## Quality gates

Run from the root using a populated Cargo cache. Preserve WARP compatibility on Windows CI. Keep deterministic timing, geometry and storage tests independent of live host state.

```powershell
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
cargo build --release --offline --target-dir target/phase1-release
git diff --check
```

Run the standalone hygiene scan across tracked and untracked sources, tests, documentation, assets and package metadata. Check the reviewer's forbidden names, retired branding and machine-specific identifiers. Report the match count. Keep legacy preference strings confined to migration code and its tests.

For visual or scheduling changes, run the [isolated probe](docs/IMPLEMENTATION_PLAN.md), inspect the native captures, high-DPI ribbon and visor details and 16/20 px tray glyphs and include external paths, test outputs, exact binary size and resource measurements in the handoff. Verify branch pointers, staged files and untracked additions before handing off.

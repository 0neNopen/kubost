# Changelog

## 1.5.0 · Phase 5

- Share a Shelf selection for five minutes over Wi-Fi or an optional Cloudflare Quick Tunnel. Internet mode uses a loopback listener and a Windows job. QR capacity now reaches 152 bytes at version 8-M.
- Browse eight files per page on a phone with category counts, search, separate previews and downloads, media seeking, upload progress and notes sent to the laptop clipboard.
- Scroll across Shelf with a precision touchpad, step through four cards at a time and recognize local images from rounded WIC thumbnails.
- Added synthetic QR pixel decoding, loopback protocol tests, offline client checks and ten native captures. Release builds use `target/phase5-release` with no additional crates.

## 1.4.0 · Phase 4

- Replaced rectangular window blur with a composition backdrop clipped to the animated shell, a lighter glass veil and a shared foreground mask.
- Prefer playing sessions across Windows media controls. Recognize eligible title-based players on the default audio output with a two-second silence hold, targeted controls and one reversed metadata check after a miss.
- Replaced the Prayer arch with the blue Midnight Astrolabe and five aligned schedule rows. After Isya, show the next day’s Subuh.
- Added isolated clip, player and prayer fixtures and independent CPU observation. Build under `target/phase4-release`. No new external package was added.

## 1.3.0 · Phase 3B

- Added Live after Prayer and a seventh Control Panel page with separate USB, Caps Lock, Bluetooth and coding agent switches.
- Added removable drive alerts and background safe eject, a Caps Lock indicator and connected Bluetooth battery levels where Windows exposes them.
- Added a focus countdown with a cyan diving ribbon, pause, presets, five-minute adjustments and optional music pause on completion.
- Added same-logon notifications and coding agent updates via CLI or local JSON drops. Working entries expire after 30 minutes.
- Extended the offline probe, gallery, idle measurements and five-tab GPU stress pass. The external dependency graph is unchanged. Release builds use `target/phase3b-release`.

## 1.2.0 · Phase 3A

- Added independent Attached and Floating silhouettes and Obsidian and Liquid Glass materials, a floating sliver and pointer-driven reflections.
- Added a temporary browser-based QR transfer session to Shelf, plus magnetic drag and a 480 ms drop ripple.
- Added optional Weather and Prayer tabs, page controls and a sixth Control Panel page. Automatic IP-based location and Open-Meteo weather start enabled. The manual picker includes 14 offline cities.
- Added local Kemenag RI, MWL and ISNA calculations, a celestial arc, reminders and arrival announcements.
- Kept the dependency set unchanged. Added Windows features for system randomness and offline time-zone conversion.

## 1.1.0

- Added the Stealth Bezel Sliver and an option to keep the regular notch over maximized windows.
- Kept time and charge visible during compact music. Added a timed lyric strip and a two-line expanded view. LRCLIB lookups are opt-in.
- Made Kubo the sole companion, with projected headphones, track-change nods, drifting sleep letters and Shelf reactions. Existing configuration files continue to work.
- Revalidate local cover bytes and reject stale art and app icons. Added an independently switchable iTunes and Deezer fallback, on by default, and bounded local caches. Both online features use native WinHTTP.

## 1.0.0

First Kubost release for Windows 11.

- Shaped the Horizon Power Edge into a Beveled Diving Ribbon. Its 2.2 DIP core tapers to zero at both tips. Charging sweeps and warning pulses stay inside the curved fill. The compact clock and expanded header omit percentage text. Five fractional ticks show charge in the header.
- Introduced **Kubo**, the living cube. Projected face visors blink, glance and smile under a glass crown. Kubo hops through a quarter turn and settles into breathing sleep after three minutes. The SVG, seven Windows icon sizes, adaptive tray glyph, Control Panel and live preview share the same mark. Motion uses brief scheduled bursts.
- Preserved existing delay, scale and other preferences when loading previous idle preset names.
- Added a native media player with Windows session controls, filtered metadata, artwork color and optional timeline.
- Added a persistent two-way OLE shelf with four visible cards, background Shell images and guarded clearing. Select all or Ctrl+click individual cards to drag or remove a group.
- Added monitor-aware fullscreen hiding, sign-in control and a five-page native Control Panel. General, Appearance, Music, Shelf and About include a replayable preview, exact charge, current session and storage controls.
- Added `hover_delay_ms` with an initial 120 ms delay, `power_animations` for optional charge bursts and `persist_shelf` to choose whether references survive restarts. Both switches default to on. Older config files retain compatible preferences.
- Added deterministic state tests, WARP rendering checks, a synthetic probe and Windows CI.

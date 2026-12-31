# Changelog

## 1.0.0

First Kubost release for Windows 11.

- Shaped the Horizon Power Edge into a Beveled Diving Ribbon. Its 2.2 DIP core tapers to zero at both tips. Charging sweeps and warning pulses stay inside the curved fill. The compact clock and expanded header omit percentage text. Five fractional ticks show charge in the header.
- Introduced **Kubo**, the living cube in Prism. Projected face visors blink, glance and smile under a glass crown. Kubo hops through a quarter turn and settles into breathing sleep after three minutes. The SVG, seven Windows icon sizes, adaptive tray glyph, Control Panel and live preview share the same mark. Prism, Orbit and Silk use brief, scheduled motion. Minimal keeps the clock in view.
- Preserved existing delay, scale and other preferences when loading previous idle preset names.
- Added a native media player with Windows session controls, filtered metadata, artwork color and optional timeline.
- Added a persistent two-way OLE shelf with four visible cards, background Shell images and guarded clearing. Select all or Ctrl+click individual cards to drag or remove a group.
- Added monitor-aware fullscreen hiding, sign-in control and a five-page native Control Panel. General, Appearance, Music, Shelf and About include a replayable preview, exact charge, current session and storage controls.
- Added `hover_delay_ms` with an initial 120 ms delay, `power_animations` for optional charge bursts and `persist_shelf` to choose whether references survive restarts. Both switches default to on. Older config files retain compatible preferences.
- Added deterministic state tests, WARP rendering checks, a synthetic probe and Windows CI.

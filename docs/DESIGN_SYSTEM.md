# Design system

## Surface and spacing

All dimensions below are device-independent pixels. Multiply Windows DPI by the selected scale. Keep the top edge at zero, including on fractional scales. The upper curves turn inward from the bezel. The lower corners use circular arcs tangent to the lip and sidewalls. The shell shades from `#070709` into `#121216` with an inset white lip at 11% opacity and one physical pixel of thickness.

| Surface | Size | Contents |
| --- | --- | --- |
| Utility and companion | 156 × 32 | Center the clock or motif. Keep numerical charge off the notch. |
| Compact media | 208 × 32 | 20 × 20 cover, three 2.7-wide bars and quiet space between. |
| Expanded | 416 × 190 | Two segments on the left, utility and a vector gear on the right. |
| Shelf | Four 89 × 92 cards, gaps of 8 | Put the checkbox at top left and × at top right. Keep filename and size on separate lines. |
| Music | 64 × 64 cover with radius 12 | One title, one artist, three controls and a 3-high timeline. |
| Control Panel | 640 × 460 client area | Five sections share a 174-wide sidebar and a 466-wide content pane. |

Use Segoe UI with semibold emphasis, tabular numerals, single-line clipping and DirectWrite character ellipsis. Primary text and motion geometry use `#EFF2F7`, secondary text `#AAAAB4` and small details `#92929E`.

## Horizon Power Edge

Draw the **Beveled Diving Ribbon** as a closed Direct2D fill. Use the shell itself as the outer boundary at y = height. Follow the straight bottom edge and wrap 79.2° up each corner. One half measures `H = max(width/2 − r, 0) + r × 0.88 × π/2`, using the shell radius r. Charge fraction p sets `span = p × H` on both sides of center.

Inset the inner edge 2.2 along the inward normal. Over the last `min(14, 0.38 × span)` on each end, reduce thickness linearly to zero at the outer rim. This produces a triangular bevel on the flat and follows the normal around each bend. Ease opacity to zero in eight steps per tip. Apply the same treatment to a full white track at 7% opacity. At zero only the track remains. Keep the sweeps and double heartbeat inside the active fill.

Hide power details if Windows supplies no battery reading. Five 2.2 × 9 rounded Precision Micro-Ticks in the expanded header are separated by 1.8. Each represents 20 percentage points and fills from the bottom. Neither compact nor expanded utility contains percentage text.

| Reading | Fill and motion |
| --- | --- |
| Discharging at 20–99% | Warm silver `#F2F4F8` at 62% opacity along the edge. |
| External power or 100% | Emerald `#30D158`. Sweep from the center to both endpoints over 800 ms on connection. Reaching full or connecting at full sends two highlights outward over 1,100 ms. |
| Discharging at 11–19% | Amber `#FF9F0A`. Two beats in 600 ms every eight seconds. |
| Discharging at 0–10% | Coral `#FF453A`. Two beats in 600 ms every 4.5 seconds. |

Lift the color of the short ribbon during each heartbeat. With `power_animations` off, keep the static reading and warning posture. Compact media takes over the lip while playing and during the pause grace period.

## Artwork

Cluster sufficiently opaque, chromatic cover pixels by quantized RGB. Use the most populated bin and bound its channel spread and linearized relative luminance. A single tint drives bars, progress, cover stroke, lower lip and a radial wash with peak opacity 15.5%. Neutral artwork, disabled color or inactive playback returns the tint to neutral. Track changes interpolate over 480 ms.

## Brand and motion

**Kubo** is the face of Kubost and the character in Prism. Frame the isometric cube in a dark bezel shield for the SVG, seven app icon sizes and Control Panel marks. Preserve the central ridge, luminous crown and symmetrical visor pair. Use solid monochrome faces with transparent cutouts in the adaptive tray glyph. Check both light and dark backgrounds at 16 and 20 pixels.

Start at 45° yaw and about 35.26° pitch. Project each capsule onto its wall, fading it as that face turns away. Keep the resting crown warm ivory. During an emerald sweep, arch both visors upward, lift the cube and light the crown. A warning warms the crown amber or coral and adds forward pitch and half-closed lids. Sleep lowers the center by 1.6, compresses the height by 12% and dims the crown. Leave both walls visible and the closed visors level.

- At launch, unfold from a fine line, hop about 2, blink twice and look 18° each way. Settle into utility by 1.35 seconds.
- After 4.5–8.5 seconds at rest, Prism glances 16° with a blink, hops through a magnetic 90° turn or blinks twice with a crown shimmer. Each lasts 320–500 ms. After 180 seconds of stillness, leave 9–13 seconds between 480 ms breaths.
- Orbit swaps two satellites around a central orb. Silk sends one crest along a 1.5-wide thread. Both take 320–480 ms after 4.5–8.5 seconds at rest. Minimal keeps the utility display.

## Shelf selection

Sapphire `#0A84FF` identifies the drop zone and selection. Selected cards use a 1.5-wide inset stroke, a 12% wash and a checkmark. Show 16 × 16 checkboxes on hover or for all cards during selection. The 19 × 19 removal target stays opposite. Reserve separate regions for the file or selection count, **Select all** or **Deselect**, and **Remove** or **Clear all**. Confirmation replaces the final label in place.

## Control Panel

Use `#09090C` for the sidebar, `#0D0D10` for the pane and `#131318` for grouped cards with a one-pixel white border at 7% opacity. Pair 16-unit vector icons with text and a muted selected capsule. All pages share the cube mark and version.

- General groups startup, scale, fullscreen, `hover_delay_ms` (80, 120 or 220) and a guarded reset.
- Appearance places a replayable miniature bezel above the style, delay and power switches. The live status row is the only battery percentage label.
- Music pairs the color switch with the current track, artist and metadata-filter caption.
- Shelf presents `persist_shelf`, the count, guarded clear and a folder shortcut.
- About enlarges the cube above the version, technology, license and file shortcut.

## Review

Inspect the top edge and bottom lip at fractional DPI, look for discontinuities during interrupted transitions and verify that long labels cannot touch adjacent controls. Keep the empty states legible without extra metrics, badges or text in compact media.

# Kubost 1.5.0 design system

## Surface and spacing

All dimensions below are device-independent pixels. Multiply Windows DPI by the selected scale. In Attached mode keep the top edge at zero, including on fractional scales. The upper curves turn inward from the bezel. The lower corners use circular arcs tangent to the lip and sidewalls. The shell shades from `#070709` into `#121216` with an inset white lip at 11% opacity and one physical pixel of thickness.

| Surface | Size | Contents |
| --- | --- | --- |
| Utility and companion | 156 × 32 | Center the clock or motif. Keep numerical charge off the notch. |
| Stealth Bezel Sliver | 104 × 11 or 118 × 11 during playback | Charge ribbon only. Playback adds a subtle wash and three centered pulses 2–4 high. |
| Compact media | 208 × 32 | 20 × 20 cover, tinted clock or Kubo, and three 2.7-wide bars. |
| Compact lyrics | 356 × 32 | Cover, a single ellipsized line, 12-unit clock and equalizer. |
| Expanded Music with lyrics | 460 × 224 | Add two lyric rows between controls and the shifted timeline. |
| Expanded | 460 × 206 | Up to five segments on the left, utility and a vector gear on the right. |
| Shelf | Four 96 × 92 cards, gaps of 8 | Put the checkbox at top left and × at top right. Keep filename and size on separate lines. |
| Music | 64 × 64 cover with radius 12 | One title, one artist, three controls and a 3-high timeline. |
| Control Panel | 640 × 460 client area | Seven sections share a 174-wide sidebar and a 466-wide content pane. |

Use Segoe UI with semibold emphasis, tabular numerals, single-line clipping and DirectWrite character ellipsis. Primary text and motion geometry use `#EFF2F7`, secondary text `#AAAAB4` and small details `#92929E`.

## Floating and Liquid Glass

Floating sits at y = 7 with radius 16 compact and 24 expanded. Its maximized capsule sits at y = 4 with radius 5 and height 10. Preserve the 104 or 118 width and scale the native input region along with the drawing. The contact shadow disappears in the sliver. Keep the ribbon on the exact lower curve in both shapes.

Keep the base Liquid Glass veil at 31% smoke over a 14 DIP balanced blur with 1.12 saturation. Use 42% for offscreen or unavailable effects. Draw a 30% white contour, a brighter top Fresnel edge and a localized glint. Add contrast at the glyphs and under colored information. Clip every pass, including the rim, to the same Direct2D path as the compositor backdrop. Check the ears, both slivers and the floating gap on light and dark fixtures.

## Expanded navigation and sky

The header has a segmented switcher for Shelf, Music, Weather, Prayer and Live in that order. Remove disabled segments and dots. The side arrows sit in dedicated gutters. Active indicators measure 16 × 4. Reserve space for Kubo between navigation and time.

Place the count and two small rounded step buttons before QR. Dim unavailable directions. Hide both steppers and the 2.5 DIP track for four or fewer files. The thumb spans four divided by the file count. Place it between the card bottoms and the page dots. Crop local rasters to a centered square with a soft corner and a single physical pixel rim.

Use separate Wi-Fi and Internet segments above the mode, sharing scope and address. For public links show the tunnel domain and access warning. Leave space for progress, a countdown and Stop. A missing helper gets inline installation guidance. Use an emerald confirmation for copied links and notes, amber on clipboard failure. Keep the content private.

On the phone, use dark translucent cards with wrapped names. Give the preview tile its own hit area. Place Preview and a bright Download action together in a distinct footer. Keep category chips scrollable and file pages short. Release media and object URLs when dismissed or replaced.

Use a white QR card with four clear modules and whole-pixel module pitch at rest. Separate QR from the selection and removal controls. A sapphire drag highlight follows a lower contour that leans by at most four units. A 480 ms ripple radiates from the pointer or the center for phone uploads.

Place the weather reading and Celsius range left of a layered vector sky. Warm rays and sunglasses mark clear days. A crescent and stars mark clear nights. Cloud layers soften into fog. Diagonal rain splashes on the lip while Kubo carries an umbrella. Storms add a short electric glint. End motion at a stable pose.

**Midnight Astrolabe** pairs a circular dial with five 220 × 23 DIP schedule strips at a 27 DIP pitch. Use a 54 DIP radius, sapphire halo, a 14% ice-blue hairline and 24 ticks. Sweep clockwise from 12 through #2563EB, #38BDF8 and #BAE6FD to a luminous #F0F9FF orb. Stop moving when the minute transition settles.

Center NEXT or TOMORROW, the bold prayer name, sky-blue tabular time and cool countdown inside the dial. Keep the city below it, clear of the dots. Use dim slate for elapsed rows, hollow azure dots for future rows and a luminous cyan dot for the next. Its capsule fades from #1E3A8A at 45% to #0284C7 at 30% with a one-pixel #38BDF8 rim at 55%. On both materials use white and ice-blue for the active name and right-aligned time.

## Horizon Power Edge

Draw the **Beveled Diving Ribbon** as a closed Direct2D fill. Use the shell itself as the outer boundary at y = height. Follow the straight bottom edge and wrap 79.2° up each corner. One half measures `H = max(width/2 − r, 0) + r × 0.88 × π/2`, using the shell radius r. Charge fraction p sets `span = p × H` on both sides of center.

Inset the inner edge 2.2 along the inward normal. Over the last `min(14, 0.38 × span)` on each end, reduce thickness linearly to zero at the outer rim. This produces a triangular bevel on the flat and follows the normal around each bend. Ease opacity to zero in eight steps per tip. Apply the same treatment to a full white track at 7% opacity. At zero only the track remains. Keep the sweeps and double heartbeat inside the active fill.

Hide power details if Windows supplies no battery reading. Five 2.2 × 9 rounded Precision Micro-Ticks in the expanded header are separated by 1.8. Each represents 20 percentage points and fills from the bottom. Neither compact nor expanded utility contains the host charge as percentage text. Connected accessories can show percentages.

| Reading | Fill and motion |
| --- | --- |
| Discharging at 20–99% | Warm silver `#F2F4F8` at 62% opacity along the edge. |
| External power or 100% | Emerald `#30D158`. Sweep from the center to both endpoints over 800 ms on connection. Reaching full or connecting at full sends two highlights outward over 1,100 ms. |
| Discharging at 11–19% | Amber `#FF9F0A`. Two beats in 600 ms every eight seconds. |
| Discharging at 0–10% | Coral `#FF453A`. Two beats in 600 ms every 4.5 seconds. |

Lift the color of the short ribbon during each heartbeat. With `power_animations` off, keep the static reading and warning posture. Keep this geometry and the power effects during compact media. Use a 1.9 DIP core on the sliver. Bound its ears by 42% of height. Cap its lower radius by the remaining height with a four-unit floor. Draw no text, art or Kubo in the sliver. The native region ends at the same lower edge.

## Live surfaces

Use the original 460 × 206 expanded shell. Place five segments of 49, 50, 64, 56 and 44 units in sequence from x = 32. Keep a separate Kubo slot at x = 304, clock at 348, five ticks from 397 and gear at 428. Share hit geometry with drawing. A hairline at x = 235 separates 32-unit tabular timer digits and controls from three activity rows. Include the drive letter even when the name is clipped. Dim the backing behind colored Live text in Liquid Glass.

Keep alerts on one line at 32 units high. USB reserves a 54 × 22 Eject chip. Caps Lock uses amber for on and silver for off. Bluetooth shows an outlined cell and the accessory charge, with coral through 10%, amber through 25% and mint above. Agent dots are blue for working, amber for waiting, emerald for done and coral for error. Completion and attention give the contour one 720 ms Edge Light pulse.

During countdown use a cyan fill along the existing bevel with span proportional to remaining seconds. Keep the clock and countdown separate, retaining album art during playback. Restore power on pause, reset or completion. Finish with a single 1.1-second emerald sweep and a six-second message. Keep the maximized sliver text-free.

## Lyrics and artwork

Blend 18% of the calibrated accent into the working music clock and 15% into compact text, proportional to the wash. Set the compact line in a 194-wide box. Keep the right clock and equalizer outside it. Expanded rows start at y = 139 and 159. Move the progress track to y = 182 when the band is open. Slide and fade over 220 ms within each clipped row. Freeze bars and progress between timed lines. A missing cover uses the vector note after local byte checks, app-icon filtering and optional online fallback.

Cluster sufficiently opaque, chromatic cover pixels by quantized RGB. Use the most populated bin and bound its channel spread and linearized relative luminance. A single tint drives bars, progress, cover stroke, lower lip and a radial wash with peak opacity 15.5%. Neutral artwork, disabled color or inactive playback returns the tint to neutral. Track changes interpolate over 480 ms.

## Brand and motion

**Kubo** is the face of Kubost and the only companion. Frame the isometric cube in a dark bezel shield for the SVG, seven app icon sizes and Control Panel marks. Preserve the central ridge, luminous crown and symmetrical visor pair. Use solid monochrome faces with transparent cutouts in the adaptive tray glyph. Check both light and dark backgrounds at 16 and 20 pixels.

Start at 45° yaw and about 35.26° pitch. Project each capsule onto its wall, fading it as that face turns away. Keep the resting crown warm ivory. During an emerald sweep, arch both visors upward, lift the cube and light the crown. A warning warms the crown amber or coral and adds forward pitch and half-closed lids. Sleep lowers the center by 1.6, compresses the height by 12% and dims the crown. Leave both walls visible and the closed visors level.

- At launch, unfold from a fine line, hop about 2, blink twice and look 18° each way. Settle into utility by 1.35 seconds.
- After 4.5–8.5 seconds at rest, Kubo glances 16° with a blink, hops through a magnetic 90° turn blinks twice or stretches. Each lasts 320–500 ms. After 180 seconds of stillness, leave 9–13 seconds between 840 ms breaths and three diagonal sleep glyphs.
- A projected headband connects beveled earcups at the two outermost cube columns. Carry the artwork tint into the rings and crown. Use a gentle sway and a single 220 ms nod on a new track. At night blend 22% warm cream into the neutral resting crown.
- A drag places Kubo between the tabs and header utility with a sapphire crown and wider visors. A successful drop triggers a 560 ms smiling hop.

## Shelf selection

Sapphire `#0A84FF` identifies the drop zone and selection. Selected cards use a 1.5-wide inset stroke, a 12% wash and a checkmark. Show 16 × 16 checkboxes on hover or for all cards during selection. The 19 × 19 removal target stays opposite. Reserve separate regions for the file or selection count, **Select all** or **Deselect**, and **Remove** or **Clear all**. Confirmation replaces the final label in place.

## Control Panel

Use `#09090C` for the sidebar, `#0D0D10` for the pane and `#131318` for grouped cards with a one-pixel white border at 7% opacity. Pair 16-unit vector icons with text and a muted selected capsule. All pages share the cube mark and version.

- General groups startup, scale, fullscreen, `shrink_on_maximized`, `hover_delay_ms` (80, 120 or 220) and a guarded reset.
- Appearance offers two shape and two material choices. It places a replayable miniature bezel above the delay and power controls. Cycle wake, listening and sleep on replay. The power status row is the only host battery percentage label.
- Music groups dynamic color, opt-in `show_synced_lyrics` and default-on `online_album_art`. Include the provider disclosure and session card.
- Shelf presents `persist_shelf`, the count, guarded clear and a folder shortcut.
- Sky & Prayer provides location, city selection and search, weather switches, prayer methods and advance reminders.
- Live presents four switches above two local command examples. Keep the seven 38-high sidebar targets on 44-unit centers.
- About enlarges the cube above the version, technology, license and file shortcut.

## Review

Inspect the top edge and bottom lip at fractional DPI, look for discontinuities during interrupted transitions and verify that long labels cannot touch adjacent controls. Keep the empty states legible without extra metrics, badges or text in compact media.

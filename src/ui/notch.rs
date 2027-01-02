use super::{layout::*, renderer::*};
use crate::{
    core::{
        agents::{Stage, Tone},
        events::MediaCommand,
        live::{Kind, Pill, Row},
        state::{Frame, MediaState, Tab},
        timer::Control,
    },
    platform::system::Status,
    shelf_store::Shelf,
};
use std::{
    f32::consts::{PI, TAU},
    path::Path,
};
use windows::core::Result;

pub struct Scene<'a> {
    pub frame: &'a Frame,
    pub status: &'a Status,
    pub media: &'a MediaState,
    pub shelf: &'a Shelf,
    pub tab: Tab,
    pub hover: Option<Hit>,
    pub drag: bool,
}

pub(super) fn silhouette(
    c: &Canvas,
    f: &Frame,
) -> Result<windows::Win32::Graphics::Direct2D::ID2D1PathGeometry> {
    let left = CX - f.w / 2.;
    let right = CX + f.w / 2.;
    let h = f.h;
    let (ear, r, top) = shell(f);
    let k = 0.552285;
    c.path((left - ear + top, 0.), true, |p| {
        curve(
            p,
            (left + (top - ear) * (1. - k), 0.),
            (left, (top + ear) * (1. - k)),
            (left, top + ear),
        );
        to(p, (left + f.lean, h - r));
        lower_arc(p, (left + f.lean + r, h), r);
        to(p, (right + f.lean - r, h));
        lower_arc(p, (right + f.lean, h - r), r);
        to(p, (right, top + ear));
        curve(
            p,
            (right, (top + ear) * (1. - k)),
            (right + (ear - top) * (1. - k), 0.),
            (right + ear - top, 0.),
        );
    })
}
pub fn draw(c: &mut Canvas, s: &Scene) -> Result<()> {
    draw_at(c, s, (0., 0.), 1.)
}
pub(super) fn draw_at(c: &mut Canvas, s: &Scene, origin: (f32, f32), scale: f32) -> Result<()> {
    let f = s.frame;
    if f.h < 0.5 || f.slide >= 1. {
        return Ok(());
    }
    c.transform(
        origin.0,
        origin.1 + super::glass_effect::offset(f) * scale,
        scale,
    );
    let shell = silhouette(c, f)?;
    c.surface(f, &shell, |c, live| {
        draw_surface(c, s, origin, scale, &shell, live)
    })
}

fn draw_surface(
    c: &mut Canvas,
    s: &Scene,
    origin: (f32, f32),
    scale: f32,
    path: &windows::Win32::Graphics::Direct2D::ID2D1PathGeometry,
    live: bool,
) -> Result<()> {
    let f = s.frame;
    c.translucent = f.glass;
    let left = CX - f.w / 2.;
    let right = CX + f.w / 2.;
    let h = f.h;
    let (_, r, _) = shell(f);
    let k = 0.552285;
    if !f.glass && f.floating > 0.8 && h > 14. {
        for i in 1..=5 {
            let d = i as f32 * 0.6;
            c.outline(
                rect(left - d * 0.5, 1., f.w + d, h + d * 0.3),
                r + d * 0.5,
                rgb(0),
                0.050 * f.floating,
                d,
            );
        }
    }
    if f.glass {
        c.liquid(path, h, live)?;
        if f.live.overview.is_some()
            || f.live.pill.is_some()
            || f.live.compact_clock
            || (f.panel > 0. && matches!(s.tab, Tab::Prayer | Tab::Shelf))
        {
            // Preserve the clear outer rim while giving colored status text a dark backing.
            let smoke = rgb(0x050e1b);
            c.linear(
                path,
                (0., 0.),
                (0., h),
                &[
                    (0., smoke, 0.),
                    (0.08, smoke, 0.44),
                    (0.88, smoke, 0.54),
                    (1., smoke, 0.),
                ],
                false,
            )?;
        }
        if let Some(x) = f.glint {
            c.wash(path, (CX + x, 0.), 47., rgb(0xf5faff), 0.165)?;
        }
    } else {
        c.glass(path, h)?;
    }
    if let Some(weather) = f.sky.weather.filter(|_| f.weather_tab) {
        if f.glass {
            c.wash(
                path,
                (right - 12., 2.),
                f.w * 0.6,
                super::sky::tint(weather.mood),
                0.079,
            )?;
        }
        if f.atmosphere > 0. && f.panel < 0.05 {
            super::sky::compact(c, f, weather.mood)?;
        }
    }
    let panel = ((f.panel - 0.54) / 0.46).clamp(0., 1.);
    let compact = (1. - f.panel * 1.65).max(0.);
    let media = (if s.tab == Tab::Music { panel } else { 0. }) + compact * f.media;
    let art = rect(left + 19., 6., 20., 20.);
    if media * f.wash > 0. {
        let center = if f.slim > 0.5 {
            (CX, h)
        } else if panel > 0. {
            COVER.center()
        } else {
            art.center()
        };
        c.wash(
            path,
            center,
            if panel > 0. { 128. } else { 54. },
            f.tint,
            0.155 * f.wash * media,
        )?;
    }
    let white = rgb(0xffffff);
    let y = h - c.px * 0.65;
    let left = left + f.lean;
    let right = right + f.lean;
    let rim = c.path((left + c.px, h - r), false, |p| {
        curve(
            p,
            (left + c.px, h - r + k * r),
            (left + r - k * r, y),
            (left + r, y),
        );
        to(p, (right - r, y));
        curve(
            p,
            (right - r + k * r, y),
            (right - c.px, h - r + k * r),
            (right - c.px, h - r),
        );
    })?;
    c.stroke(&rim, white, 0.11, c.px);
    if let Some((kind, t)) = &f.live.pulse {
        let ink = rgb(accent(kind, Tone::Success));
        let glow = (PI * t).sin();
        c.stroke(&rim, ink, 0.7 * glow, 1.8);
        c.wash(path, (CX, h + 17.), f.w * 0.54, ink, 0.13 * glow)?;
    }
    if media > 0. {
        c.stroke(&rim, f.tint, media * f.wash * 0.23, c.px)
    }
    let left = left - f.lean;
    let right = right - f.lean;
    if f.sweep >= 0. {
        let center = left + r + 14. + f.sweep * (f.w - 2. * r - 28.);
        let strength = (f.sweep * PI).sin() * 0.65;
        for i in 1..=9 {
            let d = 1.6 * i as f32;
            c.line(
                (center - d, y),
                (center + d, y),
                c.px,
                white,
                strength * 0.155,
            );
        }
    }
    let timer_edge =
        f.live.clock.is_some_and(|v| v.running) || matches!(f.live.pulse, Some((Kind::Timer, _)));
    if timer_edge && h > 6. {
        super::power::horizon(c, f, r, s.status)?;
    }
    if compact > 0. && h > 6. {
        let content = compact * super::super::core::motif::smooth((h - 20.) / 9.);
        if !timer_edge && f.edge_opacity > 0. {
            c.alpha = f.edge_opacity;
            super::power::horizon(c, f, r, s.status)?;
        }
        if !timer_edge && f.reminder && f.edge_opacity > 0. {
            c.wash(path, (CX, h + 12.), 86., rgb(0xeabe55), 0.15)?;
            c.stroke(&rim, rgb(0xffdb88), 0.54, 1.6);
            for d in [-1., 1.] {
                c.wash(
                    path,
                    (CX + d * f.w * 0.33, h + 10.),
                    48.,
                    rgb(0x40dfa1),
                    0.25,
                )?;
            }
        }
        if f.slim > 0. && f.media > 0. {
            c.alpha = f.slim * f.media * compact;
            for (i, b) in f.bars.into_iter().enumerate() {
                let height = b.clamp(2., 4.);
                c.fill(
                    rect(CX - 8.5 + 6.5 * i as f32, 4.3 - height * 0.5, 4., height),
                    height * 0.5,
                    f.tint,
                    0.93,
                );
            }
        }
        if let Some(pill) = &f.live.pill {
            c.alpha = content;
            micro(c, pill, s.hover)?;
        } else if f.live.compact_clock {
            if let Some(clock) = f.live.clock {
                c.alpha = content;
                if f.media > 0.5 {
                    artwork(c, s, art, 5.)?
                }
                let center = CX + 14. * f.media;
                c.text(
                    &s.status.clock,
                    rect(center - 78., 3., 62., 24.),
                    14,
                    true,
                    true,
                    WHITE,
                )?;
                c.fill(rect(center - 6., 9., 1., 12.), 0.5, white, 0.18);
                c.outline(rect(center + 9., 10., 11., 11.), 5.5, rgb(CYAN), 1., 1.3);
                c.line(
                    (center + 14.5, 10.),
                    (center + 14.5, 14.),
                    1.25,
                    rgb(CYAN),
                    1.,
                );
                c.text(
                    &clock.display(),
                    rect(center + 23., 3., 57., 24.),
                    15,
                    true,
                    true,
                    CYAN,
                )?;
            }
        } else if let Some(label) = &f.arrival {
            c.alpha = content;
            c.text(
                label,
                rect(CX - 72., 3., 144., 24.),
                14,
                true,
                true,
                0xffe5a5,
            )?;
        } else if content > 0. {
            if f.companion > 0. {
                c.alpha = content * f.companion * (1. - f.strip);
                super::kinetic::draw(c, f, s.status.tone())?;
            }
            let label = content * (1. - f.companion) * (1. - f.strip);
            if label > 0. {
                c.alpha = label;
                c.text(
                    &s.status.clock,
                    rect(CX - 23., 2.8, 46., 24.),
                    15,
                    true,
                    true,
                    harmony(f, 0.18 * f.media),
                )?;
            }
            if f.media > 0. {
                c.alpha = content * f.media;
                artwork(c, s, art, 5.)?;
                for (i, b) in f.bars.into_iter().enumerate() {
                    c.fill(
                        rect(right - 36. + 5. * i as f32, 15. - b * 0.5, 2.7, b),
                        1.35,
                        f.tint,
                        1.,
                    );
                }
                // Keep fixed text boxes clear of the moving cover and EQ.
                if f.strip > 0. && f.w > 340. {
                    c.alpha *= ((f.w - 340.) / 16.).min(1.) * f.strip;
                    c.text(&s.status.clock, STRIP_CLOCK, 12, true, true, WHITE)?;
                    line_transition(c, f, STRIP, false, true)?;
                }
            }
        }
    }
    if panel > 0. {
        let zoom = h / (206. + 18. * f.band);
        c.transform(
            origin.0 + CX * (1. - zoom) * scale,
            origin.1 + super::glass_effect::offset(f) * scale,
            zoom * scale,
        );
        c.alpha = panel;
        header(c, s)?;
        match s.tab {
            Tab::Shelf => {
                if let Some(view) = &f.share {
                    super::sky::share(c, view)?
                } else {
                    shelf(c, s)?
                }
            }
            Tab::Music => music(c, s)?,
            Tab::Weather => super::sky::weather(c, f)?,
            Tab::Prayer => super::sky::prayer(c, f)?,
            Tab::Live => live_panel(c, s)?,
        }
        super::sky::navigation(c, s)?;
    }
    c.transform(
        origin.0,
        origin.1 + super::glass_effect::offset(f) * scale,
        scale,
    );
    c.alpha = 1.;
    if s.drag {
        c.stroke(&rim, rgb(BLUE), 1., 2.);
        c.wash(path, (CX + f.lean * 32., h + 12.), 110., rgb(BLUE), 0.33)?;
    }
    if let Some((x, t)) = f.ripple {
        for side in [-1., 1.] {
            let wave = CX + x + side * t * (f.w * 0.61 - side * x);
            for j in 0..3 {
                let offset = j as f32;
                let center = wave - side * offset * 16.;
                let a = (1. - t).powi(2)
                    * (1. - 0.24 * offset)
                    * (0.8 + 0.2 * (TAU * (t * 3. - offset * 0.25)).cos());
                c.wash(path, (center, h), 34. - offset * 6., rgb(BLUE), a)?;
                c.wash(path, (center, h), 11. - offset * 2., rgb(0x91dfff), a)?;
            }
        }
    }
    c.transform(0., 0., 1.);
    c.translucent = false;
    Ok(())
}

const CYAN: u32 = 0x6cd9ff;
const MINT: u32 = 0x50e2a0;
const AMBER: u32 = 0xffbd59;
const CORAL: u32 = 0xff776d;
fn stage_color(stage: Stage) -> u32 {
    match stage {
        Stage::Working => 0x63acff,
        Stage::Waiting => AMBER,
        Stage::Done => MINT,
        Stage::Error => CORAL,
    }
}
fn battery_color(n: u8) -> u32 {
    match n {
        0..=10 => CORAL,
        11..=25 => AMBER,
        _ => MINT,
    }
}
fn accent(kind: &Kind, tone: Tone) -> u32 {
    match kind {
        Kind::Agent(_, stage) => stage_color(*stage),
        Kind::Bluetooth(n) => battery_color(*n),
        Kind::Caps(false) => 0xcfd4dc,
        _ => match tone {
            Tone::Info => CYAN,
            Tone::Success => MINT,
            Tone::Warn => AMBER,
        },
    }
}
fn dot(c: &Canvas, x: f32, y: f32, ink: u32) {
    c.fill(rect(x - 5., y - 5., 10., 10.), 5., rgb(ink), 0.12);
    c.fill(rect(x - 2.6, y - 2.6, 5.2, 5.2), 2.6, rgb(ink), 1.);
}
fn chip(c: &mut Canvas, r: Rect, title: &str, ink: u32, hover: bool) -> Result<()> {
    c.fill(r, r.h / 2., rgb(ink), if hover { 0.23 } else { 0.105 });
    c.text(title, r, 11, true, true, ink)
}
fn micro(c: &mut Canvas, p: &Pill, hover: Option<Hit>) -> Result<()> {
    let left = CX - p.width() / 2.;
    let ink = accent(&p.kind, p.tone);
    let end = if let Kind::Usb(id) = p.kind {
        chip(c, PILL_EJECT, "Eject", CYAN, hover == Some(Hit::Eject(id)))?;
        PILL_EJECT.x - 6.
    } else {
        CX + p.width() / 2. - 13.
    };
    let start = if let Kind::Bluetooth(level) = p.kind {
        c.outline(rect(left + 19., 11., 16., 9.), 2.4, rgb(ink), 0.9, 1.);
        c.fill(rect(left + 36., 13.5, 1.5, 4.), 0.75, rgb(ink), 0.9);
        c.fill(
            rect(left + 21., 13., 12. * level as f32 / 100., 5.),
            1.,
            rgb(ink),
            1.,
        );
        left + 43.
    } else {
        dot(c, left + 19., 15.5, ink);
        left + 29.
    };
    // Long display names must never ellipsize a drive letter or the charge.
    let suffix = match p.kind {
        Kind::Usb(_) if p.title.len() > 21 => p
            .title
            .rsplit_once(" (")
            .map(|(prefix, tail)| (prefix, format!("({tail}"))),
        Kind::Bluetooth(_) if p.title.len() > 23 => p
            .title
            .rsplit_once(" · ")
            .map(|(prefix, tail)| (prefix, format!("· {tail}"))),
        _ => None,
    };
    if let Some((prefix, tail)) = suffix {
        c.text(
            prefix,
            rect(start, 2., end - start - 49., 26.),
            13,
            true,
            false,
            WHITE,
        )?;
        return c.text(&tail, rect(end - 47., 2., 47., 26.), 13, true, true, WHITE);
    }
    c.text(
        &p.title,
        rect(start, 2., end - start, 26.),
        13,
        true,
        true,
        if matches!(p.kind, Kind::Caps(_)) {
            ink
        } else {
            WHITE
        },
    )
}
fn live_panel(c: &mut Canvas, s: &Scene) -> Result<()> {
    let (Some(view), Some(clock)) = (&s.frame.live.overview, s.frame.live.clock) else {
        return Ok(());
    };
    c.line((235., 55.), (235., 181.), c.px, rgb(WHITE), 0.105);
    if let Some(p) = &s.frame.live.pill {
        c.text(
            &p.title,
            TIMER_TITLE,
            11,
            true,
            true,
            accent(&p.kind, p.tone),
        )?;
    } else {
        c.text("Focus timer", TIMER_TITLE, 11, true, true, SECONDARY)?;
    }
    c.text(
        &clock.display(),
        DIGITS,
        32,
        true,
        true,
        if clock.running { CYAN } else { WHITE },
    )?;
    for (ctrl, r, label) in TIMER_BUTTONS {
        let hover = s.hover == Some(Hit::Timer(ctrl));
        let active = match ctrl {
            Control::Preset(n) => n == clock.minutes,
            Control::Sleep => clock.sleep_music,
            Control::Toggle => true,
            _ => false,
        };
        let primary = ctrl == Control::Toggle;
        let ink = if active { CYAN } else { WHITE };
        c.fill(
            r,
            r.h * 0.5,
            rgb(ink),
            if primary {
                if hover {
                    1.
                } else {
                    0.91
                }
            } else if hover {
                0.18
            } else if active {
                0.135
            } else {
                0.065
            },
        );
        let label = match ctrl {
            Control::Toggle if clock.running => "Pause",
            Control::Sleep if clock.sleep_music => "Sleep music  ·  On",
            Control::Sleep => "Sleep music  ·  Off",
            _ => label,
        };
        c.text(
            label,
            r,
            11,
            true,
            true,
            if primary {
                0x061a24
            } else if active {
                ink
            } else {
                SECONDARY
            },
        )?;
    }
    c.text("Activity", ACTIVITY, 12, true, false, WHITE)?;
    if view.has_agents {
        chip(
            c,
            CLEAR,
            "Clear",
            WHITE,
            s.hover == Some(Hit::Dismiss(None)),
        )?
    }
    if view.pages > 1 {
        chip(
            c,
            MORE,
            &format!("{}/{} ›", view.page + 1, view.pages),
            CYAN,
            s.hover == Some(Hit::MoreLive),
        )?
    }
    if view.rows.is_empty() {
        c.outline(rect(337., 95., 22., 22.), 11., rgb(SECONDARY), 0.6, 1.25);
        c.line((343., 106.), (347., 110.), 1.6, rgb(SECONDARY), 1.);
        c.line((347., 110.), (354., 102.), 1.6, rgb(SECONDARY), 1.);
        c.text(
            "All quiet",
            rect(248., 120., 200., 25.),
            14,
            true,
            true,
            WHITE,
        )?;
        c.text(
            "No agents or devices",
            rect(248., 144., 200., 19.),
            11,
            false,
            true,
            SECONDARY,
        )?;
    }
    for (i, row) in view.rows.iter().enumerate() {
        let r = live_row(i);
        c.fill(r, 10., rgb(WHITE), 0.055);
        let mid = r.center().1;
        match row {
            Row::Agent(id, a) => {
                let ink = if s.frame.glass && a.state == Stage::Working {
                    0xa1d6ff
                } else {
                    stage_color(a.state)
                };
                dot(c, r.x + 12., mid, ink);
                c.text(
                    &a.name,
                    rect(r.x + 23., r.y, 146., 17.),
                    12,
                    true,
                    false,
                    WHITE,
                )?;
                let mut text = a.label();
                if !a.summary.is_empty() {
                    text.push_str(" · ");
                    text.push_str(&a.summary)
                }
                c.text(
                    &text,
                    rect(r.x + 23., r.y + 16., 146., 16.),
                    10,
                    true,
                    false,
                    ink,
                )?;
                let close = dismiss(i);
                if s.hover == Some(Hit::Dismiss(Some(*id))) {
                    c.fill(close, 12., rgb(WHITE), 0.09)
                }
                c.text("×", close, 16, false, true, SECONDARY)?;
            }
            Row::Drive(d) => {
                let x = r.x + 10.;
                c.outline(rect(x, mid - 6., 9., 12.), 2., rgb(CYAN), 1., 1.2);
                c.fill(rect(x + 2., mid + 2., 5., 1.5), 0.7, rgb(CYAN), 1.);
                c.text(
                    &format!("{}:  ·  {}", d.id.letter, d.label),
                    rect(x + 16., r.y, 119., r.h),
                    12,
                    true,
                    false,
                    WHITE,
                )?;
                let label = if view.pending == Some(d.id) {
                    "…"
                } else {
                    "Eject"
                };
                chip(
                    c,
                    live_action(i),
                    label,
                    CYAN,
                    s.hover == Some(Hit::Eject(d.id)),
                )?
            }
            Row::Battery(b) => {
                let x = r.x + 14.;
                for direction in [-1., 1.] {
                    let p = (x + 4., mid + direction * 3.5);
                    c.line((x, mid + direction * 7.), p, 1.25, rgb(SECONDARY), 1.);
                    c.line(p, (x - 4., mid - direction * 3.5), 1.25, rgb(SECONDARY), 1.);
                }
                c.line((x, mid - 7.), (x, mid + 7.), 1.25, rgb(SECONDARY), 1.);
                c.text(
                    &b.name,
                    rect(r.x + 26., r.y, 119., r.h),
                    12,
                    true,
                    false,
                    WHITE,
                )?;
                chip(
                    c,
                    live_action(i),
                    &format!("{}%", b.level),
                    battery_color(b.level),
                    false,
                )?;
            }
        }
    }
    Ok(())
}
fn harmony(f: &Frame, factor: f32) -> u32 {
    let [r, g, b] = crate::core::color::mix(rgb(WHITE), f.tint, factor * f.wash)
        .map(|x| (x * 255.).round() as u32);
    (r << 16) | (g << 8) | b
}
fn line_transition(c: &mut Canvas, f: &Frame, r: Rect, next: bool, compact: bool) -> Result<()> {
    let cue = &f.cue;
    let (a, b) = if next {
        (&cue.prior_next, &cue.next)
    } else {
        (&cue.previous, &cue.current)
    };
    let base = c.alpha;
    c.clipped(r, |c| {
        for (text, opacity, offset) in [
            (a, 1. - cue.blend, -cue.blend),
            (b, cue.blend, 1. - cue.blend),
        ] {
            if let Some(text) = text.as_deref().filter(|_| opacity > 0.) {
                c.alpha = base * opacity;
                c.text(
                    text,
                    Rect {
                        y: r.y + offset * r.h * 0.91,
                        ..r
                    },
                    if next {
                        11
                    } else if compact {
                        12
                    } else {
                        13
                    },
                    !next,
                    !compact,
                    if next { SECONDARY } else { harmony(f, 0.15) },
                )?;
            }
        }
        c.alpha = base;
        Ok(())
    })
}
fn header(c: &mut Canvas, s: &Scene) -> Result<()> {
    let tabs = crate::core::state::tabs(s.frame.weather_tab, s.frame.prayer_tab);
    let n = 3 + usize::from(s.frame.weather_tab) + usize::from(s.frame.prayer_tab);
    let last = TABS[n - 1];
    let glass = rect(29., 9., last.x + last.w - 26., 32.);
    c.fill(glass, 15.5, rgb(WHITE), 0.055);
    c.outline(glass, 15.5, rgb(WHITE), 0.07, c.px);
    for (i, tab) in tabs.enumerate() {
        let label = tab.label();
        let active = tab == s.tab;
        let hover = s.hover == Some(Hit::Tab(tab));
        if active || hover {
            c.fill(TABS[i], 12.5, rgb(WHITE), if active { 0.14 } else { 0.055 });
            c.outline(TABS[i].inset(0.35), 12., rgb(WHITE), 0.08, c.px);
        }
        c.text(
            label,
            TABS[i],
            12,
            true,
            true,
            if active { WHITE } else { SECONDARY },
        )?;
    }
    if let Some(p) = s.frame.shelf_pose {
        super::kinetic::kubo(
            c,
            KUBO.center(),
            8.8,
            p,
            0.,
            crate::core::power::Tone::Silver,
            rgb(BLUE),
        )?;
    }
    c.text(&s.status.clock, CLOCK, 13, true, true, WHITE)?;
    super::power::ticks(c, TICKS.x, TICKS.center().1, s.status);
    if s.hover == Some(Hit::Gear) {
        c.fill(GEAR, 14., rgb(WHITE), 0.09)
    }
    let (x, y) = GEAR.center();
    let point = |t: f32, r: f32| (x + r * t.cos(), y + r * t.sin());
    let gear = c.path(point(-0.16, 7.35), true, |p| {
        for i in 0..8 {
            let a = i as f32 * TAU / 8.;
            for (d, r) in [(-0.16, 7.35), (0.16, 7.35), (0.25, 5.7), (0.54, 5.7)] {
                to(p, point(a + d, r))
            }
        }
    })?;
    c.stroke(&gear, rgb(SECONDARY), 1., 1.2);
    c.outline(
        rect(x - 2.4, y - 2.4, 4.8, 4.8),
        2.4,
        rgb(SECONDARY),
        1.,
        1.3,
    );
    c.line((31., 46.), (457., 46.), c.px, rgb(WHITE), 0.075);
    Ok(())
}
fn artwork(c: &Canvas, s: &Scene, r: Rect, radius: f32) -> Result<()> {
    let tint = s.frame.tint;
    c.fill(r, radius, rgb(WHITE), 0.055);
    let shown = if let Some(key) = &s.media.thumbnail_key {
        c.image(Path::new(key), r, radius)?
    } else {
        false
    };
    if !shown {
        let (x, y) = r.center();
        let k = r.w / 32.;
        for (dx, dy) in [(-4., -6.), (6., -8.)] {
            let a = x + k * dx;
            let b = y + k * dy;
            c.line((a, b), (a, b + 12. * k), 1.6 * k, tint, 1.);
            c.fill(
                rect(a - 5. * k, b + 10. * k, 5.8 * k, 4.6 * k),
                2.3 * k,
                tint,
                1.,
            );
        }
        c.line(
            (x - 4. * k, y - 6. * k),
            (x + 6. * k, y - 8. * k),
            2.5 * k,
            tint,
            1.,
        );
    }
    c.outline(r.inset(0.4), radius, tint, 0.36, 0.8);
    Ok(())
}
fn time(ms: u64) -> String {
    let t = ms / 1000;
    format!("{}:{:02}", t / 60, t % 60)
}
fn music(c: &mut Canvas, s: &Scene) -> Result<()> {
    let m = s.media;
    if !m.has_session {
        artwork(c, s, rect(CX - 18., 75., 36., 36.), 10.)?;
        return c.text(
            "Nothing playing",
            rect(96., 118., 296., 25.),
            14,
            true,
            true,
            SECONDARY,
        );
    }
    artwork(c, s, COVER, 12.)?;
    c.text(
        if m.title.is_empty() {
            "Untitled"
        } else {
            &m.title
        },
        TITLE,
        17,
        true,
        false,
        WHITE,
    )?;
    c.text(&m.artist, ARTIST, 13, false, false, SECONDARY)?;
    for (r, cmd) in CONTROLS {
        let (x, y) = r.center();
        let hover = s.hover == Some(Hit::Control(cmd));
        if cmd == MediaCommand::TogglePlayPause {
            c.fill(r, 16., rgb(WHITE), if hover { 0.98 } else { 0.90 });
            let ink = rgb(0x111115);
            if m.is_playing {
                for dx in [-4.6, 1.2] {
                    c.fill(rect(x + dx, y - 6., 3.4, 12.), 1.2, ink, 1.);
                }
            } else {
                c.polygon(&[(x - 4., y - 6.), (x + 6., y), (x - 4., y + 6.)], ink, 1.)?;
            }
        } else {
            let d = if cmd == MediaCommand::Previous {
                -1.
            } else {
                1.
            };
            if hover {
                c.fill(r, 15., rgb(WHITE), 0.09)
            }
            c.polygon(
                &[
                    (x - 5. * d, y - 5.5),
                    (x + 3.5 * d, y),
                    (x - 5. * d, y + 5.5),
                ],
                rgb(WHITE),
                1.,
            )?;
            c.line(
                (x + 4.7 * d, y - 4.7),
                (x + 4.7 * d, y + 4.7),
                1.8,
                rgb(WHITE),
                1.,
            );
        }
    }
    let band = s.frame.band;
    let rail = seek(band);
    if band > 0.85 {
        let alpha = c.alpha;
        c.alpha *= ((band - 0.85) / 0.15).min(1.);
        for (i, r) in LYRIC_ROWS.into_iter().enumerate() {
            line_transition(c, s.frame, r, i == 1, false)?;
        }
        c.alpha = alpha;
    }
    if let Some((elapsed, total)) = m.timeline.filter(|t| t.1 > 0) {
        let w = rail.w * (elapsed.min(total) as f32 / total as f32);
        c.fill(rail, 1.5, rgb(WHITE), 0.14);
        if w > 0. {
            c.fill(Rect { w, ..rail }, 1.5, s.frame.tint, 1.)
        }
        c.text(
            &time(elapsed),
            rect(45., rail.y + 6., 60., 21.),
            11,
            false,
            false,
            SECONDARY,
        )?;
        c.text(
            &time(total),
            rect(390., rail.y + 6., 52., 21.),
            11,
            false,
            true,
            SECONDARY,
        )?;
    }
    Ok(())
}
fn shelf(c: &mut Canvas, s: &Scene) -> Result<()> {
    let len = s.shelf.entries.len();
    let blue = rgb(BLUE);
    if s.drag {
        c.fill(rect(33., 48., 422., 134.), 16., blue, 0.065);
        c.outline(rect(33., 48., 422., 134.), 16., blue, 0.95, 1.45);
    }
    c.fill(
        QR,
        10.,
        rgb(WHITE),
        if s.hover == Some(Hit::Qr) { 0.18 } else { 0.08 },
    );
    c.text("QR", QR, 12, true, true, WHITE)?;
    if len == 0 {
        let stroke = if s.drag { blue } else { rgb(SECONDARY) };
        c.line((CX, 85.), (CX, 103.), 2., stroke, 1.);
        for dx in [-7., 7.] {
            c.line((CX, 103.), (CX + dx, 96.), 2., stroke, 1.);
        }
        c.line((CX - 12., 111.), (CX + 12., 111.), 2., stroke, 1.);
        return c.text(
            if s.drag {
                "Release to add files"
            } else {
                "Drop files here"
            },
            rect(104., 120., 280., 27.),
            14,
            true,
            true,
            SECONDARY,
        );
    }
    if len > 4 {
        let first = s.shelf.first;
        for (r, hit, dir, enabled) in [
            (SHELF_PREV, Hit::ShelfPrev, -1., first > 0),
            (SHELF_NEXT, Hit::ShelfNext, 1., first + 4 < len),
        ] {
            let (x, y) = r.center();
            c.fill(
                r,
                9.,
                rgb(WHITE),
                if s.hover == Some(hit) {
                    0.18
                } else if enabled {
                    0.10
                } else {
                    0.04
                },
            );
            let a = if enabled { 0.95 } else { 0.28 };
            for dy in [-3.5, 3.5] {
                c.line(
                    (x - 1.6 * dir, y + dy),
                    (x + 1.8 * dir, y),
                    1.55,
                    rgb(WHITE),
                    a,
                );
            }
        }
        c.fill(SCROLLBAR, 1.25, rgb(WHITE), 0.10);
        c.fill(scroll_thumb(first, len), 1.25, rgb(0xbddcff), 0.70);
    }
    let count = s.shelf.selection_count();
    let label = if count > 0 {
        format!("{count} selected")
    } else if s.drag {
        "Release to add".into()
    } else if len == 1 {
        "1 file".into()
    } else if len > 4 {
        format!("{}–{} of {len} files", s.shelf.first + 1, s.shelf.first + 4)
    } else {
        format!("{len} files")
    };
    c.text(
        &label,
        COUNT,
        12,
        true,
        false,
        if count > 0 {
            0x71b8ff
        } else if s.drag {
            WHITE
        } else {
            SECONDARY
        },
    )?;
    let action = if s.shelf.armed_until.is_some() {
        "Confirm?"
    } else if count > 0 {
        "Remove"
    } else {
        "Clear all"
    };
    for (r, hit, text) in [
        (
            SELECT_ALL,
            Hit::SelectAll,
            if s.shelf.all_selected() {
                "Deselect"
            } else {
                "Select all"
            },
        ),
        (REMOVE_OR_CLEAR, Hit::RemoveOrClear, action),
    ] {
        let over = s.hover == Some(hit);
        if over {
            c.fill(r, 10., rgb(WHITE), 0.09)
        }
        c.text(
            text,
            r,
            12,
            true,
            true,
            if over { WHITE } else { SECONDARY },
        )?;
    }
    c.line((355., 56.), (355., 66.), c.px, rgb(WHITE), 0.15);
    for (offset, r) in cards().into_iter().enumerate() {
        let i = s.shelf.first + offset;
        let Some(entry) = s.shelf.entries.get(i) else {
            break;
        };
        let hover = matches!(s.hover,Some(Hit::Card(n)|Hit::Remove(n)|Hit::Check(n)) if i==n);
        let selected = s.shelf.selected(i);
        if selected {
            c.fill(r, 13., blue, 0.12);
            c.outline(r.inset(0.75), 12.25, blue, 1., 1.5);
        } else {
            c.fill(r, 13., rgb(WHITE), if hover { 0.104 } else { 0.045 });
            c.outline(r, 13., rgb(WHITE), 0.09, c.px);
        }
        if hover || count > 0 {
            let box_rect = check(r);
            let (x, y) = box_rect.center();
            if selected {
                c.fill(box_rect, 4.5, blue, 1.);
                c.line((x - 3.8, y), (x - 1., y + 2.8), 1.8, rgb(0xffffff), 1.);
                c.line((x - 1., y + 2.8), (x + 4.2, y - 3.), 1.8, rgb(0xffffff), 1.);
            } else {
                c.fill(box_rect, 4.5, rgb(WHITE), 0.04);
                c.outline(
                    box_rect.inset(0.65),
                    4.,
                    rgb(WHITE),
                    if s.hover == Some(Hit::Check(i)) {
                        0.95
                    } else {
                        0.4
                    },
                    1.25,
                );
            }
        }
        let icon = icon(r);
        if c.image(&entry.path, icon, 6.)? {
            if crate::platform::icons::raster(&entry.path) {
                c.outline(icon.inset(c.px * 0.5), 6., rgb(WHITE), 0.26, c.px);
            }
        } else {
            let paper = icon.inset(3.);
            c.outline(paper, 5., rgb(SECONDARY), 1., 1.5);
            for dy in [8., 13., 18.] {
                c.line(
                    (paper.x + 6., paper.y + dy),
                    (paper.x + 18., paper.y + dy),
                    1.4,
                    rgb(SECONDARY),
                    1.,
                )
            }
        }
        if hover {
            let remove = remove(r);
            let (x, y) = remove.center();
            c.fill(
                remove,
                9.5,
                rgb(WHITE),
                if s.hover == Some(Hit::Remove(i)) {
                    0.21
                } else {
                    0.09
                },
            );
            for d in [-3., 3.] {
                c.line((x - 3., y - d), (x + 3., y + d), 1.35, rgb(WHITE), 1.)
            }
        }
        c.text(&entry.label, name(r), 12, true, true, WHITE)?;
        c.text(&entry.size, size(r), 11, false, true, MUTED)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Config, core::state::State, shelf_store::Entry};
    use windows::Win32::Foundation::HWND;
    #[test]
    fn warp_shape_material_and_new_pages() -> Result<()> {
        use crate::config::{NotchShape, SurfaceMaterial};
        use crate::core::{
            state::Share,
            weather::{City, Weather, WeatherMood},
        };
        let mut gpu = Renderer::new(HWND::default(), WIDTH, HEIGHT, 1., true)?;
        for notch_shape in [NotchShape::Attached, NotchShape::Floating] {
            for material in [SurfaceMaterial::Obsidian, SurfaceMaterial::LiquidGlass] {
                let mut state = State::new(
                    Config {
                        material,
                        notch_shape,
                        ..Config::default()
                    },
                    1,
                );
                state.sky.city = Some(City::curated(0));
                state.sky.weather = Some(Weather {
                    mood: WeatherMood::Rain,
                    temp: 22,
                    high: 25,
                    low: 19,
                    feels: 24,
                    offset: 420,
                    code: 61,
                });
                state.update_prayer(2000, 20000 * 1440 + 810);
                for (i, tab) in [Tab::Shelf, Tab::Weather, Tab::Prayer, Tab::Live]
                    .into_iter()
                    .enumerate()
                {
                    state.open(tab);
                    state.share = (i == 0).then(|| {
                        Share::new(
                            "http://192.0.2.1:51000/t/0123456789abcdef0123456789abcdef".into(),
                        )
                    });
                    let t = 2000 + i as u64 * 2000;
                    state.step(t, 0);
                    let f = state.step(t + 850, 0);
                    let data = gpu.draw(true, |c| {
                        draw(
                            c,
                            &Scene {
                                frame: &f,
                                media: &MediaState::default(),
                                status: &Status {
                                    clock: "12:00".into(),
                                    battery: Some(75),
                                    charging: false,
                                },
                                shelf: &Shelf::default(),
                                tab,
                                hover: None,
                                drag: false,
                            },
                        )
                    })?;
                    let alpha = |x: usize, y: usize| data[(y * WIDTH as usize + x) * 4 + 3];
                    assert_eq!(
                        alpha(CX as usize, 1) > 0,
                        notch_shape == NotchShape::Attached
                    );
                    assert_eq!(alpha(0, 0), 0);
                    assert_eq!(
                        alpha(205, 109) < 255,
                        material == SurfaceMaterial::LiquidGlass
                    );
                    if tab == Tab::Shelf {
                        assert_eq!(alpha(80, 80), 255)
                    }
                }
            }
        }
        Ok(())
    }
    #[test]
    fn warp_resolves_the_power_edge_kubo_and_sliver() -> Result<()> {
        let mut gpu = Renderer::new(HWND::default(), WIDTH, HEIGHT, 2., true)?;
        let stride = gpu.width as usize;
        let mut render = |frame: &Frame, level| {
            let scene = Scene {
                frame,
                status: &Status {
                    clock: "09:41".into(),
                    battery: Some(level),
                    charging: false,
                },
                media: &MediaState::default(),
                shelf: &Shelf::default(),
                drag: false,
                tab: Tab::Shelf,
                hover: None,
            };
            gpu.draw(true, |c| draw(c, &scene))
        };
        let mut state = State::new(Config::default(), 1);
        state.step(1130, 0);
        let f = state.step(1600, 0);
        // Sample the centerline, clear of the end caps and corner tangents.
        let at = |data: &[u8], x: usize| -> [u8; 3] {
            let i = 4 * (62 * stride + 2 * (x + 24));
            data[i..i + 3].try_into().unwrap()
        };
        let half = render(&f, 50)?;
        for x in [185, 220, 255] {
            assert!(at(&half, x)[0] > 100);
        }
        for x in [170, 270] {
            assert!(at(&half, x)[0] < 65);
        }
        assert!(at(&render(&f, 0)?, 170)[0] < 65);
        let full = render(&f, 100)?;
        assert!(at(&full, 270)[1] > 170 && at(&full, 270)[2] < 85);
        let amber = at(&render(&f, 19)?, 220);
        let coral = at(&render(&f, 10)?, 220);
        assert!(amber[2] > 200 && amber[1] > 130);
        assert!(coral[2] > 200 && coral[1] < 100);
        // Interior pixels, including the whole clock, must stay identical.
        // Only the rim can vary with the reading.
        for n in [0, 8, 20, 50, 85, 100] {
            let image = render(&f, n)?;
            for y in 0..57 {
                let from = (y * stride + 368) * 4;
                assert!(
                    image[from..from + 960] == half[from..from + 960],
                    "percentage text leaked at {n}"
                );
            }
        }
        for x in [292, 587] {
            assert!(
                full[4 * (51 * stride + x + 48) + 1] > 150,
                "corner at {x} is unfilled"
            );
        }
        for x in [284, 595] {
            assert!(
                full[4 * (39 * stride + x + 48) + 1] < 130,
                "bevel tip should fade"
            );
        }
        // Both sweeping highlights follow the same circular centerline
        // beyond the horizontal join, with no extra light in the center.
        for effect in [
            crate::core::power::Effect::Completion(0.90),
            crate::core::power::Effect::Surge(0.90),
        ] {
            let mut moving = f.clone();
            moving.power = effect;
            let shimmer = render(&moving, 100)?;
            for xs in [286..305, 575..594] {
                assert!(xs.into_iter().any(|x| (41..60).any(|y| {
                    let i = 4 * (y * stride + x + 48);
                    shimmer[i + 2] > 130 && full[i + 1] > 150
                })));
            }
            assert_eq!(at(&shimmer, 220), at(&full, 220));
        }
        state.playback(1610, true);
        state.step(1610, 0);
        let media = render(&state.step(2000, 0), 100)?;
        assert!(at(&media, 200)[1] > 150);
        state.window_state = crate::platform::system::PrimaryWindowState::Maximized;
        state.step(2400, 0);
        let sliver = render(&state.step(2900, 0), 60)?;
        assert!(sliver[22 * stride * 4..].iter().all(|v| *v == 0));
        assert!(sliver[20 * stride * 4..22 * stride * 4]
            .iter()
            .any(|v| *v > 100));
        {
            let mut s = State::new(Config::default(), 1);
            let rest = render(&s.step(10000, 10000), 50)?;
            let due = s.next;
            s.step(due, due);
            let moving = render(&s.step(due + 145, due + 145), 50)?;
            assert!(rest != moving, "Kubo stayed still");
            let settled = render(&s.step(due + 500, due + 500), 50)?;
            assert!(rest == settled, "Kubo did not return to rest");
        }
        Ok(())
    }
    #[test]
    fn warp_lyrics_are_confined_to_their_band_even_mid_slide() -> Result<()> {
        use crate::core::lyrics::Lyrics;
        let mut state = State::new(
            Config {
                show_synced_lyrics: true,
                ..Default::default()
            },
            1,
        );
        let mut gpu = Renderer::new(HWND::default(), WIDTH, HEIGHT, 2., true)?;
        let status = Status {
            clock: "12:30".into(),
            battery: Some(52),
            charging: false,
        };
        let media = MediaState {
            has_session: true,
            is_playing: true,
            timeline: Some((0, 180000)),
            ..Default::default()
        };
        let shelf = Shelf::default();
        let render = |gpu: &mut Renderer, f: &Frame| {
            gpu.draw(true, |c| {
                draw(
                    c,
                    &Scene {
                        frame: f,
                        status: &status,
                        media: &media,
                        shelf: &shelf,
                        drag: false,
                        tab: Tab::Music,
                        hover: None,
                    },
                )
            })
        };
        state.playback(2000, true);
        state.lyrics.timeline = media.timeline;
        state.lyrics.updated = 2000;
        state.lyrics.lines = Lyrics::parse(&format!(
            "[00:00.00]{}\n[00:04.00]Fixture B\n[00:08.00]Next",
            "Long phrase ".repeat(30)
        ));
        state.step(2000, 0);
        for (start, end, top, bottom) in [(2000, 6000, 4, 26), (6800, 10000, 139, 176)] {
            if start > 2000 {
                state.open(Tab::Music);
                state.step(start, 0);
            }
            let a = render(&mut gpu, &state.step(start + 600, 0))?;
            state.step(end, 0);
            let b = render(&mut gpu, &state.step(end + 110, 0))?;
            assert!(a != b);
            let stride = gpu.width as usize * 4;
            assert!(a[..2 * top * stride] == b[..2 * top * stride]);
            assert!(a[2 * bottom * stride..] == b[2 * bottom * stride..]);
        }
        Ok(())
    }
    #[test]
    fn warp_renders_compact_and_expanded_at_fractional_dpi() -> Result<()> {
        let mut state = State::new(Config::default(), 4);
        let mut gpu = Renderer::new(HWND::default(), WIDTH, HEIGHT, 1.25, true)?;
        let status = Status {
            clock: "09:41".into(),
            battery: Some(100),
            charging: true,
        };
        let mut shelf = Shelf::default();
        for i in 0..4 {
            shelf.entries.push(Entry {
                label: "An exceptionally long document.pdf".into(),
                size: "1.8 MB".into(),
                path: format!("item{i}").into(),
            })
        }
        let media = MediaState {
            has_session: true,
            title: "日曜 🎧 ".repeat(90),
            artist: "Ensemble".repeat(90),
            timeline: Some((42000, 284000)),
            thumbnail_key: Some("cover".into()),
            ..Default::default()
        };
        gpu.upload("cover".into(), 32, 32, &[30, 145, 224, 255].repeat(1024))?;
        assert!(gpu.upload("bad".into(), 200, 200, &[0; 32]).is_err());
        shelf.select_all();
        for (i, tab) in [Tab::Shelf, Tab::Music, Tab::Shelf].into_iter().enumerate() {
            let t = (i as u64 + 1) * 2000;
            if i > 0 {
                state.open(tab)
            }
            state.step(t, 0);
            let frame = state.step(t + 500, 0);
            let scene = Scene {
                frame: &frame,
                status: &status,
                media: &media,
                shelf: &shelf,
                drag: i == 2,
                tab,
                hover: Some(Hit::Remove(1)),
            };
            let data = gpu.draw(true, |c| draw(c, &scene))?;
            let alpha = |x: usize, y: usize| data[(y * gpu.width as usize + x) * 4 + 3];
            assert_eq!(alpha(275, 0), 255);
            assert_eq!(alpha(0, 120), 0);
            assert_eq!(alpha(275, 110), if i == 0 { 0 } else { 255 });
            assert!(data
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] > 0 && p[3] < 255));
            assert!(data.as_chunks::<4>().0.iter().any(|p| p[2] > 180));
        }
        Ok(())
    }
}

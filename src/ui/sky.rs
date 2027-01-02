use super::{layout::*, notch::Scene, renderer::*};
use crate::core::{
    color::Rgb,
    prayer::{countdown, hhmm, NAMES},
    state::{tabs, Frame, Share},
    weather::WeatherMood::{self, *},
};
use std::f32::consts::{PI, TAU};
use windows::core::Result;
fn dot(c: &Canvas, x: f32, y: f32, r: f32, ink: u32, a: f32) {
    c.fill(rect(x - r, y - r, r * 2., r * 2.), r, rgb(ink), a)
}
pub fn tint(m: WeatherMood) -> Rgb {
    rgb(match m {
        ClearDay => 0xffc869,
        ClearNight => 0x819eff,
        Rain => 0x5ebeff,
        Storm => 0x9098e8,
        _ => 0xb3c3da,
    })
}
pub fn navigation(c: &Canvas, s: &Scene) -> Result<()> {
    let f = s.frame;
    for (area, d) in [(BACK, -1), (FORWARD, 1)] {
        let (x, y) = area.center();
        let sign = d as f32;
        for dy in [-4., 4.] {
            c.line(
                (x + sign * 2., y),
                (x - sign * 2., y + dy),
                1.5,
                rgb(WHITE),
                if s.hover == Some(Hit::Page(d)) {
                    0.9
                } else {
                    0.35
                },
            )
        }
    }
    let y = 194. + f.band * 18.;
    let mut x = CX - 8. - 4. * (2. + f.weather_tab as u8 as f32 + f.prayer_tab as u8 as f32);
    for tab in tabs(f.weather_tab, f.prayer_tab) {
        let active = tab == s.tab;
        let w = if active { 16. } else { 4. };
        c.fill(
            rect(x, y - 2., w, 4.),
            2.,
            rgb(WHITE),
            if active { 0.8 } else { 0.23 },
        );
        x += w + 4.;
    }
    Ok(())
}
pub fn share(c: &mut Canvas, view: &Share) -> Result<()> {
    if let Some(q) = &view.matrix {
        let n = q.size + 2 * crate::core::qr::QUIET;
        let unit = (QR_CARD.w / (c.px * n as f32)).floor() * c.px;
        let origin = |v: f32| ((v - unit * n as f32 / 2.) / c.px).round() * c.px;
        let (cx, cy) = QR_CARD.center();
        let (x, y) = (origin(cx), origin(cy));
        c.fill(QR_CARD, 9., rgb(0xffffff), 1.);
        for row in 0..n {
            let mut start = 0;
            while start < n {
                if !q.with_margin(start, row) {
                    start += 1;
                    continue;
                }
                let mut end = start + 1;
                while end < n && q.with_margin(end, row) {
                    end += 1
                }
                c.fill(
                    rect(
                        x + start as f32 * unit,
                        y + row as f32 * unit,
                        (end - start) as f32 * unit,
                        unit,
                    ),
                    0.,
                    rgb(0x040507),
                    1.,
                );
                start = end;
            }
        }
    } else {
        c.fill(QR_CARD, 14., rgb(WHITE), 0.04);
        c.outline(QR_CARD, 14., rgb(WHITE), 0.12, c.px);
        c.text(
            if view.error.is_some() {
                "Offline"
            } else {
                "Preparing…"
            },
            QR_CARD,
            13,
            true,
            true,
            SECONDARY,
        )?;
    }
    use crate::core::state::ShareMode;
    let remote = view.mode == ShareMode::Internet;
    c.fill(rect(204., 51., 239., 30.), 15., rgb(WHITE), 0.06);
    for (area, label, active) in [(WIFI, "Wi-Fi", !remote), (INTERNET, "Internet", remote)] {
        if active {
            c.fill(area, 13., rgb(0x5ba8ff), 0.22);
            c.outline(area, 13., rgb(0x91cdff), 0.30, c.px);
        }
        c.text(
            label,
            area,
            12,
            true,
            true,
            if active { WHITE } else { SECONDARY },
        )?;
    }
    let status = view.error.unwrap_or(if view.matrix.is_none() {
        if remote {
            "Connecting tunnel…"
        } else {
            "Preparing Wi-Fi…"
        }
    } else if remote {
        "Internet · HTTPS Tunnel"
    } else {
        "Local Wi-Fi · HTTP"
    });
    c.text(status, SHARE_STATUS, 13, true, false, WHITE)?;
    let scope = format!(
        "{} {} {}",
        if view.error.is_none() && view.matrix.is_some() {
            "Sharing"
        } else {
            "Shelf ·"
        },
        view.files,
        if view.selected {
            "selected"
        } else if view.files == 1 {
            "file"
        } else {
            "files"
        }
    );
    if let Some((title, _, ok)) = view.feedback {
        c.fill(
            SHARE_SCOPE,
            9.,
            rgb(if ok { 0x36e19a } else { 0xffba54 }),
            0.14,
        );
        c.text(
            title,
            SHARE_SCOPE,
            11,
            true,
            true,
            if ok { 0x84f4c6 } else { 0xffc365 },
        )?;
    } else {
        c.text(&scope, SHARE_SCOPE, 12, false, false, SECONDARY)?;
    }
    if remote && view.matrix.is_some() {
        c.text(
            "Scan to open · trycloudflare.com",
            SHARE_HOST,
            11,
            false,
            false,
            SECONDARY,
        )?;
        c.text(
            "Anyone with the link has access.",
            SHARE_KEY,
            11,
            false,
            false,
            SECONDARY,
        )?;
    } else if let Some((base, key)) = view.url.split_once("/t/") {
        c.text(
            &format!("{base}/t/"),
            SHARE_HOST,
            10,
            false,
            false,
            SECONDARY,
        )?;
        c.text(key, SHARE_KEY, 10, false, false, SECONDARY)?;
    } else if view.error == Some("cloudflared not found") {
        c.text("Install via", SHARE_HOST, 11, false, false, SECONDARY)?;
        c.text(
            "winget install Cloudflare.cloudflared",
            SHARE_KEY,
            11,
            true,
            false,
            WHITE,
        )?;
    } else {
        c.text(
            if remote {
                "Anyone with this link has access."
            } else {
                "Use a trusted network."
            },
            SHARE_HOST,
            11,
            false,
            false,
            SECONDARY,
        )?;
    }
    if view.error.is_none() {
        c.text(
            &format!(
                "{:02}:{:02}  ·  {} transfer{}",
                view.seconds / 60,
                view.seconds % 60,
                view.count,
                if view.count == 1 { "" } else { "s" }
            ),
            SHARE_TIME,
            12,
            true,
            false,
            0x8ad4ff,
        )?;
    }
    c.fill(STOP, 12., rgb(WHITE), 0.12);
    c.text(
        if view.error.is_some() { "Back" } else { "Stop" },
        STOP,
        13,
        true,
        true,
        WHITE,
    )
}
fn cloud(c: &Canvas, x: f32, y: f32, k: f32, a: f32, ink: u32) -> Result<()> {
    let at = |u: f32, v: f32| (x + u * k, y + v * k);
    let path = c.path(at(-28., 10.), true, |p| {
        curve(p, at(-44., 9.), at(-42., -12.), at(-24., -11.));
        curve(p, at(-18., -38.), at(19., -33.), at(20., -11.));
        curve(p, at(42., -16.), at(46., 9.), at(29., 10.));
    })?;
    c.linear(
        &path,
        at(0., -28.),
        at(0., 11.),
        &[(0., rgb(ink), a), (1., rgb(0x687899), a * 0.55)],
        false,
    )
}
fn star(c: &Canvas, x: f32, y: f32, r: f32, a: f32) -> Result<()> {
    let points: [_; 8] = std::array::from_fn(|i| {
        let t = i as f32 * PI / 4.;
        let len = if i % 2 == 0 { r } else { r * 0.29 };
        (x + len * t.cos(), y + len * t.sin())
    });
    c.polygon(&points, rgb(0xdceaff), a)
}
fn moon(c: &Canvas, x: f32, y: f32, k: f32, a: f32) -> Result<()> {
    let at = |u: f32, v: f32| (x + u * k, y + v * k);
    let shape = c.path(at(-3., -22.), true, |p| {
        curve(p, at(-31., -16.), at(-24., 21.), at(0., 21.));
        curve(p, at(11., 21.), at(19., 15.), at(22., 5.));
        curve(p, at(2., 15.), at(-14., -6.), at(-3., -22.));
    })?;
    c.linear(
        &shape,
        at(0., -22.),
        at(0., 21.),
        &[(0., rgb(0xf8faff), a), (1., rgb(0xb7d3ff), a)],
        false,
    )
}
fn rain(c: &Canvas, x: f32, y: f32, w: f32, h: f32, t: f32, a: f32) {
    for i in 0..19 {
        let u = x + (i * 173 % 97) as f32 * w / 97.;
        let phase = (i as f32 * 0.381 + t * 2.5).fract();
        let v = y + phase * (h - 5.);
        c.line(
            (u + 2.1, v),
            (u, v + 5.),
            0.88,
            rgb(0x91cbff),
            a * (0.46 + phase * 0.4),
        );
        if phase > 0.75 {
            let p = (phase - 0.75) * 4.;
            for d in [-1., 1.] {
                dot(
                    c,
                    u + d * 2.8 * p,
                    y + h - 1.8 - (PI * p).sin() * 2.5,
                    0.82,
                    0xb3ecff,
                    a * (1. - p),
                );
            }
        }
    }
}
pub fn compact(c: &mut Canvas, f: &Frame, m: WeatherMood) -> Result<()> {
    let t = f.atmosphere;
    let a = (t * PI).sin();
    let half = f.w / 2. - 21.;
    match m {
        Rain | Storm => {
            rain(c, CX - half, 1., half * 2., f.h - 1., t, a * 0.55);
            if m == Storm {
                cloud(c, CX - 38. + 8. * t, 9., 0.3, a * 0.48, 0x939aba)?;
                if (0.42..0.46).contains(&t) {
                    c.line((CX - 37., 29.), (CX + 37., 29.), 1., rgb(0xbfdfff), 0.62)
                }
            }
        }
        ClearDay => {
            for i in 0..4 {
                let x = CX + half - i as f32 * 6. - t * 10.;
                c.polygon(
                    &[(x, 0.), (x + 5., 0.), (x - 15., 24.), (x - 24., 24.)],
                    tint(m),
                    0.048 * a,
                )?;
            }
        }
        ClearNight => {
            moon(c, CX + half - 5., 11., 0.21, a * 0.9)?;
            for i in 0..6 {
                star(
                    c,
                    CX + if i < 3 { -half } else { 30. } + (i % 3) as f32 * 10.,
                    7. + (i * 7 % 15) as f32,
                    1.9,
                    a * 0.8,
                )?
            }
        }
        Cloudy | Fog => {
            for i in 0..2 {
                cloud(
                    c,
                    CX - 42. + 74. * i as f32 + 12. * t,
                    10.,
                    0.53,
                    a * 0.22,
                    0xe1e9f5,
                )?;
            }
        }
    }
    Ok(())
}
pub fn weather(c: &mut Canvas, f: &Frame) -> Result<()> {
    let name = f
        .sky
        .city
        .as_ref()
        .map_or("Location unavailable", |v| &v.name);
    let Some(w) = f.sky.weather else {
        c.text(name, rect(45., 75., 398., 34.), 19, true, true, WHITE)?;
        return c.text(
            "Weather unavailable  ·  Check Sky & Prayer",
            rect(45., 113., 398., 26.),
            13,
            false,
            true,
            SECONDARY,
        );
    };
    c.text(name, CITY, 14, true, false, 0x91d6ff)?;
    c.text(
        &format!("{}°C", w.temp),
        TEMPERATURE,
        43,
        true,
        false,
        WHITE,
    )?;
    c.text(
        w.label(),
        rect(46., 138., 191., 21.),
        15,
        true,
        false,
        WHITE,
    )?;
    c.text(
        &format!("Feels like {}°   ·   H {}°   L {}°", w.feels, w.high, w.low),
        rect(46., 160., 194., 21.),
        12,
        false,
        false,
        SECONDARY,
    )?;
    let t = f.atmosphere;
    let pulse = (PI * t).sin();
    let offset = (TAU * t).sin() * 5.;
    let bg = c.path((246., 56.), true, |p| {
        to(p, (445., 56.));
        to(p, (445., 182.));
        to(p, (246., 182.));
    })?;
    c.wash(&bg, (346., 112.), 98., tint(w.mood), 0.19 + pulse * 0.07)?;
    match w.mood {
        ClearDay => {
            let (x, y) = (356., 105.);
            for i in 0..12 {
                let a = i as f32 * PI / 6. + offset * 0.024;
                let point = |r: f32| (x + a.cos() * r, y + a.sin() * r);
                c.line(point(34.), point(39. + pulse * 3.), 2., rgb(0xffd790), 0.8)
            }
            c.wash(&bg, (x, y), 62., rgb(0xffb030), 0.43)?;
            dot(c, x, y, 26., 0xffcb65, 1.);
            dot(c, x - 1., y - 2., 24., 0xffe099, 1.);
            cloud(c, 314. + offset, 145., 0.99, 0.95, 0xfafaff)?;
            cloud(c, 374. + offset, 151., 0.71, 0.77, 0xffefe6)?;
        }
        ClearNight => {
            for i in 0..19 {
                star(
                    c,
                    274. + (i * 83 % 143) as f32,
                    68. + (i * 53 % 94) as f32,
                    if i % 4 == 0 { 3.5 } else { 1.7 },
                    0.65 + 0.32 * (i as f32 + t * TAU).sin(),
                )?
            }
            moon(c, 365., 103., 1.24, 1.)?;
            cloud(c, 323. + offset, 147., 0.98, 0.42, 0xc2d4fe)?;
        }
        _ => {
            let storm = w.mood == Storm;
            cloud(c, 369. + offset, 100., 1.04, 0.65, 0x879dbe)?;
            cloud(
                c,
                330. - offset,
                114.,
                1.32,
                0.98,
                if storm { 0x7889ae } else { 0xe6efff },
            )?;
            if matches!(w.mood, Rain | Storm) {
                rain(c, 295., 135., 99., 35., t, 0.92)
            }
            if storm {
                c.polygon(
                    &[
                        (341., 111.),
                        (353., 111.),
                        (343., 129.),
                        (353., 129.),
                        (325., 160.),
                        (334., 137.),
                        (325., 137.),
                    ],
                    rgb(0xf7de94),
                    1.,
                )?;
                if (0.43..0.45).contains(&t) {
                    c.wash(&bg, (345., 120.), 87., rgb(0xc2e2ff), 0.45)?;
                }
            }
            if w.mood == Fog {
                for i in 0..3 {
                    let y = 140. + i as f32 * 9.;
                    c.line(
                        (292. + offset, y),
                        (390. + offset, y),
                        2.,
                        rgb(0xa3b5c9),
                        0.5,
                    )
                }
            }
        }
    }
    Ok(())
}

pub fn prayer(c: &mut Canvas, f: &Frame) -> Result<()> {
    let Some(p) = &f.sky.prayer else {
        return c.text(
            "Schedule unavailable  ·  Check Sky & Prayer",
            rect(47., 84., 394., 50.),
            15,
            true,
            true,
            SECONDARY,
        );
    };
    let city = f.sky.city.as_ref().map_or("", |c| c.name.as_str());
    let (x, y) = DIAL.center();
    let field = c.path((38., 48.), true, |g| {
        to(g, (449., 48.));
        to(g, (449., 189.));
        to(g, (38., 189.))
    })?;
    c.wash(
        &field,
        (x, y),
        78.,
        rgb(0x0f2952),
        if f.glass { 0.94 } else { 0.78 },
    )?;
    let point = |t: f32, r: f32| (x + r * (t * TAU).sin(), y - r * (t * TAU).cos());
    let ring = |radius| rect(x - radius, y - radius, 2. * radius, 2. * radius);
    c.outline(ring(ORBIT), ORBIT, rgb(0x93c5fd), 0.14, c.px.max(0.75));
    for i in 0..24 {
        let hour = i as f32 / 24.;
        let major = i % 6 == 0;
        c.line(
            point(hour, 56.5),
            point(hour, if major { 60. } else { 58.5 }),
            if major { 1.2 } else { 0.8 },
            rgb(0x93c5fd),
            if major { 0.85 } else { 0.42 },
        );
    }
    let progress = f.orb.clamp(0., 1.);
    // Parameterize by angle so the three stops follow the arc even past 180°.
    let divisions = (progress * 144.).ceil() as usize;
    for i in 0..divisions {
        let u = i as f32 / divisions as f32;
        let v = (i + 1) as f32 / divisions as f32;
        let (a, b, t) = if u < 0.62 {
            (rgb(0x2563eb), rgb(0x38bdf8), u / 0.62)
        } else {
            (rgb(0x38bdf8), rgb(0xbae6fd), (u - 0.62) / 0.38)
        };
        let ink = std::array::from_fn(|j| a[j] + (b[j] - a[j]) * t);
        c.line(
            point(progress * u, ORBIT),
            point(progress * v, ORBIT),
            2.25,
            ink,
            1.,
        );
    }
    let (ox, oy) = point(progress, ORBIT);
    c.wash(&field, (ox, oy), 11., rgb(0x239bff), 0.87)?;
    dot(c, ox, oy, 4., 0x38bdf8, 0.92);
    dot(c, ox, oy, 2.8, 0xf0f9ff, 1.);
    c.text(
        if p.tomorrow { "TOMORROW" } else { "NEXT" },
        DIAL_LABEL,
        9,
        true,
        true,
        0x93c5fd,
    )?;
    c.text(NAMES[p.next], DIAL_NAME, 19, true, true, 0xffffff)?;
    c.text(&hhmm(p.time), DIAL_TIME, 13, true, true, 0x7dd3fc)?;
    c.text(
        &countdown(p.remaining),
        DIAL_COUNTDOWN,
        10,
        false,
        true,
        0xc5d7ed,
    )?;
    c.text(city, DIAL_CITY, 11, true, true, 0x93c5fd)?;
    c.fill(DIAL_DIVIDER, 0.5, rgb(0x93c5fd), 0.13);
    for (i, name) in NAMES.iter().enumerate() {
        let row = schedule_row(i);
        let [marker, label, time] = schedule_fields(i);
        let (dx, dy) = marker.center();
        let active = i == p.next;
        let passed = !active && (p.tomorrow || i < p.next);
        let mut stamp = p.today[i];
        let (ink, time_ink) = if active {
            // After Isya the first row follows tomorrow's actual dawn.
            stamp = p.time;
            let radius = row.h * 0.5;
            let edge = row.x + row.w;
            let capsule = c.path((row.x + radius, row.y), true, |g| {
                to(g, (row.x + radius, row.y));
                lower_arc(g, (row.x, row.y + radius), radius);
                lower_arc(g, (row.x + radius, row.y + row.h), radius);
                to(g, (edge - radius, row.y + row.h));
                lower_arc(g, (edge, row.y + radius), radius);
                lower_arc(g, (edge - radius, row.y), radius);
            })?;
            c.linear(
                &capsule,
                (row.x, dy),
                (edge, dy),
                &[(0., rgb(0x1e3a8a), 0.45), (1., rgb(0x0284c7), 0.30)],
                false,
            )?;
            c.outline(row, radius, rgb(0x38bdf8), 0.55, c.px);
            c.wash(&capsule, (dx, dy), 10., rgb(0x38bdf8), 0.7)?;
            dot(c, dx, dy, 2.8, 0x82ebff, 1.);
            (0xffffff, 0xbae6fd)
        } else if passed {
            dot(c, dx, dy, 2.25, 0x5b7394, 1.);
            let slate = if f.glass { 0xb1c6db } else { 0x8196b1 };
            (slate, slate)
        } else {
            c.outline(marker.inset(2.25), 2.75, rgb(0x77b8f9), 0.8, 1.);
            (0xe0e9f6, 0xd5e7fb)
        };
        c.text(name, label, 13, active, false, ink)?;
        c.text(&hhmm(stamp), time, 13, active, true, time_ink)?;
    }
    Ok(())
}

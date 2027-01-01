use super::{
    layout::CX,
    renderer::{rgb, to, Canvas, WHITE},
};
use crate::core::{
    color::{mix, Rgb},
    motif::{smooth, Pose},
    power::Tone,
    state::Frame,
};
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_4};
use windows::core::Result;

type Point = (f32, f32);
#[derive(Clone, Copy)]
struct Corner {
    top: Point,
    bottom: Point,
    depth: f32,
}

/// Rotate the four columns once. Crown, walls, seams and visors all share
/// these projected corners, including through a change of visible faces.
fn project(center: Point, r: f32, pose: Pose, sleep: f32) -> [Corner; 4] {
    let (yaw_s, yaw_c) = (FRAC_PI_4 + pose.turn + pose.glance).sin_cos();
    let (pitch_s, pitch_c) = (0.61548 + pose.tilt).sin_cos();
    let k = r * FRAC_1_SQRT_2;
    let squash = pose.unfold * (1. - 0.12 * sleep + 0.042 * pose.breath + 0.09 * pose.stretch);
    let height = k * pitch_c * squash;
    let y = center.1 - pose.hop + 1.6 * sleep - 0.38 * pose.breath;
    [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(x, z)| {
        let depth = x * yaw_s + z * yaw_c;
        let sx = center.0 + k * (x * yaw_c - z * yaw_s);
        let sy = y + k * depth * pitch_s * squash;
        Corner {
            top: (sx, sy - height),
            bottom: (sx, sy + height),
            depth: depth * pitch_c,
        }
    })
}

#[derive(Clone, Copy)]
struct Wall(Corner, Corner);
impl Wall {
    // The midpoint of a unit cube wall is its outward unit normal.
    fn facing(self) -> f32 {
        (self.0.depth + self.1.depth) * 0.5
    }
    fn visibility(self) -> f32 {
        smooth((self.facing() - 0.15) / 0.25)
    }
    fn uv(self, u: f32, v: f32) -> Point {
        let lerp = |a: Point, b: Point, t: f32| (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1));
        let top = lerp(self.0.top, self.1.top, u);
        let bottom = lerp(self.0.bottom, self.1.bottom, u);
        lerp(top, bottom, v)
    }
    /// A rounded capsule in local face coordinates. Flatten and widen on
    /// closure, then bend the centerline into an arch for a charging smile.
    fn visor(self, pose: Pose) -> [Point; 34] {
        let happy = pose.happy;
        let close = (pose.blink + happy).clamp(0., 1.);
        let w = 0.125 + pose.curious * 0.075 + 0.108 * close + 0.045 * happy;
        let h = 0.214 - 0.153 * close + 0.009 * happy - 0.035 * pose.blink * (1. - pose.blink) * 4.;
        let cap = w.min(h);
        // Counter the projected wall slope as lids close. A sleeping visor
        // stays level in screen space while its width still tracks the face.
        let slope = (self.1.top.1 - self.0.top.1) / (self.0.bottom.1 - self.0.top.1).max(0.0001);
        let level = smooth(pose.blink / 0.48) + 0.40 * happy;
        std::array::from_fn(|i| {
            let j = if i < 17 { i } else { 33 - i };
            let x = w * (j as f32 / 8. - 1.);
            let u = 0.5 + x;
            let mid = 0.47 + 0.055 * close + happy * (0.235 * (x / w).powi(2) - 0.15)
                - x * slope * level.min(1.);
            let d = (x.abs() - w + cap).max(0.);
            let dy = h - cap + (cap * cap - d * d).max(0.).sqrt();
            self.uv(u, mid + if i < 17 { -dy } else { dy })
        })
    }
}

fn crown_color(tone: Tone, p: Pose) -> Rgb {
    let tint = match tone {
        Tone::Silver => 0.,
        Tone::Emerald => p.happy * 0.93,
        Tone::Amber | Tone::Coral => 0.68,
    };
    let mut crown = mix(rgb(WHITE), rgb(tone.color()), tint);
    if p.night && tone == Tone::Silver {
        crown = mix(crown, rgb(0xffc984), 0.22)
    }
    mix(crown, rgb(0x0a84ff), p.curious)
}
pub fn kubo(
    c: &Canvas,
    center: Point,
    r: f32,
    pose: Pose,
    sleep: f32,
    tone: Tone,
    accent: Rgb,
) -> Result<()> {
    let width = (r * 0.115).max(1.);
    let ink = rgb(WHITE);
    if pose.unfold < 0.02 {
        c.line(
            (center.0 - r, center.1),
            (center.0 + r, center.1),
            width,
            ink,
            1.,
        );
        return Ok(());
    }
    let verts = project(center, r, pose, sleep);
    let top = verts.map(|v| v.top);
    let crown = c.path(top[0], true, |p| {
        for &pt in &top[1..] {
            to(p, pt)
        }
    })?;
    let light = mix(
        crown_color(tone, pose),
        accent,
        pose.headphones * (0.33 + 0.22 * pose.nod) * (1. - pose.happy),
    );
    let shimmer =
        (pose.blink * (1. - sleep) * 0.23 + pose.happy * 0.4 + pose.breath * 0.22).min(0.46);
    let dim = 1. - 0.4 * sleep;
    let cx = center.0;
    let cy = top.iter().map(|pt| pt.1).sum::<f32>() * 0.25;
    c.horizontal_fill(
        &crown,
        cx - r,
        cx + r,
        &[
            (0., light, 0.26 * dim),
            (0.32, light, (0.58 + shimmer).min(1.) * dim),
            (0.62, light, (0.37 + shimmer) * dim),
            (1., light, 0.19 * dim),
        ],
    )?;
    c.wash(
        &crown,
        (cx - r * 0.18, cy),
        r * 0.86,
        light,
        dim * (0.18 + shimmer),
    )?;
    let opacity = pose.unfold * dim;
    let edge = mix(rgb(0x0e0e11), ink, dim);
    let mut edges = [false; 4];
    for i in 0..4 {
        let j = (i + 1) % 4;
        let wall = Wall(verts[i], verts[j]);
        if wall.facing() <= 0. {
            continue;
        }
        let Wall(a, b) = wall;
        let shade = 0.096 + 0.052 * (cx - wall.uv(0.5, 0.5).0) / r;
        c.polygon(&[a.top, b.top, b.bottom, a.bottom], ink, opacity * shade)?;
        let vis = wall.visibility();
        if vis > 0. {
            c.polygon(
                &wall.visor(pose),
                rgb(0xf8f9fc),
                vis * pose.unfold * (1. - 0.14 * sleep),
            )?;
        }
        c.line(a.bottom, b.bottom, width, edge, pose.unfold * 0.94);
        edges[i] = true;
        edges[j] = true;
    }
    for (i, v) in verts.iter().enumerate() {
        if edges[i] {
            let strength = if v.depth > 0.6 { 0.70 } else { 0.96 };
            c.line(v.top, v.bottom, width, edge, pose.unfold * strength)
        }
    }
    c.stroke(&crown, mix(rgb(0x0e0e11), light, dim), 1., width);
    if pose.headphones > 0. {
        headset(c, verts, pose, accent)?;
    }
    if pose.dream > 0. {
        for i in 0..3 {
            let d = i as f32;
            let phase = (pose.dream * 1.32 - d * 0.16).clamp(0., 1.);
            let x = cx + 9. + d * 6. + phase * 3.;
            let y = center.1 - 5. - d * 2.1 - phase * 3.;
            let w = 2.4 + 0.8 * d;
            let z = c.path((x, y), false, |p| {
                to(p, (x + w, y));
                to(p, (x, y + w));
                to(p, (x + w, y + w))
            })?;
            c.stroke(
                &z,
                ink,
                (std::f32::consts::PI * phase).sin().max(0.) * 0.9,
                1.,
            );
        }
    }
    Ok(())
}

// Anchor cups to the two extremal projected columns. Their depth offsets
// and the arch change with pitch and yaw, even during a nod.
fn headset(c: &Canvas, verts: [Corner; 4], p: Pose, tint: Rgb) -> Result<()> {
    let mut ordered = verts;
    ordered.sort_by(|a, b| a.top.0.total_cmp(&b.top.0));
    let [left, _, _, right] = ordered;
    let anchor =
        |v: Corner, sign: f32| (v.top.0 + 2. * sign, v.top.1 + 0.55 * (v.bottom.1 - v.top.1));
    let (a, b) = (anchor(left, -1.), anchor(right, 1.));
    let top = verts.iter().map(|v| v.top.1).fold(f32::MAX, f32::min) - 2.35;
    let mid = (a.0 + b.0) * 0.5;
    let band = c.path(a, false, |s| {
        super::renderer::curve(s, (a.0, top + 3.), (mid - 6., top), (mid, top));
        super::renderer::curve(s, (mid + 6., top), (b.0, top + 3.), b);
    })?;
    c.stroke(&band, mix(rgb(WHITE), tint, 0.28), p.headphones, 1.45);
    for ((x, y), sign, v) in [(a, -1., left), (b, 1., right)] {
        let w = 2.1 + 0.5 * v.depth;
        let h = (v.bottom.1 - v.top.1) * 0.38;
        let shape = c.path((x - w, y - h + 1.), true, |sink| {
            for (dx, dy) in [
                (-w + 1., -h),
                (w - 1., -h),
                (w, -h + 1.),
                (w, h - 1.),
                (w - 1., h),
                (-w + 1., h),
                (-w, h - 1.),
            ] {
                to(sink, (x + dx, y + dy - sign * dx * 0.18))
            }
        })?;
        c.horizontal_fill(
            &shape,
            x - w,
            x + w,
            &[
                (0., rgb(0x24242a), p.headphones),
                (0.5, rgb(0x44454b), p.headphones),
                (1., rgb(0x111116), p.headphones),
            ],
        )?;
        c.stroke(
            &shape,
            mix(tint, rgb(WHITE), 0.24 + 0.65 * p.nod),
            p.headphones,
            1.15 + p.nod * 0.45,
        );
    }
    Ok(())
}
pub fn draw(c: &Canvas, f: &Frame, tone: Tone) -> Result<()> {
    use crate::core::weather::WeatherMood;
    let phones = f.pose.headphones;
    let mood = f.sky.weather.map(|w| w.mood);
    let amount = (f.atmosphere * std::f32::consts::PI).sin().max(0.);
    let rain = if mood == Some(WeatherMood::Rain) {
        amount
    } else {
        0.
    };
    let center = (
        CX - 2. * rain,
        f.h.min(32.) * 0.46 + 1.65 * phones + rain * 2.9,
    );
    let r = 9.6 - 1.45 * phones - rain * 1.65;
    kubo(c, center, r, f.pose, f.sleep, tone, f.tint)?;
    if amount > 0. && mood == Some(WeatherMood::ClearDay) {
        let corners = project(center, r, f.pose, f.sleep);
        for i in 0..4 {
            let wall = Wall(corners[i], corners[(i + 1) % 4]);
            let a = amount * wall.visibility();
            if a > 0. {
                let points = [
                    (0.06, 0.16),
                    (0.94, 0.16),
                    (0.89, 0.59),
                    (0.71, 0.76),
                    (0.27, 0.76),
                    (0.1, 0.60),
                ]
                .map(|(u, v)| wall.uv(u, v));
                c.polygon(&points, rgb(0x070b13), a)?;
                c.line(points[0], points[1], 1., rgb(0xffdf9b), a);
                c.line(
                    wall.uv(0.42, 0.24),
                    wall.uv(0.28, 0.5),
                    0.9,
                    rgb(0xb1ddff),
                    a,
                );
            }
        }
    }
    if rain > 0. {
        let x = CX + 2.;
        let y = 7. + (1. - rain) * 3.;
        let canopy = c.path((x - 15., y), true, |p| {
            super::renderer::curve(p, (x - 11., y - 8.5), (x + 10., y - 9.), (x + 15., y + 0.8));
            for (a, b) in [(15., 5.), (5., -5.), (-5., -15.)] {
                super::renderer::curve(
                    p,
                    (x + a - 3., y - 2.),
                    (x + b + 3., y - 2.),
                    (x + b, y + 0.5),
                )
            }
        })?;
        c.horizontal_fill(
            &canopy,
            x - 15.,
            x + 15.,
            &[
                (0., rgb(0x6185bc), rain),
                (0.38, rgb(0xb4e3ff), rain),
                (0.75, rgb(0x4a8ee3), rain),
                (1., rgb(0x28599c), rain),
            ],
        )?;
        c.line((x + 7., y), (x + 7., 23.), 1., rgb(0xa5d4ff), rain);
        let hook = c.path((x + 7., 23.), false, |p| {
            super::renderer::curve(p, (x + 7., 26.), (x + 11., 26.), (x + 11., 23.))
        })?;
        c.stroke(&hook, rgb(0xb7dcff), rain, 1.);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: Point, b: Point) {
        assert!((a.0 - b.0).hypot(a.1 - b.1) < 0.0001, "{a:?} vs {b:?}")
    }
    #[test]
    fn quarter_turn_reveals_an_identical_pair_on_the_next_faces() {
        let normal = project((0., 0.), 9., Pose::default(), 0.);
        for i in 1..=4 {
            let pose = Pose {
                turn: 2. * FRAC_PI_4 * i as f32,
                ..Default::default()
            };
            let next = project((0., 0.), 9., pose, 0.);
            for j in 0..4 {
                let a = Wall(next[j], next[(j + 1) % 4]);
                let b = Wall(normal[(i + j) % 4], normal[(i + j + 1) % 4]);
                near(a.0.top, b.0.top);
                near(a.1.bottom, b.1.bottom);
                assert_eq!(a.visibility(), b.visibility());
                for (p, q) in a.visor(pose).into_iter().zip(b.visor(Pose::default())) {
                    near(p, q)
                }
            }
        }
    }
    #[test]
    fn uv_projection_foreshortens_and_culls_grazing_and_rear_walls() {
        let mut seen_fade = false;
        for degree in 0..360 {
            let p = Pose {
                turn: (degree as f32).to_radians(),
                ..Default::default()
            };
            let v = project((0., 0.), 10., p, 0.);
            let mut visible = 0;
            for i in 0..4 {
                let w = Wall(v[i], v[(i + 1) % 4]);
                near(w.uv(0., 0.), w.0.top);
                near(w.uv(1., 1.), w.1.bottom);
                near(w.uv(1., 0.), w.1.top);
                near(w.uv(0., 1.), w.0.bottom);
                if w.facing() <= 0.15 {
                    assert_eq!(w.visibility(), 0.)
                } else {
                    seen_fade |= w.visibility() < 1.;
                    visible += 1;
                    let mark = w.visor(p);
                    let projected = (mark[0].0 - mark[16].0).abs();
                    assert!((projected - 0.25 * (w.0.top.0 - w.1.top.0).abs()).abs() < 0.0001);
                    for (x, y) in mark {
                        let u = (x - w.0.top.0) / (w.1.top.0 - w.0.top.0);
                        assert!((0.0..=1.0).contains(&u));
                        assert!(w.uv(u, 0.).1 < y && y < w.uv(u, 1.).1);
                    }
                }
            }
            assert!((1..=2).contains(&visible));
        }
        assert!(seen_fade);
    }
    #[test]
    fn sleep_keeps_depth_and_narrows_both_visors_happy_raises_the_middle() {
        let rest = Pose::default();
        let mut nap = rest;
        nap.express(Tone::Silver, crate::core::power::Effect::Still, 1.);
        let a = project((0., 0.), 9.6, rest, 0.);
        let b = project((0., 0.), 9.6, nap, 1.);
        let height = |c: Corner| c.bottom.1 - c.top.1;
        assert!(height(b[2]) > 7. && height(b[2]) < height(a[2]));
        assert!(((b[2].bottom.1 + b[0].top.1) * 0.5 - 1.6).abs() < 0.001);
        for i in [1, 2] {
            let w = Wall(a[i], a[i + 1]);
            let mark = Wall(b[i], b[i + 1]).visor(nap);
            assert!((mark[0].1 - mark[16].1).abs() < 0.001);
            assert!((mark[8].1 - mark[25].1).abs() < 1.5);
            let joyful = Pose { happy: 1., ..rest };
            let m = w.visor(joyful);
            assert!(m[8].1 + 1.5 < (m[0].1 + m[16].1) * 0.5);
            assert!(crown_color(Tone::Emerald, joyful)[1] > crown_color(Tone::Emerald, joyful)[0]);
        }
    }
}

use super::{
    layout::{rect, CX},
    renderer::{rgb, to, Canvas, WHITE},
};
use crate::{
    config::IdleStyle,
    core::{
        color::{mix, Rgb},
        motif::{smooth, Pose},
        power::Tone,
        state::Frame,
    },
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
    let squash = pose.unfold * (1. - 0.12 * sleep + 0.042 * pose.breath);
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
        let w = 0.125 + 0.108 * close + 0.045 * happy;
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
    mix(rgb(WHITE), rgb(tone.color()), tint)
}
pub fn prism(c: &Canvas, center: Point, r: f32, pose: Pose, sleep: f32, tone: Tone) -> Result<()> {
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
    let light = crown_color(tone, pose);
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
    Ok(())
}

pub fn draw(c: &Canvas, f: &Frame, tone: Tone) -> Result<()> {
    let y = f.h.min(32.) * 0.46;
    let ivory = rgb(WHITE);
    let pose = f.pose;
    match f.style {
        IdleStyle::Prism => prism(c, (CX, y), 9.6, pose, f.sleep, tone)?,
        IdleStyle::Orbit => {
            let (sin, cos) = pose.orbit.sin_cos();
            let radius = 16. * pose.unfold;
            // Elliptic projection. The near satellite grows as the far one recedes.
            for direction in [-1., 1.] {
                let depth = direction * sin;
                let x = CX + direction * radius * cos;
                let sy = y + depth * 7.2;
                let r = 2.05 + depth * 0.36;
                c.fill(
                    rect(x - r, sy - r, 2. * r, 2. * r),
                    r,
                    ivory,
                    0.82 + 0.17 * depth,
                );
            }
            let r = 3.65 + 0.36 * sin.abs();
            c.fill(rect(CX - r, y - r, r * 2., r * 2.), r, ivory, 1.);
            c.fill(
                rect(CX - 1.6, y - 2.35, 1.7, 1.1),
                0.55,
                rgb(0xffffff),
                0.85,
            );
        }
        IdleStyle::Silk => {
            let half = 10. + 26. * pose.unfold;
            if let Some(progress) = pose.wave {
                let wave = |x: f32| {
                    y - 7.2
                        / ((x + half + 19. - progress * (2. * half + 38.)) / 5.4)
                            .cosh()
                            .powi(2)
                };
                let path = c.path((CX - half, wave(-half)), false, |p| {
                    for i in 1..=96 {
                        let x = half * (i as f32 / 48. - 1.);
                        to(p, (CX + x, wave(x)));
                    }
                })?;
                c.stroke(&path, ivory, 0.93, 1.5);
            } else {
                c.line((CX - half, y), (CX + half, y), 1.5, ivory, 0.93);
            }
        }
        IdleStyle::Minimal => {}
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

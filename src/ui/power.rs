use super::{
    layout::{rect, CX},
    renderer::{lower_arc, rgb, to, Canvas, WHITE},
};
use crate::{
    core::{
        color::{mix, Rgb},
        power::{Effect, Tone},
        state::Frame,
    },
    platform::system::Status,
};
use windows::{core::Result, Win32::Graphics::Direct2D::ID2D1PathGeometry};

const RIBBON_THICKNESS: f32 = 2.2;
const WRAP: f32 = std::f32::consts::FRAC_PI_2 * 0.88;
type Point = (f32, f32);
struct Contour {
    half_flat: f32,
    radius: f32,
    y: f32,
    half: f32,
    core: f32,
}
impl Contour {
    fn new(width: f32, height: f32, radius: f32) -> Self {
        let half_flat = (width * 0.5 - radius).max(0.);
        Self {
            half_flat,
            radius,
            y: height,
            core: 1.9 + (RIBBON_THICKNESS - 1.9) * ((height - 11.) / 21.).clamp(0., 1.),
            half: half_flat + radius * WRAP,
        }
    }
    fn extent(&self, level: u8) -> f32 {
        self.half * (level.min(100) as f32 / 100.)
    }
    /// Distance is measured on the outside arc. Inset along its normal
    /// so the two boundaries meet at the same angle even on a curved tip.
    fn point(&self, offset: f32, inset: f32) -> Point {
        let d = offset.abs().min(self.half);
        if d <= self.half_flat {
            return (CX + offset, self.y - inset);
        }
        let (sin, cos) = ((d - self.half_flat) / self.radius).sin_cos();
        let r = self.radius - inset;
        (
            CX + offset.signum() * (self.half_flat + r * sin),
            self.y - self.radius + r * cos,
        )
    }
    fn contour_point(&self, offset: f32) -> Point {
        self.point(offset, 0.)
    }
    fn taper(span: f32) -> f32 {
        14_f32.min(span * 0.38)
    }
    fn thickness(&self, span: f32, offset: f32) -> f32 {
        if offset.abs() >= span {
            return 0.;
        }
        self.core * ((span - offset.abs()) / Self::taper(span)).min(1.)
    }
    fn inner(&self, span: f32, offset: f32) -> Point {
        self.point(offset, self.thickness(span, offset))
    }
    // Three exact straight segments on a flat lip. Refine only the curved
    // portion of the sloped inside face, keeping both tangencies explicit.
    fn inside_offsets(&self, span: f32) -> Vec<f32> {
        let mut ds = vec![span - Self::taper(span), span];
        if span > self.half_flat {
            let steps = ((span - self.half_flat) / 0.4).ceil() as usize;
            for i in 0..steps {
                ds.push(self.half_flat + (span - self.half_flat) * i as f32 / steps as f32);
            }
            ds.sort_unstable_by(f32::total_cmp);
            ds.dedup();
        }
        ds
    }
    fn shape(&self, c: &Canvas, span: f32) -> Result<ID2D1PathGeometry> {
        let flat = self.half_flat;
        let inside = self.inside_offsets(span);
        c.path(self.contour_point(-span), true, |path| {
            if span > flat {
                lower_arc(path, self.contour_point(-flat), self.radius);
                to(path, self.contour_point(flat));
                lower_arc(path, self.contour_point(span), self.radius);
            } else {
                to(path, self.contour_point(span));
            }
            for &d in inside.iter().rev().skip(1) {
                to(path, self.inner(span, d))
            }
            for &d in inside.iter().take(inside.len() - 1) {
                to(path, self.inner(span, -d))
            }
        })
    }
    fn fill(&self, c: &Canvas, span: f32, ink: Rgb, opacity: f32, effect: Effect) -> Result<()> {
        if span <= 0. {
            return Ok(());
        }
        let shape = self.shape(c, span)?;
        let taper = Self::taper(span);
        let xmax = self.contour_point(span).0 - CX;
        // Evaluate brightness in arc-length space, then project each stop
        // into the brush. This keeps the moving light inside the bevel.
        let mut ds = vec![0.];
        for i in 0..=8 {
            ds.push(span - taper * i as f32 / 8.);
        }
        if let Effect::Completion(t) | Effect::Surge(t) = effect {
            for i in -10..=10 {
                let d = t * span + i as f32;
                if d > 0. && d < span {
                    ds.push(d)
                }
            }
        }
        ds.sort_unstable_by(f32::total_cmp);
        ds.dedup();
        let mut stops = Vec::with_capacity(ds.len() * 2);
        for d in ds
            .iter()
            .rev()
            .map(|d| -d)
            .chain(ds.iter().skip(1).copied())
        {
            let x = (self.contour_point(d).0 - CX) / xmax;
            let u = ((span - d.abs()) / taper).clamp(0., 1.);
            let fade = 1. - (1. - u).powi(3);
            let (light, intensity) = match effect {
                Effect::Completion(t) | Effect::Surge(t) => {
                    let delta = (d.abs() - span * t) / 5.8;
                    (
                        rgb(0xd6ffe4),
                        0.94 * (4. * t * (1. - t)).sqrt() * (-delta * delta).exp(),
                    )
                }
                Effect::Heartbeat(v) => (rgb(0xffedd1), 0.67 * v),
                Effect::Still => (ink, 0.),
            };
            stops.push((
                (0.5 + 0.5 * x).clamp(0., 1.),
                mix(ink, light, intensity),
                opacity * fade,
            ));
        }
        c.horizontal_fill(&shape, CX - xmax, CX + xmax, &stops)
    }
}
fn fraction(level: u8, tick: usize) -> f32 {
    (level as f32 / 20. - tick as f32).clamp(0., 1.)
}
pub fn ticks(c: &Canvas, x: f32, y: f32, status: &Status) {
    let Some(n) = status.battery else { return };
    let ink = rgb(status.color());
    for i in 0..5 {
        let rail = rect(x + 4. * i as f32, y - 4.5, 2.2, 9.);
        c.fill(rail, 1.1, rgb(WHITE), 0.15);
        let h = rail.h * fraction(n, i);
        if h > 0. {
            c.fill(
                rect(rail.x, rail.y + rail.h - h, rail.w, h),
                1.1_f32.min(h * 0.5),
                ink,
                0.96,
            );
        }
    }
}
pub fn horizon(c: &Canvas, f: &Frame, radius: f32, status: &Status) -> Result<()> {
    let rim = Contour::new(f.w, f.h, radius);
    if let Some((crate::core::live::Kind::Timer, t)) = &f.live.pulse {
        return rim.fill(c, rim.half, rgb(0x36dd99), 0.9, Effect::Completion(*t));
    }
    if let Some(clock) = f.live.clock.filter(|v| v.running) {
        rim.fill(c, rim.half, rgb(0xb4ecff), 0.10, Effect::Still)?;
        return rim.fill(
            c,
            rim.half * clock.fraction(),
            rgb(0x42ccff),
            0.95,
            Effect::Still,
        );
    }
    let Some(level) = status.battery else {
        return Ok(());
    };
    rim.fill(c, rim.half, rgb(0xffffff), 0.07, Effect::Still)?;
    let alpha = if status.tone() == Tone::Silver {
        0.62
    } else {
        1.
    };
    rim.fill(c, rim.extent(level), rgb(status.color()), alpha, f.power)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contour_is_centered_and_proportional_at_all_charge_levels() {
        let rim = Contour::new(156., 32., 16.);
        assert_eq!(rim.contour_point(0.), (CX, 32.));
        assert_eq!(rim.half_flat, 62.);
        assert_eq!(rim.radius, 16.);
        for level in [0, 8, 20, 50, 85, 100, 255] {
            let s = rim.extent(level);
            let (x, y) = rim.contour_point(s);
            let (left, h) = rim.contour_point(-s);
            assert!((left + x - 2. * CX).abs() < 0.0001);
            assert_eq!(y, h);
            assert!((s / rim.half - level.min(100) as f32 / 100.).abs() < 0.0001);
            if level <= 50 {
                assert_eq!((x, y), (CX + s, rim.y));
            } else {
                assert!(y < rim.y && y >= rim.y - rim.radius);
                assert!(((x - CX - rim.half_flat).hypot(y - 16.) - rim.radius).abs() < 0.0001);
            }
        }
        assert_eq!(rim.contour_point(1e5), rim.contour_point(rim.half));
    }
    #[test]
    fn arc_is_continuous_and_tangent_at_both_joins() {
        let rim = Contour::new(156., 32., 16.);
        for sign in [-1., 1.] {
            let point = |d| rim.contour_point(sign * (rim.half_flat + d));
            let (a, b) = point(-0.01);
            let (x, y) = point(0.);
            let (u, v) = point(0.01);
            assert_eq!((x, y), (CX + sign * 62., 32.));
            assert!(((u - a) * sign - 0.02).abs() < 0.0001 && (b - v).abs() < 0.0001);
            for i in 0..=100 {
                let (u, v) = point((rim.half - rim.half_flat) * i as f32 / 100.);
                assert!(((u - x).hypot(v - 16.) - 16.).abs() < 0.0001);
                assert!(v >= 16. + 16. * WRAP.cos() - 0.0001);
            }
        }
    }
    #[test]
    fn diving_ribbon_is_symmetric_tapers_linearly_and_stays_in_the_shell() {
        let rim = Contour::new(156., 32., 16.);
        for level in [0, 8, 18, 60, 75, 80, 85, 90, 100] {
            let span = rim.extent(level);
            let taper = Contour::taper(span);
            for side in [-1., 1.] {
                assert_eq!(rim.inner(span, span * side), rim.contour_point(span * side));
            }
            if level == 0 {
                assert_eq!(span, 0.);
                continue;
            }
            let mut prior = 0.;
            for i in 0..=100 {
                let d = span - taper * i as f32 / 100.;
                let thickness = rim.thickness(span, d);
                assert!(thickness >= prior);
                assert!((thickness - RIBBON_THICKNESS * i as f32 / 100.).abs() < 0.0001);
                prior = thickness;
            }
            for d in rim
                .inside_offsets(span)
                .into_iter()
                .chain((0..=500).map(|i| span * i as f32 / 500.))
            {
                let (x, y) = rim.inner(span, d);
                let (u, v) = rim.inner(span, -d);
                assert!((x + u - 2. * CX).abs() < 0.0001 && y == v);
                let (a, b) = rim.contour_point(d);
                assert!(((a - x).hypot(b - y) - rim.thickness(span, d)).abs() < 0.0001);
                for (x, y) in [(x, y), (u, v), (a, b), rim.contour_point(-d)] {
                    let dx = ((x - CX).abs() - rim.half_flat).max(0.);
                    assert!(dx.hypot(y - 16.) <= 16.0001);
                }
            }
        }
    }
    #[test]
    fn ticks_show_partial_charge() {
        for n in 0..=100 {
            let sum: f32 = (0..5).map(|i| fraction(n, i)).sum();
            assert!((sum * 20. - n as f32).abs() < 0.001);
        }
        assert_eq!(fraction(70, 3), 0.5);
        assert_eq!(fraction(70, 4), 0.);
    }
}

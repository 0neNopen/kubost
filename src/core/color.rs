pub type Rgb = [f32; 3];
pub const NEUTRAL: Rgb = [0.79, 0.81, 0.85];
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
fn luminance(rgb: Rgb) -> f32 {
    let [r, g, b] = rgb.map(|v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}
/// Cluster by 3 high bits per sRGB channel. Discard the transparent
/// surround and uncolored type, then bound chroma and relative luminance.
pub fn accent(pixels: &[u8]) -> Rgb {
    let mut bins = vec![(0u32, [0.; 3]); 512];
    for p in pixels.as_chunks::<4>().0 {
        if p[3] < 192 {
            continue;
        }
        let rgb = [p[2], p[1], p[0]];
        if rgb.iter().max().unwrap() - rgb.iter().min().unwrap() < 22 {
            continue;
        }
        let key = rgb.iter().fold(0usize, |k, c| k * 8 + (*c as usize >> 5));
        let (count, total) = &mut bins[key];
        *count += 1;
        for i in 0..3 {
            total[i] += rgb[i] as f32 / p[3] as f32;
        }
    }
    let Some((n, sum)) = bins.into_iter().filter(|b| b.0 > 0).max_by_key(|b| b.0) else {
        return NEUTRAL;
    };
    let c = sum.map(|x| x / n as f32);
    let low = c.into_iter().fold(1., f32::min);
    let high = c.into_iter().fold(0., f32::max);
    let span = (high - low).clamp(0.28, 0.62);
    let mut out = c.map(|x| 0.96 - span * (high - x) / (high - low).max(0.001));
    let y = luminance(out);
    if !(0.34..=0.58).contains(&y) {
        let target = if y < 0.34 { [1.; 3] } else { [0.; 3] };
        let mut a = 0.;
        let mut b = 1.;
        for _ in 0..10 {
            let t = (a + b) / 2.;
            let l = luminance(mix(out, target, t));
            if (y < 0.34 && l < 0.36) || (y > 0.58 && l > 0.56) {
                a = t
            } else {
                b = t
            }
        }
        out = mix(out, target, b);
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignores_alpha_and_achromatic_backgrounds() {
        assert_eq!(accent(&[0, 0, 200, 0, 219, 222, 223, 255]), NEUTRAL);
        let rgb = accent(&[15, 35, 240, 255, 18, 38, 242, 255, 240, 0, 0, 255]);
        assert!(rgb[0] > rgb[2] && rgb[0] > rgb[1]);
    }
    #[test]
    fn bright_and_dark_hues_are_calibrated() {
        for p in [
            [255, 0, 0, 255],
            [0, 255, 255, 255],
            [0, 0, 50, 255],
            [55, 210, 12, 255],
        ] {
            let c = accent(&p);
            assert!((0.33..=0.59).contains(&luminance(c)));
            assert!(c.iter().all(|x| (0.0..=1.).contains(x)));
            let d = c.into_iter().fold(0., f32::max) - c.into_iter().fold(1., f32::min);
            assert!((0.2..=0.63).contains(&d));
        }
    }
}

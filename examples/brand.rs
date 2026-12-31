//! Regenerate the multi-resolution Windows icon from the vector mark.
use kubost::platform::brand_icon::{in_visor, wire_distance};
use std::{fs, io};

fn pixel(x: f32, y: f32, stroke: f32) -> Option<[f32; 3]> {
    let lip = ((18. - y) / 12.).clamp(0., 1.);
    let side = 27. + 4. * lip * lip * (3. - 2. * lip);
    let bottom = if y < 41. {
        f32::INFINITY
    } else {
        17. - (x - 10.).max(0.).hypot(y - 41.)
    };
    let distance = (y - 6.).min(side - x).min(bottom);
    if distance < -0.625 {
        return None;
    }
    if distance < 0.625 {
        return Some([86., 86., 93.]);
    }
    if wire_distance(x, y - 32., 16.5) < stroke * 0.5 || in_visor(x, y - 32., 16.5, 0.125) {
        return Some([239., 242., 247.]);
    }
    let slope = x * 19. / 33.;
    let value = if x <= 16.5 && y >= 13. + slope && y <= 32. - slope {
        151. - (y - 13.) * 5.1
    } else {
        33. - 26. * (y - 6.) / 52.
    };
    Some([value, value + 1., value + 4.])
}
fn dib(n: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    for v in [40, n as u32, (n * 2) as u32, 0x00200001, 0, 0, 0, 0, 0, 0] {
        bytes.extend(v.to_le_bytes());
    }
    let stroke = (55. / n as f32).max(2.25);
    for j in (0..n).rev() {
        for i in 0..n {
            let mut sums = [0.; 3];
            let mut a = 0_u32;
            let coord = |i: usize, u: usize| (i as f32 + (u as f32 + 0.5) / 8.) * 64. / n as f32;
            for v in 0..8 {
                for u in 0..8 {
                    let x = coord(i, u) - 32.;
                    let y = coord(j, v);
                    if let Some(mut ink) = pixel(x.abs(), y, stroke) {
                        if (-16.5..0.).contains(&x)
                            && y >= 32. + x * 19. / 33.
                            && y <= 51. + x * 19. / 33.
                            && wire_distance(x, y - 32., 16.5) >= stroke * 0.5
                            && !in_visor(x, y - 32., 16.5, 0.125)
                        {
                            ink = [36., 37., 42.]
                        }
                        for k in 0..3 {
                            sums[k] += ink[k];
                        }
                        a += 1;
                    }
                }
            }
            bytes.extend(
                sums.iter()
                    .rev()
                    .map(|v| (v / a.max(1) as f32).round() as u8),
            );
            bytes.push((a * 255 / 64) as u8);
        }
    }
    // DWORD-aligned AND mask for a 32-bit alpha icon.
    bytes.resize(bytes.len() + 4 * n.div_ceil(32) * n, 0);
    bytes
}
fn main() -> io::Result<()> {
    let sizes = [16usize, 20, 24, 32, 48, 64, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut data = Vec::new();
    for n in sizes {
        let pixels = dib(n);
        let offset = (6 + 16 * sizes.len() + data.len()) as u32;
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((pixels.len() as u32).to_le_bytes());
        ico.extend(offset.to_le_bytes());
        data.extend(pixels);
    }
    ico.extend(data);
    fs::write("assets/kubost.ico", ico)
}

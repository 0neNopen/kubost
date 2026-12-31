use windows::{
    core::w,
    Win32::{
        System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD},
        UI::WindowsAndMessaging::{CreateIconFromResourceEx, HICON, LR_DEFAULTCOLOR},
    },
};
const SMALL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/16.dib"));
const LARGE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/32.dib"));
/// Distance to the projected edges. Reflect the mark about its centerline
/// to keep both halves balanced at small tray sizes.
pub fn wire_distance(x: f32, y: f32, r: f32) -> f32 {
    let x = x.abs();
    let h = r * 19. / 33.;
    let line = |ax: f32, ay: f32, bx: f32, by: f32| {
        let dx = bx - ax;
        let dy = by - ay;
        let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
        (x - ax - dx * t).hypot(y - ay - dy * t)
    };
    line(0., -2. * h, r, -h)
        .min(line(r, -h, r, h))
        .min(line(r, h, 0., 2. * h))
        .min(line(0., 0., r, -h))
        .min(line(0., 0., 0., 2. * h))
}

/// Inverse projection of Kubo's resting face-local capsule. Only the tray
/// makes the cutout a little wider for legibility on a 16-pixel grid.
pub fn in_visor(x: f32, y: f32, r: f32, half_width: f32) -> bool {
    let u = x.abs() / r;
    let v = (y / r + u * 19. / 33.) * 33. / 38.;
    (u - 0.5).hypot(((v - 0.47).abs() - 0.089).max(0.)) <= half_width
}

/// A solid monochrome cube with negative space for the crown seam,
/// central ridge and two visors. The DIB is a bottom-up 32-bit alpha icon.
pub fn tray_bitmap_at(light: bool, size: usize) -> Vec<u8> {
    let n = size.clamp(16, 64);
    let mut bytes = Vec::with_capacity(40 + n * n * 4);
    for value in [40, n as u32, 2 * n as u32, 0x00200001, 0, 0, 0, 0, 0, 0] {
        bytes.extend(value.to_le_bytes());
    }
    let color = if light { 22 } else { 246 };
    let radius = n as f32 * 0.397;
    let seam = (n as f32 * 0.029).max(0.53);
    for row in (0..n).rev() {
        for col in 0..n {
            let mut coverage = 0;
            for dy in 0..8 {
                for dx in 0..8 {
                    let sample =
                        |i: usize, t: usize| i as f32 + (t as f32 + 0.5) / 8. - n as f32 * 0.5;
                    let x = sample(col, dx).abs();
                    let y = sample(row, dy);
                    let ridge = y + x * 19. / 33.;
                    if x <= radius
                        && y.abs() <= (2. * radius - x) * 19. / 33.
                        && ridge.abs() > seam
                        && (ridge < 0. || x > seam * 0.86)
                        && !in_visor(x, y, radius, if n <= 20 { 0.16 } else { 0.135 })
                    {
                        coverage += 1;
                    }
                }
            }
            bytes.extend([color, color, color, (coverage * 255 / 64) as u8]);
        }
    }
    bytes.resize(bytes.len() + 4 * n.div_ceil(32) * n, 0);
    bytes
}
fn make(bytes: &[u8], size: i32) -> Option<HICON> {
    unsafe { CreateIconFromResourceEx(bytes, true, 0x30000, size, size, LR_DEFAULTCOLOR).ok() }
}
pub fn brand(size: u32) -> Option<HICON> {
    if ![16, 32].contains(&size) {
        return None;
    }
    make(if size == 16 { SMALL } else { LARGE }, size as i32)
}
pub fn create_notch_icon() -> Option<HICON> {
    let mut light = 0u32;
    let mut len = 4;
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut light as *mut u32).cast()),
            Some(&mut len),
        );
    }
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64);
    make(&tray_bitmap_at(light != 0, size as usize), size)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seven_native_icon_sizes() {
        for size in [16, 20, 24, 32, 48, 64, 256] {
            let file = include_bytes!("../../assets/kubost.ico");
            let row = file[6..]
                .as_chunks::<16>()
                .0
                .iter()
                .take(7)
                .find(|r| r[0] as i32 == size % 256)
                .unwrap();
            let len = u32::from_le_bytes(row[8..12].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(row[12..16].try_into().unwrap()) as usize;
            let dib = &file[offset..offset + len];
            assert_eq!(i32::from_le_bytes(dib[4..8].try_into().unwrap()), size);
            let i = make(dib, size).unwrap();
            unsafe {
                windows::Win32::UI::WindowsAndMessaging::DestroyIcon(i).unwrap();
            }
        }
    }
    #[test]
    fn brand_visors_contrast_with_the_walls_in_both_embedded_dibs() {
        for (dib, n) in [(SMALL, 16_usize), (LARGE, 32)] {
            let at = |x: usize, y: usize| dib[40 + 4 * ((n - 1 - y) * n + x) + 2];
            let row = n * 36 / 64;
            for x in [n * 3 / 8 - 1, n * 5 / 8] {
                let inside = at(x, row).max(at(if x < n / 2 { x + 1 } else { x - 1 }, row));
                let wall = at(x, row + n / 8 - 1);
                assert!(
                    inside > wall + 40,
                    "size {n} at {x}, visor {inside}, wall {wall}"
                );
            }
        }
    }
    #[test]
    fn adaptive_kubo_glyph_has_crisp_paired_cutouts_at_native_sizes() {
        for n in [16, 20, 24, 32, 48, 64] {
            for light in [true, false] {
                let bytes = tray_bitmap_at(light, n);
                let icon = make(&bytes, n as i32).unwrap();
                unsafe {
                    windows::Win32::UI::WindowsAndMessaging::DestroyIcon(icon).unwrap();
                }
                let pixels = bytes[40..40 + 4 * n * n].as_chunks::<4>().0;
                let at = |x: usize, y: usize| pixels[(n - y - 1) * n + x];
                assert!(pixels.iter().any(|p| p[3] > 0 && p[3] < 255));
                for (i, p) in pixels.iter().enumerate() {
                    assert_eq!(p[3], pixels[i / n * n + n - 1 - i % n][3]);
                    assert_eq!(p[0], p[2]);
                }
                let visor = at(n * 3 / 10, n * 6 / 10);
                let wall = at(n * 3 / 10, n * 3 / 4);
                assert!(visor[3] < 95 && wall[3] > 195, "{n}: {visor:?} {wall:?}");
                assert_eq!(wall[0] < 50, light);
                assert_eq!(at(0, 0)[3], 0);
            }
        }
    }
}

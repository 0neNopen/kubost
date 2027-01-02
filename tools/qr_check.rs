//! Independent verifier for pristine symbols. No encoder functions or tables.
pub const LAN: &str = "http://192.0.2.12:48211/t/00112233445566778899aabbccddeeff";
pub const HTTPS:&str="https://distant-harbor-paper-lantern-sapphire-sea-velvet-winter.trycloudflare.com/t/0123456789abcdef0123456789abcdef";

fn product(a: u8, b: u8) -> u8 {
    let mut poly = 0u16;
    for i in 0..8 {
        if a & (1 << i) != 0 {
            poly ^= (b as u16) << i;
        }
    }
    for i in (8..=14).rev() {
        if poly & (1 << i) != 0 {
            poly ^= 0x11d << (i - 8)
        }
    }
    poly as u8
}
pub fn decode(n: usize, dark: impl Fn(usize, usize) -> bool) -> Vec<u8> {
    let (lengths, ecc): (&[usize], usize) = match n {
        25 => (&[28], 16),
        29 => (&[44], 26),
        33 => (&[32, 32], 18),
        37 => (&[43, 43], 24),
        41 => (&[27; 4], 16),
        45 => (&[31; 4], 18),
        49 => (&[38, 38, 39, 39], 22),
        _ => panic!("unexpected size"),
    };
    let mut reserved = vec![false; n * n];
    let mut mark = |x: usize, y: usize| reserved[y * n + x] = true;
    for (x0, y0, w, h) in [(0, 0, 9, 9), (n - 8, 0, 8, 9), (0, n - 8, 9, 8)] {
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                mark(x, y);
            }
        }
    }
    for (cx, cy) in [(3, 3), (n - 4, 3), (3, n - 4)] {
        for j in 0..7 {
            for i in 0..7 {
                assert_eq!(
                    dark(cx - 3 + i, cy - 3 + j),
                    i == 0
                        || j == 0
                        || i == 6
                        || j == 6
                        || ((2..=4).contains(&i) && (2..=4).contains(&j))
                );
            }
        }
    }
    let mut align = vec![(n - 7, n - 7)];
    if n > 41 {
        let m = if n == 45 { 22 } else { 24 };
        align.extend([(6, m), (m, 6), (m, m), (m, n - 7), (n - 7, m)]);
        let version_bits = if n == 45 { 0x07c94 } else { 0x085bc };
        for j in 0..6 {
            for i in 0..3 {
                let x = n - 11 + i;
                for (a, b) in [(x, j), (j, x)] {
                    assert_eq!(dark(a, b), version_bits & (1 << (3 * j + i)) != 0);
                    mark(a, b);
                }
            }
        }
    }
    for (cx, cy) in align {
        for y in cy - 2..=cy + 2 {
            for x in cx - 2..=cx + 2 {
                mark(x, y);
                assert_eq!(
                    dark(x, y),
                    x == cx - 2
                        || x == cx + 2
                        || y == cy - 2
                        || y == cy + 2
                        || (x == cx && y == cy)
                );
            }
        }
    }
    for i in 8..n - 8 {
        mark(i, 6);
        mark(6, i);
        if n <= 41 || i.abs_diff(n / 2) > 2 {
            assert_eq!(dark(i, 6), i % 2 == 0);
            assert_eq!(dark(6, i), i % 2 == 0);
        }
    }
    assert!(dark(8, n - 8));
    let mut fmt = 0;
    for i in 0..15 {
        let bit = if i < 8 {
            dark(n - 1 - i, 8)
        } else {
            dark(8, n - 15 + i)
        };
        let coord = [0, 1, 2, 3, 4, 5, 7, 8];
        assert_eq!(
            bit,
            if i < 8 {
                dark(8, coord[i])
            } else {
                dark(coord[14 - i], 8)
            }
        );
        fmt |= usize::from(bit) << i;
    }
    let mask = [
        0x5412, 0x5125, 0x5e7c, 0x5b4b, 0x45f9, 0x40ce, 0x4f97, 0x4aa0,
    ]
    .iter()
    .position(|&m| fmt == m)
    .unwrap();
    let mut bits = Vec::new();
    for pair in 0..n / 2 {
        let edge = n - 1 - pair * 2;
        let col = if edge <= 6 { edge - 1 } else { edge };
        for step in 0..n {
            let y = if pair % 2 == 0 { n - step - 1 } else { step };
            for x in [col, col - 1] {
                if reserved[y * n + x] {
                    continue;
                }
                let p = x * y;
                let flip = [
                    (x + y) % 2 == 0,
                    y % 2 == 0,
                    x % 3 == 0,
                    (x + y) % 3 == 0,
                    (y / 2 + x / 3) % 2 == 0,
                    p % 6 == 0,
                    p % 2 == p % 3 % 2,
                    (x + y) % 2 == p % 3 % 2,
                ][mask];
                bits.push(dark(x, y) ^ flip);
            }
        }
    }
    let (groups, rem) = bits.as_chunks::<8>();
    assert!(rem.iter().all(|b| !*b));
    let mut bytes = groups
        .iter()
        .map(|g| g.iter().fold(0u8, |a, &b| (a << 1) | u8::from(b)));
    let mut blocks = vec![Vec::new(); lengths.len()];
    for j in 0..*lengths.last().unwrap() {
        for (b, &len) in blocks.iter_mut().zip(lengths) {
            if j < len {
                b.push(bytes.next().unwrap())
            }
        }
    }
    let data: Vec<_> = blocks.iter().flatten().copied().collect();
    for _ in 0..ecc {
        for b in &mut blocks {
            b.push(bytes.next().unwrap());
        }
    }
    assert!(bytes.next().is_none());
    for b in blocks {
        let mut root = 1;
        for _ in 0..ecc {
            assert_eq!(
                b.iter().fold(0, |v, x| product(v, root) ^ x),
                0,
                "nonzero RS syndrome"
            );
            root = product(2, root);
        }
    }
    assert_eq!(data[0] >> 4, 4);
    let len = ((data[0] & 15) << 4 | (data[1] >> 4)) as usize;
    data[1..len + 2]
        .windows(2)
        .map(|p| p[0] << 4 | p[1] >> 4)
        .collect()
}

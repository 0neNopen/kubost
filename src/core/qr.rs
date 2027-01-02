//! QR Model 2, byte mode, level M, versions 2 through 8.
#[derive(Clone, Debug, PartialEq)]
pub struct Qr {
    pub size: usize,
    modules: Vec<bool>,
}
pub const QUIET: usize = 4;
// Total data codewords, number of RS blocks and check bytes per block.
const BLOCKS: [(usize, usize, usize); 7] = [
    (28, 1, 16),
    (44, 1, 26),
    (64, 2, 18),
    (86, 2, 24),
    (108, 4, 16),
    (124, 4, 18),
    (154, 4, 22),
];
fn mul(mut x: u8, mut y: u8) -> u8 {
    let mut v = 0;
    while y != 0 {
        if y & 1 != 0 {
            v ^= x
        }
        y >>= 1;
        x = if x >= 128 { (x << 1) ^ 0x1d } else { x << 1 };
    }
    v
}
fn parity(data: &[u8], n: usize) -> Vec<u8> {
    let mut generator = vec![1u8];
    let mut root = 1;
    for _ in 0..n {
        generator.push(0);
        for j in (1..generator.len()).rev() {
            generator[j] ^= mul(generator[j - 1], root)
        }
        root = mul(root, 2);
    }
    let mut result = vec![0; n];
    for &byte in data {
        let factor = byte ^ result[0];
        result.rotate_left(1);
        result[n - 1] = 0;
        for (out, &c) in result.iter_mut().zip(&generator[1..]) {
            *out ^= mul(factor, c)
        }
    }
    result
}
fn codewords(bytes: &[u8], (capacity, blocks, ecc): (usize, usize, usize)) -> Vec<u8> {
    let mut data = vec![0x40 | (bytes.len() >> 4) as u8];
    let mut prev = bytes.len() as u8;
    for &b in bytes {
        data.push((prev << 4) | (b >> 4));
        prev = b;
    }
    data.push(prev << 4);
    for i in data.len()..capacity {
        data.push(if (i - bytes.len()).is_multiple_of(2) {
            0xec
        } else {
            0x11
        })
    }
    // The two longer blocks in version 8 contribute an extra column.
    let mut groups = Vec::with_capacity(blocks);
    let mut rest = data.as_slice();
    for i in 0..blocks {
        let len = capacity / blocks + usize::from(i >= blocks - capacity % blocks);
        let (chunk, tail) = rest.split_at(len);
        groups.push(chunk);
        rest = tail;
    }
    let checks: Vec<_> = groups.iter().map(|b| parity(b, ecc)).collect();
    let mut stream = Vec::with_capacity(capacity + blocks * ecc);
    for j in 0..capacity.div_ceil(blocks) {
        stream.extend(groups.iter().filter_map(|b| b.get(j).copied()));
    }
    for j in 0..ecc {
        for b in &checks {
            stream.push(b[j]);
        }
    }
    stream
}
fn mask(m: usize, x: usize, y: usize) -> bool {
    let prod = x * y;
    (match m {
        0 => (x + y) % 2,
        1 => y % 2,
        2 => x % 3,
        3 => (x + y) % 3,
        4 => (x / 3 + y / 2) % 2,
        5 => prod % 2 + prod % 3,
        6 => (prod % 2 + prod % 3) % 2,
        _ => ((x + y) % 2 + prod % 3) % 2,
    }) == 0
}
impl Qr {
    pub fn encode(bytes: &[u8]) -> Option<Self> {
        let v = BLOCKS
            .iter()
            .position(|&(capacity, _, _)| bytes.len() <= capacity - 2)?;
        let words = codewords(bytes, BLOCKS[v]);
        let n = 25 + 4 * v;
        let mut fields = vec![None; n * n];
        let mut put = |x: usize, y: usize, b| fields[y * n + x] = Some(b);
        for i in 0..n {
            put(6, i, i % 2 == 0);
            put(i, 6, i % 2 == 0)
        }
        for (x, y) in [(3, 3), (n - 4, 3), (3, n - 4)] {
            for j in y.saturating_sub(4)..=(y + 4).min(n - 1) {
                for i in x.saturating_sub(4)..=(x + 4).min(n - 1) {
                    put(i, j, !matches!(x.abs_diff(i).max(y.abs_diff(j)), 2 | 4));
                }
            }
        }
        let version = v + 2;
        let centers = if version < 7 {
            vec![6, n - 7]
        } else {
            vec![6, n / 2, n - 7]
        };
        for &cy in &centers {
            for &cx in &centers {
                if (cy == 6 && (cx == 6 || cx == n - 7)) || (cx == 6 && cy == n - 7) {
                    continue;
                }
                for y in cy - 2..=cy + 2 {
                    for x in cx - 2..=cx + 2 {
                        put(x, y, cx.abs_diff(x).max(cy.abs_diff(y)) != 1)
                    }
                }
            }
        }
        if version >= 7 {
            let mut rem = version;
            for _ in 0..12 {
                rem = (rem << 1) ^ if rem & 0x800 != 0 { 0x1f25 } else { 0 };
            }
            let bits = version << 12 | rem;
            for i in 0..18 {
                let (a, b) = (n - 11 + i % 3, i / 3);
                put(a, b, bits & (1 << i) != 0);
                put(b, a, bits & (1 << i) != 0);
            }
        }
        put(8, n - 8, true);
        (0..8)
            .map(|m| {
                let mut cells = fields.clone();
                let mut rem = m;
                for _ in 0..10 {
                    rem = (rem << 1) ^ if rem & 512 != 0 { 0x537 } else { 0 };
                }
                let bits = ((m << 10) | rem) ^ 0x5412;
                for i in 0..15 {
                    let b = Some(bits & (1 << i) != 0);
                    let (x, y) = match i {
                        0..=5 => (8, i),
                        6 => (8, 7),
                        7 => (8, 8),
                        8 => (7, 8),
                        _ => (14 - i, 8),
                    };
                    cells[y * n + x] = b;
                    let (x, y) = if i < 8 {
                        (n - 1 - i, 8)
                    } else {
                        (8, n - 15 + i)
                    };
                    cells[y * n + x] = b;
                }
                let mut right = n - 1;
                let mut up = true;
                let mut bit = 0;
                while right > 0 {
                    if right == 6 {
                        right -= 1
                    }
                    for row in 0..n {
                        let y = if up { n - 1 - row } else { row };
                        for x in [right, right - 1] {
                            let slot = &mut cells[y * n + x];
                            if slot.is_none() {
                                let data = words
                                    .get(bit / 8)
                                    .is_some_and(|b| b & (128 >> (bit % 8)) != 0);
                                *slot = Some(data ^ mask(m, x, y));
                                bit += 1;
                            }
                        }
                    }
                    up = !up;
                    if right < 2 {
                        break;
                    }
                    right -= 2;
                }
                debug_assert_eq!(bit, words.len() * 8 + if version < 7 { 7 } else { 0 });
                Self {
                    size: n,
                    modules: cells.into_iter().map(Option::unwrap).collect(),
                }
            })
            .min_by_key(Self::penalty)
    }
    pub fn dark(&self, x: usize, y: usize) -> bool {
        x < self.size && y < self.size && self.modules[y * self.size + x]
    }
    pub fn with_margin(&self, x: usize, y: usize) -> bool {
        x >= QUIET && y >= QUIET && self.dark(x - QUIET, y - QUIET)
    }
    fn penalty(&self) -> usize {
        let n = self.size;
        let mut cost = 0;
        for row in 0..n {
            for vertical in [true, false] {
                let mut last = false;
                let mut run = 0;
                let mut history = 0;
                for i in 0..n {
                    let b = if vertical {
                        self.dark(row, i)
                    } else {
                        self.dark(i, row)
                    };
                    if b == last {
                        run += 1
                    } else {
                        last = b;
                        run = 1
                    }
                    cost += match run {
                        5 => 3,
                        6.. => 1,
                        _ => 0,
                    };
                    history = (history << 1 | usize::from(b)) & 2047;
                    if i >= 10 && matches!(history, 0b10111010000 | 0b00001011101) {
                        cost += 40
                    }
                }
            }
            if row > 0 {
                for x in 1..n {
                    let b = self.dark(x, row);
                    if self.dark(x - 1, row) == b
                        && self.dark(x, row - 1) == b
                        && self.dark(x - 1, row - 1) == b
                    {
                        cost += 3
                    }
                }
            }
        }
        let dark = self.modules.iter().filter(|b| **b).count();
        cost + (dark * 20).abs_diff(n * n * 10) / (n * n) * 10
    }
}
#[cfg(test)]
#[path = "../../tools/qr_check.rs"]
mod qr_check;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_finders_and_quiet_zones() {
        for (len, n) in [
            (0, 25),
            (26, 25),
            (27, 29),
            (42, 29),
            (43, 33),
            (62, 33),
            (63, 37),
            (84, 37),
            (85, 41),
            (106, 41),
            (107, 45),
            (122, 45),
            (123, 49),
            (152, 49),
        ] {
            let data: Vec<_> = (0..len).map(|v| (v * 193 + 58) as u8).collect();
            let q = Qr::encode(&data).unwrap();
            assert_eq!(q.size, n);
            assert_eq!(qr_check::decode(n, |x, y| q.dark(x, y)), data);
            assert_eq!(Some(q.clone()), Qr::encode(&data));
            for (x, y) in [(0, 0), (n - 7, 0), (0, n - 7)] {
                for i in 0..7 {
                    for j in 0..7 {
                        assert_eq!(q.dark(x + i, y + j), i.abs_diff(3).max(j.abs_diff(3)) != 2)
                    }
                }
            }
            for i in 0..n + 8 {
                for j in 0..4 {
                    assert!(
                        !q.with_margin(i, j)
                            && !q.with_margin(j, i)
                            && !q.with_margin(i, n + 4 + j)
                            && !q.with_margin(n + 4 + j, i)
                    )
                }
            }
        }
        assert!(Qr::encode(&[0; 153]).is_none());
    }
    #[test]
    fn independently_decode_both_origins() {
        for url in [qr_check::LAN, qr_check::HTTPS] {
            let q = Qr::encode(url.as_bytes()).unwrap();
            assert_eq!(
                qr_check::decode(q.size, |x, y| q.dark(x, y)),
                url.as_bytes()
            );
        }
    }
}

//! Seeded randomness for rolls: FNV-1a 64 of a seed string, expanded by SplitMix64 into a
//! xoshiro256** state. The same seed string rolls the same values on every platform, which the
//! Swift engine (system randomness) never promised; draws follow Swift's own algorithms
//! (`Double.random(in:)`, `Bool.random()`, `randomElement()`) so only the bit source differs.

/// FNV-1a 64-bit offset basis.
pub const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV-1a 64-bit prime.
pub const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// FNV-1a 64 over bytes (the hash `MetalSource.seedFloats` uses).
#[inline]
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h = FNV_OFFSET;
    for &b in bytes {
        h = (h ^ u64::from(b)).wrapping_mul(FNV_PRIME);
    }
    h
}

/// One SplitMix64 step.
#[inline]
pub fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// xoshiro256** seeded through SplitMix64.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rng {
    s: [u64; 4],
}

impl Rng {
    /// From a seed string (FNV-1a 64 of its UTF-8).
    pub fn from_seed_str(seed: &str) -> Self {
        Self::from_u64(fnv1a64(seed.as_bytes()))
    }

    pub fn from_u64(seed: u64) -> Self {
        let mut sm = seed;
        let mut s = [
            splitmix64(&mut sm),
            splitmix64(&mut sm),
            splitmix64(&mut sm),
            splitmix64(&mut sm),
        ];
        if s == [0; 4] {
            // xoshiro's one forbidden state; SplitMix64 can't produce it, but stay total.
            s[0] = 1;
        }
        Self { s }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let s = &mut self.s;
        let result = s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= t;
        s[3] = s[3].rotate_left(45);
        result
    }

    /// Uniform in `0..n` without bias (Lemire's multiply-high with rejection, as Swift's
    /// `next(upperBound:)`). 0 when `n` is 0.
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            return 0;
        }
        let mut m = u128::from(self.next_u64()) * u128::from(n);
        let mut low = m as u64;
        if low < n {
            let threshold = n.wrapping_neg() % n;
            while low < threshold {
                m = u128::from(self.next_u64()) * u128::from(n);
                low = m as u64;
            }
        }
        (m >> 64) as u64
    }

    /// Uniform in `[0, 1)` with 53 random bits.
    #[inline]
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// `Double.random(in: lo...hi)`: a closed range, both ends reachable. `lo ≤ hi`, finite span.
    pub fn closed(&mut self, lo: f64, hi: f64) -> f64 {
        const MAX_SIGNIFICAND: u64 = 1 << 53;
        let delta = hi - lo;
        let rand = self.below(MAX_SIGNIFICAND + 1);
        if rand == MAX_SIGNIFICAND {
            return hi;
        }
        let unit = rand as f64 * (f64::EPSILON / 2.0);
        delta * unit + lo
    }

    /// `Bool.random()`: `(next() >> 17) & 1 == 0`.
    #[inline]
    pub fn boolean(&mut self) -> bool {
        (self.next_u64() >> 17) & 1 == 0
    }

    /// `randomElement()`: an index in `0..len`, or `None` for an empty collection.
    #[inline]
    pub fn index(&mut self, len: usize) -> Option<usize> {
        (len > 0).then(|| self.below(len as u64) as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv_matches_metal_source() {
        // MetalSourceTests.seedHashIsStable: FNV-1a 64 of "" is the offset basis.
        assert_eq!(fnv1a64(b""), FNV_OFFSET);
        let h = fnv1a64(b"a1");
        assert_eq!([h & 0xffff, (h >> 16) & 0xffff, (h >> 32) & 0xffff, (h >> 48) & 0xffff], [17703, 46405, 4871, 2204]);
    }

    #[test]
    fn deterministic_and_bounded() {
        let mut a = Rng::from_seed_str("roll-1");
        let mut b = Rng::from_seed_str("roll-1");
        for _ in 0..1000 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        let mut r = Rng::from_seed_str("x");
        for _ in 0..1000 {
            assert!(r.below(7) < 7);
            let u = r.unit();
            assert!((0.0..1.0).contains(&u));
            let c = r.closed(-2.0, 3.0);
            assert!((-2.0..=3.0).contains(&c));
        }
        assert_eq!(r.index(0), None);
    }
}

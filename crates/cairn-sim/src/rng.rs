//! Zero-dependency deterministic PRNG (`SplitMix64` seeder + `xorshift64*` stream)
//! with canonical reproduction seed tokens.

const SPLITMIX_GAMMA: u64 = 0x9e37_79b9_7f4a_7c15;
const SPLITMIX_MUL_A: u64 = 0xbf58_476d_1ce4_e5b9;
const SPLITMIX_MUL_B: u64 = 0x94d0_49bb_1331_11eb;
const XORSHIFT_STAR_MUL: u64 = 0x2545_f491_4f6c_dd1d;
const FALLBACK_NONZERO_STATE: u64 = 0xa076_1d64_78bd_642f;

/// Deterministic PRNG carrying its canonical root seed for exact replay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimRng {
    seed: u64,
    state: u64,
}

impl SimRng {
    /// Creates a new deterministic PRNG from a 64-bit seed.
    #[must_use]
    pub fn from_seed(seed: u64) -> Self {
        let mixed = splitmix64(seed);
        let state = if mixed == 0 {
            FALLBACK_NONZERO_STATE
        } else {
            mixed
        };
        Self { seed, state }
    }

    /// Returns the original 64-bit seed.
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Returns the canonical reproduction token for diagnostics and bug reports.
    #[must_use]
    pub fn repro_token(&self) -> String {
        format!("cairn-sim-v1:seed={:016x}", self.seed)
    }

    /// Derives an independent deterministic child stream for a sub-component.
    #[must_use]
    pub fn fork(&self, stream_id: u64) -> Self {
        Self::from_seed(splitmix64(self.seed ^ splitmix64(stream_id)))
    }

    /// Generates the next pseudo-random `u64` via `xorshift64*`.
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(XORSHIFT_STAR_MUL)
    }

    /// Generates a deterministic `usize` in `[0, bound)`. Returns `0` when `bound == 0`.
    pub fn next_usize(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        let Ok(bound_u64) = u64::try_from(bound) else {
            return 0;
        };
        let value = self.next_u64() % bound_u64;
        usize::try_from(value).unwrap_or(0)
    }

    /// Generates a deterministic `usize` in `[min, max_inclusive]`.
    pub fn range_inclusive(&mut self, min: usize, max_inclusive: usize) -> usize {
        if max_inclusive <= min {
            return min;
        }
        min.saturating_add(self.next_usize(max_inclusive.saturating_sub(min).saturating_add(1)))
    }

    /// Returns `true` with probability `numerator / denominator`.
    pub fn chance(&mut self, numerator: u64, denominator: u64) -> bool {
        if denominator == 0 || numerator == 0 {
            return false;
        }
        if numerator >= denominator {
            return true;
        }
        (self.next_u64() % denominator) < numerator
    }

    /// Fills `buf` with deterministic pseudo-random bytes.
    pub fn fill_bytes(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let word = self.next_u64().to_le_bytes();
            for (dst, src) in chunk.iter_mut().zip(word.iter()) {
                *dst = *src;
            }
        }
    }

    /// Returns a deterministic 32-byte array suitable for Ed25519 key seeds or digests.
    pub fn next_bytes32(&mut self) -> [u8; 32] {
        let mut out = [0_u8; 32];
        self.fill_bytes(&mut out);
        out
    }

    /// Generates a canonical lowercase 64-hex BLAKE3 digest bound to `domain`.
    pub fn next_blake3_hex(&mut self, domain: &str) -> String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(domain.as_bytes());
        hasher.update(&self.next_u64().to_le_bytes());
        hasher.update(&self.next_u64().to_le_bytes());
        hasher.finalize().to_hex().to_string()
    }

    /// Deterministically shuffles a slice in place (Fisher-Yates).
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        let len = items.len();
        if len <= 1 {
            return;
        }
        for rev_index in 0..(len - 1) {
            let i = len - 1 - rev_index;
            let j = self.next_usize(i + 1);
            items.swap(i, j);
        }
    }

    /// Flips a single lowercase hex nibble in a 64-hex digest, guaranteeing a distinct hex string.
    #[must_use]
    pub fn flip_hex_nibble(&mut self, digest: &str) -> String {
        if digest.is_empty() {
            return String::from("0");
        }
        let mut bytes = digest.as_bytes().to_vec();
        let pos = self.next_usize(bytes.len());
        if let Some(slot) = bytes.get_mut(pos) {
            *slot = next_distinct_hex_nibble(*slot, self.next_u64());
        }
        String::from_utf8(bytes).unwrap_or_else(|_| String::from("0"))
    }
}

#[must_use]
fn splitmix64(x: u64) -> u64 {
    let mut z = x.wrapping_add(SPLITMIX_GAMMA);
    z = (z ^ (z >> 30)).wrapping_mul(SPLITMIX_MUL_A);
    z = (z ^ (z >> 27)).wrapping_mul(SPLITMIX_MUL_B);
    z ^ (z >> 31)
}

#[must_use]
fn next_distinct_hex_nibble(current: u8, entropy: u64) -> u8 {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let start = usize::try_from(entropy % 16).unwrap_or(0);
    for offset in 0..16 {
        let candidate = HEX[(start + offset) % 16];
        if candidate != current {
            return candidate;
        }
    }
    if current == b'0' {
        b'1'
    } else {
        b'0'
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sim_rng_is_deterministic_and_produces_distinct_flips() {
        let mut a = SimRng::from_seed(0x0123_4567_89ab_cdef);
        let mut b = SimRng::from_seed(0x0123_4567_89ab_cdef);
        assert_eq!(a.repro_token(), "cairn-sim-v1:seed=0123456789abcdef");
        assert_eq!(a.seed(), b.seed());
        for _ in 0..32 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        let hex_a = a.next_blake3_hex("rng-test");
        let hex_b = b.next_blake3_hex("rng-test");
        assert_eq!(hex_a, hex_b);
        assert_eq!(hex_a.len(), 64);
        let flipped = a.flip_hex_nibble(&hex_a);
        assert_ne!(flipped, hex_a);
        assert_eq!(flipped.len(), 64);
        assert_ne!(a.fork(1).next_u64(), a.fork(2).next_u64());
    }
}

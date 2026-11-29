//! The random numbers of the Undertow engine: a 32-bit Mersenne Twister with the uniform
//! distributions computed the way GNU libstdc++ computes them, so a stream that scrambles
//! phases makes the same numbers as the C++ it is ported from.

/// The 32-bit Mersenne Twister (`std::mt19937`).
pub(crate) struct Twister {
    state: [u32; 624],
    index: usize,
}

impl Twister {
    pub(crate) fn new(seed: u32) -> Self {
        let mut state = [0u32; 624];
        state[0] = seed;
        for i in 1..624 {
            let prev = state[i - 1];
            state[i] = 1_812_433_253u32
                .wrapping_mul(prev ^ (prev >> 30))
                .wrapping_add(i as u32);
        }
        Twister { state, index: 624 }
    }

    pub(crate) fn next_u32(&mut self) -> u32 {
        if self.index >= 624 {
            self.twist();
        }
        let mut y = self.state[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    fn twist(&mut self) {
        for i in 0..624 {
            let y = (self.state[i] & 0x8000_0000) | (self.state[(i + 1) % 624] & 0x7fff_ffff);
            let mut next = self.state[(i + 397) % 624] ^ (y >> 1);
            if y & 1 != 0 {
                next ^= 0x9908_b0df;
            }
            self.state[i] = next;
        }
        self.index = 0;
    }

    /// `std::uniform_real_distribution<float>(a, b)`: one draw scaled to [0, 1) in `f32`.
    pub(crate) fn uniform_f32(&mut self, a: f32, b: f32) -> f32 {
        let sum = self.next_u32() as f32;
        let mut unit = sum / 4_294_967_296.0f32;
        if unit >= 1.0 {
            unit = f32::from_bits(1.0f32.to_bits() - 1);
        }
        unit * (b - a) + a
    }

    /// `std::uniform_int_distribution<size_t>(0, n - 1)` for `n` up to 2^32: Lemire's
    /// multiply-and-shift with rejection, as libstdc++ does for a 32-bit generator.
    pub(crate) fn below(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let mut product = u64::from(self.next_u32()) * u64::from(n);
        let mut low = product as u32;
        if low < n {
            let threshold = n.wrapping_neg() % n;
            while low < threshold {
                product = u64::from(self.next_u32()) * u64::from(n);
                low = product as u32;
            }
        }
        (product >> 32) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_reference_mersenne_twister() {
        // The 10000th number of a default-seeded mt19937 is 4123659995 (C++ standard).
        let mut t = Twister::new(5489);
        let mut last = 0;
        for _ in 0..10_000 {
            last = t.next_u32();
        }
        assert_eq!(last, 4_123_659_995);
    }

    #[test]
    fn draws_stay_in_range() {
        let mut t = Twister::new(0);
        for _ in 0..1000 {
            let x = t.uniform_f32(-3.0, 3.0);
            assert!((-3.0..3.0).contains(&x));
            assert!(t.below(7) < 7);
        }
        assert_eq!(t.below(1), 0);
    }
}

use super::kernels::butterflies;

/// A radix-2 fast Fourier transform of one size, with its tables worked out once.
#[derive(Clone, Debug)]
pub struct Fft {
    n: usize,
    /// The twiddle factors stage by stage, each stage's in a row, so that the inner loop reads
    /// them in order: the stage that joins halves of `h` points starts at `h - 1`.
    cos: Vec<f32>,
    sin: Vec<f32>,
    rev: Vec<usize>,
}

impl Fft {
    /// A transform of `n` points; `n` is rounded up to a power of two (at least 2).
    pub fn new(n: usize) -> Self {
        let n = n.max(2).next_power_of_two();
        let bits = n.trailing_zeros();
        let rev = (0..n)
            .map(|i| i.reverse_bits() >> (usize::BITS - bits))
            .collect();
        let angle = |k: usize| std::f64::consts::TAU * k as f64 / n as f64;
        let stages = std::iter::successors(Some(1), |&h| (h < n / 2).then_some(h * 2));
        let turns: Vec<usize> = stages
            .flat_map(|half| (0..half).map(move |k| k * (n / (2 * half))))
            .collect();
        Self {
            n,
            cos: turns.iter().map(|&k| angle(k).cos() as f32).collect(),
            sin: turns.iter().map(|&k| angle(k).sin() as f32).collect(),
            rev,
        }
    }

    pub fn len(&self) -> usize {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    /// Transforms `re` + i·`im` in place (both exactly [`Fft::len`] long). The inverse
    /// (`inverse = true`) is not divided by the length.
    pub fn process(&self, re: &mut [f32], im: &mut [f32], inverse: bool) {
        let n = self.n;
        if re.len() != n || im.len() != n {
            return;
        }
        for (i, &j) in self.rev.iter().enumerate().take(n) {
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let sign = if inverse { 1.0 } else { -1.0 };
        let mut half = 1;
        while half < n {
            let w_re = &self.cos[half - 1..2 * half - 1];
            let w_im = &self.sin[half - 1..2 * half - 1];
            for (re, im) in re.chunks_mut(2 * half).zip(im.chunks_mut(2 * half)) {
                let (a_re, b_re) = re.split_at_mut(half);
                let (a_im, b_im) = im.split_at_mut(half);
                butterflies(a_re, a_im, b_re, b_im, w_re, w_im, sign);
            }
            half *= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The textbook loop, one value at a time with the twiddles picked by stride: the kernels
    /// must give the same bits.
    fn plain(re: &mut [f32], im: &mut [f32], inverse: bool) {
        let n = re.len();
        let bits = n.trailing_zeros();
        for i in 0..n {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let sign = if inverse { 1.0 } else { -1.0 };
        let angle = |k: usize| std::f64::consts::TAU * k as f64 / n as f64;
        let mut len = 2;
        while len <= n {
            for start in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    let turn = angle(k * (n / len));
                    let (wr, wi) = (turn.cos() as f32, sign * turn.sin() as f32);
                    let (a, b) = (start + k, start + k + len / 2);
                    let xr = re[b] * wr - im[b] * wi;
                    let xi = re[b] * wi + im[b] * wr;
                    re[b] = re[a] - xr;
                    im[b] = im[a] - xi;
                    re[a] += xr;
                    im[a] += xi;
                }
            }
            len *= 2;
        }
    }

    fn signal(n: usize, step: f32) -> Vec<f32> {
        (0..n).map(|i| (i as f32 * step).sin() * 0.7).collect()
    }

    #[test]
    fn every_size_gives_the_bits_of_the_plain_loop() {
        for n in [2, 4, 8, 16, 64, 1024, 4096] {
            let fft = Fft::new(n);
            for inverse in [false, true] {
                let (mut re, mut im) = (signal(n, 0.37), signal(n, 1.91));
                let (mut plain_re, mut plain_im) = (re.clone(), im.clone());
                fft.process(&mut re, &mut im, inverse);
                plain(&mut plain_re, &mut plain_im, inverse);
                assert_eq!((re, im), (plain_re, plain_im), "{n} points");
            }
        }
    }

    #[test]
    fn it_inverts_and_finds_a_tone() {
        let fft = Fft::new(64);
        let mut re: Vec<f32> = (0..64)
            .map(|i| (std::f32::consts::TAU * 4.0 * i as f32 / 64.0).cos())
            .collect();
        let mut im = vec![0.0; 64];
        let original = re.clone();
        fft.process(&mut re, &mut im, false);
        assert!((re[4] - 32.0).abs() < 1e-3 && re[5].abs() < 1e-3);
        fft.process(&mut re, &mut im, true);
        assert!(re
            .iter()
            .zip(&original)
            .all(|(a, b)| (a / 64.0 - b).abs() < 1e-4));
    }
}

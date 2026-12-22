//! The inner loops that take most of the time in the convolution reverb, the FFT and the
//! oversampling filters, written so that the compiler can use the target's vector unit (SSE2 on x86-64, NEON on 64-bit ARM) on
//! stable Rust with no `unsafe`: every slice is cut to one length before the loop, so the loop
//! has no bounds check left. `cargo xtask dsp-bench` times them.
//!
//! Vectorising changes no result, because each output value is made by the same operations in
//! the same order as one value at a time. The one exception is [`dot`], which adds in another
//! order and can differ from a plain loop in the last bits.

/// The running sums [`dot`] keeps.
const DOT_LANES: usize = 8;

/// The sum of `a[i] * b[i]` over the shorter slice, added in eight running sums: a plain
/// sum has to add in index order, which the compiler may not change.
#[inline]
pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len());
    let (a_blocks, a_rest) = a[..n].as_chunks::<DOT_LANES>();
    let (b_blocks, b_rest) = b[..n].as_chunks::<DOT_LANES>();
    let mut sums = [0.0f32; DOT_LANES];
    for (x, y) in a_blocks.iter().zip(b_blocks) {
        for i in 0..DOT_LANES {
            sums[i] += x[i] * y[i];
        }
    }
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(x, y)| x * y).sum();
    sums.iter().sum::<f32>() + rest
}

/// `L` FIR filters over one history, side by side: `out[l] += taps[k][l] * history[k]` for
/// each `k` in order.
#[inline]
pub fn fir_lanes<const L: usize>(out: &mut [f32; L], taps: &[[f32; L]], history: &[f32]) {
    for (row, &x) in taps.iter().zip(history) {
        for (o, &tap) in out.iter_mut().zip(row) {
            *o += tap * x;
        }
    }
}

/// `acc += x * h` for complex numbers kept as separate real and imaginary parts. All the slices
/// are cut to the shortest.
#[inline]
pub fn complex_mac(
    acc_re: &mut [f32],
    acc_im: &mut [f32],
    x_re: &[f32],
    x_im: &[f32],
    h_re: &[f32],
    h_im: &[f32],
) {
    let n = acc_re
        .len()
        .min(acc_im.len())
        .min(x_re.len())
        .min(x_im.len())
        .min(h_re.len())
        .min(h_im.len());
    let (acc_re, acc_im) = (&mut acc_re[..n], &mut acc_im[..n]);
    let (x_re, x_im) = (&x_re[..n], &x_im[..n]);
    let (h_re, h_im) = (&h_re[..n], &h_im[..n]);
    for i in 0..n {
        acc_re[i] += x_re[i] * h_re[i] - x_im[i] * h_im[i];
        acc_im[i] += x_re[i] * h_im[i] + x_im[i] * h_re[i];
    }
}

/// One group of a radix-2 FFT stage: with `t = w * b`, `b = a - t` and `a = a + t`, where `w`
/// is `(w_re, sign * w_im)`. All the slices are cut to the shortest.
#[inline]
#[allow(clippy::too_many_arguments)] // Six equal slices and a sign: a struct would only hide it.
pub fn butterflies(
    a_re: &mut [f32],
    a_im: &mut [f32],
    b_re: &mut [f32],
    b_im: &mut [f32],
    w_re: &[f32],
    w_im: &[f32],
    sign: f32,
) {
    let n = a_re
        .len()
        .min(a_im.len())
        .min(b_re.len())
        .min(b_im.len())
        .min(w_re.len())
        .min(w_im.len());
    let (a_re, a_im) = (&mut a_re[..n], &mut a_im[..n]);
    let (b_re, b_im) = (&mut b_re[..n], &mut b_im[..n]);
    let (w_re, w_im) = (&w_re[..n], &w_im[..n]);
    for i in 0..n {
        let (wr, wi) = (w_re[i], sign * w_im[i]);
        let t_re = b_re[i] * wr - b_im[i] * wi;
        let t_im = b_re[i] * wi + b_im[i] * wr;
        b_re[i] = a_re[i] - t_re;
        b_im[i] = a_im[i] - t_im;
        a_re[i] += t_re;
        a_im[i] += t_im;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signal(n: usize, step: f32) -> Vec<f32> {
        (0..n).map(|i| (i as f32 * step).cos()).collect()
    }

    #[test]
    fn the_dot_product_matches_a_plain_loop_at_any_length() {
        for n in [0, 1, 7, 8, 9, 97, 640] {
            let (a, b) = (signal(n, 0.3), signal(n + 3, 0.7));
            let plain: f64 = a
                .iter()
                .zip(&b)
                .map(|(x, y)| f64::from(*x) * f64::from(*y))
                .sum();
            let got = f64::from(dot(&a, &b));
            assert!((got - plain).abs() < 1e-4, "{n} values: {got} for {plain}");
        }
    }

    #[test]
    fn side_by_side_filters_give_the_bits_of_one_at_a_time() {
        let history = signal(25, 0.9);
        let taps: Vec<[f32; 4]> = (0..25)
            .map(|k| std::array::from_fn(|l| ((k * 4 + l) as f32 * 0.21).sin()))
            .collect();
        let mut out = [0.0; 4];
        fir_lanes(&mut out, &taps, &history);
        for (l, got) in out.into_iter().enumerate() {
            let mut one = 0.0;
            for (row, x) in taps.iter().zip(&history) {
                one += row[l] * x;
            }
            assert_eq!(got, one, "filter {l}");
        }
    }

    #[test]
    fn the_multiply_accumulate_is_complex_multiplication_at_any_length() {
        for n in [0, 1, 3, 4, 7, 513] {
            let (x_re, x_im) = (signal(n, 0.3), signal(n, 0.7));
            let (h_re, h_im) = (signal(n, 1.1), signal(n, 1.3));
            let (mut re, mut im) = (signal(n, 2.0), signal(n, 2.3));
            let expected: Vec<(f32, f32)> = (0..n)
                .map(|i| {
                    (
                        re[i] + (x_re[i] * h_re[i] - x_im[i] * h_im[i]),
                        im[i] + (x_re[i] * h_im[i] + x_im[i] * h_re[i]),
                    )
                })
                .collect();
            complex_mac(&mut re, &mut im, &x_re, &x_im, &h_re, &h_im);
            let got: Vec<(f32, f32)> = re.into_iter().zip(im).collect();
            assert_eq!(got, expected, "{n} values");
        }
    }
}

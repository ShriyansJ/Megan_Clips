//! The 80-band log mel filterbank the voice model was trained on, computed the way Kaldi does it:
//! 25 ms frames every 10 ms, DC removed, pre-emphasis, a Povey window, then the mean of each band taken away.
use std::f32::consts::PI;
use std::sync::OnceLock;

pub const RATE: usize = 16_000;
pub const BANDS: usize = 80;
const FRAME: usize = 400;
const SHIFT: usize = 160;
const FFT: usize = 512;
const BINS: usize = FFT / 2;

struct Tables {
    window: [f32; FRAME],
    /// For each band, its first FFT bin and the weights from there.
    bands: Vec<(usize, Vec<f32>)>,
    twiddles: Vec<(f32, f32)>,
}

fn mel(hz: f32) -> f32 {
    1127.0 * (1.0 + hz / 700.0).ln()
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let mut window = [0.0; FRAME];
        for (i, w) in window.iter_mut().enumerate() {
            *w = (0.5 - 0.5 * (2.0 * PI * i as f32 / (FRAME - 1) as f32).cos()).powf(0.85);
        }
        let (low, high) = (mel(20.0), mel(RATE as f32 / 2.0));
        let step = (high - low) / (BANDS + 1) as f32;
        let bands = (0..BANDS)
            .map(|m| {
                let (left, centre, right) = (low + step * m as f32, low + step * (m + 1) as f32, low + step * (m + 2) as f32);
                let weights: Vec<(usize, f32)> = (0..BINS)
                    .filter_map(|b| {
                        let at = mel(b as f32 * RATE as f32 / FFT as f32);
                        let w = ((at - left) / (centre - left)).min((right - at) / (right - centre));
                        (w > 0.0).then_some((b, w))
                    })
                    .collect();
                let first = weights.first().map_or(0, |w| w.0);
                (first, weights.into_iter().map(|w| w.1).collect())
            })
            .collect();
        let twiddles = (0..FFT / 2).map(|k| (-2.0 * PI * k as f32 / FFT as f32).sin_cos()).map(|(s, c)| (c, s)).collect();
        Tables { window, bands, twiddles }
    })
}

/// In-place radix-2 FFT of `FFT` complex values.
fn fft(re: &mut [f32; FFT], im: &mut [f32; FFT], twiddles: &[(f32, f32)]) {
    let bits = FFT.trailing_zeros();
    for i in 0..FFT {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if j > i {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= FFT {
        let stride = FFT / len;
        for start in (0..FFT).step_by(len) {
            for k in 0..len / 2 {
                let (c, s) = twiddles[k * stride];
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - tr, im[a] - ti);
                (re[a], im[a]) = (re[a] + tr, im[a] + ti);
            }
        }
        len *= 2;
    }
}

/// `samples` at 16 kHz, on the scale of 16-bit audio. Returns `BANDS` values for each 10 ms, frame after frame.
pub fn fbank(samples: &[f32]) -> Vec<f32> {
    if samples.len() < FRAME {
        return Vec::new();
    }
    let t = tables();
    let frames = 1 + (samples.len() - FRAME) / SHIFT;
    let mut out = Vec::with_capacity(frames * BANDS);
    let (mut re, mut im) = ([0.0f32; FFT], [0.0f32; FFT]);
    for f in 0..frames {
        let frame = &samples[f * SHIFT..f * SHIFT + FRAME];
        let mean = frame.iter().sum::<f32>() / FRAME as f32;
        re.fill(0.0);
        im.fill(0.0);
        for i in (0..FRAME).rev() {
            let x = frame[i] - mean;
            let before = if i == 0 { x } else { frame[i - 1] - mean };
            re[i] = (x - 0.97 * before) * t.window[i];
        }
        fft(&mut re, &mut im, &t.twiddles);
        let power: Vec<f32> = (0..BINS).map(|b| re[b] * re[b] + im[b] * im[b]).collect();
        for (first, weights) in &t.bands {
            let energy: f32 = weights.iter().zip(&power[*first..]).map(|(w, p)| w * p).sum();
            out.push(energy.max(f32::EPSILON).ln());
        }
    }
    // Each band's average over the whole phrase is taken away, so the microphone's own colour matters less.
    for band in 0..BANDS {
        let mean = (0..frames).map(|f| out[f * BANDS + band]).sum::<f32>() / frames as f32;
        for f in 0..frames {
            out[f * BANDS + band] -= mean;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lands_in_its_own_band() {
        let tone = |hz: f32| (0..RATE).map(|i| 8000.0 * (2.0 * PI * hz * i as f32 / RATE as f32).sin()).collect::<Vec<f32>>();
        let loudest = |samples: &[f32]| {
            // Before the mean is taken away every frame is alike, so look at the raw energies of the middle frame instead.
            let t = tables();
            let mut re = [0.0f32; FFT];
            let mut im = [0.0f32; FFT];
            for i in 0..FRAME {
                re[i] = samples[RATE / 2 + i] * t.window[i];
            }
            fft(&mut re, &mut im, &t.twiddles);
            let power: Vec<f32> = (0..BINS).map(|b| re[b] * re[b] + im[b] * im[b]).collect();
            (0..BANDS).max_by(|a, b| {
                let e = |m: usize| t.bands[m].1.iter().zip(&power[t.bands[m].0..]).map(|(w, p)| w * p).sum::<f32>();
                e(*a).total_cmp(&e(*b))
            })
        };
        let (low, high) = (loudest(&tone(300.0)).unwrap(), loudest(&tone(3000.0)).unwrap());
        assert!(low < high, "{low} {high}");
        assert_eq!(fbank(&tone(440.0)).len(), (1 + (RATE - FRAME) / SHIFT) * BANDS);
    }

    #[test]
    fn fft_matches_a_plain_dft() {
        let t = tables();
        let x: Vec<f32> = (0..FFT).map(|i| ((i * 7919) % 101) as f32 - 50.0).collect();
        let (mut re, mut im) = ([0.0; FFT], [0.0; FFT]);
        re.copy_from_slice(&x);
        fft(&mut re, &mut im, &t.twiddles);
        for k in [0, 1, 37, 255, 256] {
            let (mut r, mut i) = (0.0f64, 0.0f64);
            for (n, v) in x.iter().enumerate() {
                let a = -2.0 * std::f64::consts::PI * (k * n) as f64 / FFT as f64;
                r += f64::from(*v) * a.cos();
                i += f64::from(*v) * a.sin();
            }
            assert!((f64::from(re[k]) - r).abs() < 0.05 && (f64::from(im[k]) - i).abs() < 0.05, "bin {k}");
        }
    }
}

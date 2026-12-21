//! Short-time Fourier transform with amplitude correction.

use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};

/// Computes power spectra of overlapping frames for one channel.
///
/// Powers are normalised so that a full-scale sine has the power 1.0 (0 dBFS).
pub struct Stft {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    hop: usize,
    /// Samples that a future frame may still need.
    pending: Vec<f32>,
    /// Start of the next frame in `pending`.
    next: usize,
    input: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    power: Vec<f32>,
}

impl Stft {
    /// Creates a transform with a Hann window.
    ///
    /// # Panics
    /// If `size` is not a power of two of at least 4.
    #[must_use]
    pub fn new(size: usize) -> Self {
        assert!(size >= 4 && size.is_power_of_two(), "invalid FFT size");
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(size);
        let window: Vec<f64> = (0..size)
            .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / size as f64).cos())
            .collect();
        // A sine of amplitude 1 yields a peak of sum(window) / 2.
        let scale = 2.0 / window.iter().sum::<f64>();
        Self {
            window: window.iter().map(|w| (w * scale) as f32).collect(),
            hop: size / 4,
            pending: Vec::with_capacity(size * 2),
            input: fft.make_input_vec(),
            spectrum: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            power: vec![0.0; size / 2 + 1],
            next: 0,
            fft,
        }
    }

    #[must_use]
    pub fn hop(&self) -> usize {
        self.hop
    }

    #[must_use]
    pub fn bins(&self) -> usize {
        self.power.len()
    }

    /// Adds samples and calls `emit` with the power spectrum of every complete frame.
    pub fn push(&mut self, samples: &[f32], mut emit: impl FnMut(&[f32])) {
        self.pending.extend_from_slice(samples);
        while self.pending.len() >= self.next + self.window.len() {
            self.transform(self.next);
            emit(&self.power);
            self.next += self.hop;
        }
        // One hop stays behind, `finish` may need it.
        let done = self.next.saturating_sub(self.hop);
        self.pending.drain(..done);
        self.next -= done;
    }

    /// Covers the remaining samples with one last frame.
    ///
    /// The frame ends with the signal, because padding would look like a click.
    /// Only signals shorter than one frame are padded with zeros.
    pub fn finish(&mut self, mut emit: impl FnMut(&[f32])) {
        let size = self.window.len();
        let covered = if self.next == 0 {
            0
        } else {
            self.next - self.hop + size
        };
        if self.pending.len() > covered {
            if self.pending.len() < size {
                self.pending.resize(size, 0.0);
            }
            self.transform(self.pending.len() - size);
            emit(&self.power);
        }
        self.pending.clear();
        self.next = 0;
    }

    fn transform(&mut self, start: usize) {
        let frame = &self.pending[start..start + self.window.len()];
        for ((input, sample), window) in self.input.iter_mut().zip(frame).zip(&self.window) {
            // Damaged float files can contain NaN or infinity.
            let sample = if sample.is_finite() { *sample } else { 0.0 };
            *input = sample * window;
        }
        self.fft
            .process_with_scratch(&mut self.input, &mut self.spectrum, &mut self.scratch)
            .expect("buffer sizes come from the FFT plan");
        for (power, value) in self.power.iter_mut().zip(&self.spectrum) {
            *power = value.norm_sqr();
        }
        // DC and Nyquist have no mirrored counterpart, so their amplitude is not halved.
        let last = self.power.len() - 1;
        self.power[0] *= 0.25;
        self.power[last] *= 0.25;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::power_to_dbfs;

    fn spectra(size: usize, samples: &[f32], block: usize) -> Vec<Vec<f32>> {
        let mut stft = Stft::new(size);
        let mut result = Vec::new();
        for chunk in samples.chunks(block) {
            stft.push(chunk, |power| result.push(power.to_vec()));
        }
        stft.finish(|power| result.push(power.to_vec()));
        result
    }

    fn sine(cycles_per_sample: f64, amplitude: f64, length: usize) -> Vec<f32> {
        (0..length)
            .map(|i| {
                (amplitude * (std::f64::consts::TAU * cycles_per_sample * i as f64).sin()) as f32
            })
            .collect()
    }

    #[test]
    fn sine_level_is_exact_for_all_sizes() {
        for size in (9..=15).map(|exponent| 1_usize << exponent) {
            let bin = size / 16;
            for (amplitude, expected) in [(1.0, 0.0), (0.1, -20.0), (0.001, -60.0)] {
                let samples = sine(bin as f64 / size as f64, amplitude, size * 2);
                for power in spectra(size, &samples, 1000) {
                    let level = power_to_dbfs(power[bin]);
                    assert!((level - expected).abs() < 0.1, "{size}: {level} dBFS");
                    let peak = (0..power.len()).max_by(|a, b| power[*a].total_cmp(&power[*b]));
                    assert_eq!(peak, Some(bin));
                }
            }
        }
    }

    #[test]
    fn block_size_does_not_change_the_result() {
        let samples = sine(0.013, 0.5, 5000);
        let expected = spectra(1024, &samples, 5000);
        for block in [1, 255, 256, 1024, 1025] {
            assert_eq!(spectra(1024, &samples, block), expected);
        }
    }

    #[test]
    fn every_sample_is_covered() {
        for (length, frames) in [(0, 0), (1, 1), (1023, 1), (1024, 1), (1025, 2), (1280, 2)] {
            assert_eq!(spectra(1024, &vec![0.0; length], 100).len(), frames);
        }
    }

    #[test]
    fn the_end_of_a_tone_does_not_look_like_a_click() {
        let samples = sine(1.0 / 16.0, 1.0, 1024 + 300);
        let last = spectra(1024, &samples, 100).pop().unwrap();
        assert!(power_to_dbfs(last[64]).abs() < 0.1);
        assert!(
            last[200..]
                .iter()
                .all(|power| power_to_dbfs(*power) < -90.0)
        );
    }

    #[test]
    fn constant_signal_and_invalid_samples() {
        let constant = spectra(512, &[1.0; 512], 512);
        assert!(power_to_dbfs(constant[0][0]).abs() < 0.1);
        let invalid = spectra(512, &[f32::NAN; 512], 512);
        assert!(invalid[0].iter().all(|power| *power == 0.0));
    }
}

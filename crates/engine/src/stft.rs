//! Short-time Fourier transform with amplitude correction.

use std::sync::Arc;

use rayon::prelude::*;
use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};

/// Smallest and largest supported FFT size.
pub const FFT_SIZES: std::ops::RangeInclusive<usize> = 512..=32768;

/// Work for one core at a time. Small enough to be spread evenly.
const SAMPLES_PER_PART: usize = 1 << 16;

/// Window function that is applied to every frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Window {
    #[default]
    Hann,
    Hamming,
    /// Four terms, side lobes below -92 dB.
    BlackmanHarris,
}

impl Window {
    pub const ALL: [Self; 3] = [Self::Hann, Self::Hamming, Self::BlackmanHarris];

    fn coefficients(self, size: usize) -> Vec<f64> {
        let terms: &[f64] = match self {
            Self::Hann => &[0.5, 0.5],
            Self::Hamming => &[0.54, 0.46],
            Self::BlackmanHarris => &[0.358_75, 0.488_29, 0.141_28, 0.011_68],
        };
        let value = |i: usize| {
            let phase = std::f64::consts::TAU * i as f64 / size as f64;
            terms.iter().enumerate().fold(0.0, |sum, (k, term)| {
                let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
                sum + sign * term * (k as f64 * phase).cos()
            })
        };
        (0..size).map(value).collect()
    }
}

/// Computes power spectra of overlapping frames for one channel.
///
/// Powers are normalised so that a full-scale sine has the power 1.0 (0 dBFS).
pub struct Stft {
    transform: Transform,
    hop: usize,
    /// Samples that a future frame may still need.
    pending: Vec<f32>,
    /// Start of the next frame in `pending`.
    next: usize,
}

impl Stft {
    /// Creates a transform with one frame every `hop` samples.
    ///
    /// # Panics
    /// If `size` is not a power of two of at least 4 or `hop` is not in `1..=size`.
    #[must_use]
    pub fn new(size: usize, window: Window, hop: usize) -> Self {
        assert!(size >= 4 && size.is_power_of_two(), "invalid FFT size");
        assert!((1..=size).contains(&hop), "invalid hop");
        Self {
            transform: Transform::new(size, window),
            hop,
            pending: Vec::with_capacity(size * 2),
            next: 0,
        }
    }

    #[must_use]
    pub fn bins(&self) -> usize {
        self.transform.size() / 2 + 1
    }

    pub fn push(&mut self, samples: &[f32]) {
        self.pending.extend_from_slice(samples);
    }

    /// Number of frames that have all their samples.
    #[must_use]
    pub fn ready(&self) -> usize {
        let end = self.next + self.transform.size();
        (self.pending.len() + self.hop).saturating_sub(end) / self.hop
    }

    /// Fills `spectra` with the next frames, one after another. At most [`Self::ready`]
    /// frames are possible. Several cores share the work.
    ///
    /// # Panics
    /// If `spectra` does not have the size of `frames` frames or there are not enough samples.
    pub fn take(&mut self, frames: usize, spectra: &mut [f32]) {
        assert!(frames <= self.ready(), "not enough samples");
        assert_eq!(spectra.len(), frames * self.bins(), "one value per bin");
        let (transform, pending, hop) = (&self.transform, &self.pending, self.hop);
        let (first, size, bins) = (self.next, transform.size(), self.bins());
        let part = (SAMPLES_PER_PART / size).max(1);
        spectra
            .par_chunks_mut(part * bins)
            .enumerate()
            .for_each_init(
                || transform.buffers(),
                |buffers, (index, spectra)| {
                    for (frame, power) in spectra.chunks_exact_mut(bins).enumerate() {
                        let start = first + (index * part + frame) * hop;
                        transform.run(&pending[start..start + size], buffers, power);
                    }
                },
            );
        self.next += frames * hop;
        // One hop stays behind, `finish` may need it.
        let done = self.next.saturating_sub(hop);
        self.pending.drain(..done);
        self.next -= done;
    }

    /// Covers the remaining samples with one last frame, after all others were taken.
    /// Returns `None` if there are none.
    ///
    /// The frame ends with the signal, because padding would look like a click.
    /// Only signals shorter than one frame are padded with zeros.
    pub fn finish(&mut self) -> Option<Vec<f32>> {
        let size = self.transform.size();
        let covered = if self.next == 0 {
            0
        } else {
            self.next - self.hop + size
        };
        let mut result = None;
        if self.pending.len() > covered {
            if self.pending.len() < size {
                self.pending.resize(size, 0.0);
            }
            let frame = &self.pending[self.pending.len() - size..];
            let mut power = vec![0.0; self.bins()];
            self.transform
                .run(frame, &mut self.transform.buffers(), &mut power);
            result = Some(power);
        }
        self.pending.clear();
        self.next = 0;
        result
    }
}

/// Computes the power spectrum of single frames.
struct Transform {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
}

/// Memory for one thread.
struct Buffers {
    input: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
}

impl Transform {
    fn new(size: usize, window: Window) -> Self {
        let window = window.coefficients(size);
        // A sine of amplitude 1 yields a peak of sum(window) / 2.
        let scale = 2.0 / window.iter().sum::<f64>();
        Self {
            fft: RealFftPlanner::<f32>::new().plan_fft_forward(size),
            window: window.iter().map(|w| (w * scale) as f32).collect(),
        }
    }

    fn size(&self) -> usize {
        self.window.len()
    }

    fn buffers(&self) -> Buffers {
        Buffers {
            input: self.fft.make_input_vec(),
            spectrum: self.fft.make_output_vec(),
            scratch: self.fft.make_scratch_vec(),
        }
    }

    fn run(&self, frame: &[f32], buffers: &mut Buffers, power: &mut [f32]) {
        for ((input, sample), window) in buffers.input.iter_mut().zip(frame).zip(&self.window) {
            // Damaged float files can contain NaN or infinity.
            let sample = if sample.is_finite() { *sample } else { 0.0 };
            *input = sample * window;
        }
        self.fft
            .process_with_scratch(
                &mut buffers.input,
                &mut buffers.spectrum,
                &mut buffers.scratch,
            )
            .expect("buffer sizes come from the FFT plan");
        for (power, value) in power.iter_mut().zip(&buffers.spectrum) {
            *power = value.norm_sqr();
        }
        // DC and Nyquist have no mirrored counterpart, so their amplitude is not halved.
        let last = power.len() - 1;
        power[0] *= 0.25;
        power[last] *= 0.25;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::power_to_dbfs;

    fn spectra(size: usize, samples: &[f32], block: usize) -> Vec<Vec<f32>> {
        spectra_with(Window::Hann, size, samples, block)
    }

    fn spectra_with(window: Window, size: usize, samples: &[f32], block: usize) -> Vec<Vec<f32>> {
        let mut stft = Stft::new(size, window, size / 4);
        let mut result = Vec::new();
        for chunk in samples.chunks(block) {
            stft.push(chunk);
            let mut spectra = vec![0.0; stft.ready() * stft.bins()];
            stft.take(stft.ready(), &mut spectra);
            result.extend(spectra.chunks(stft.bins()).map(<[f32]>::to_vec));
        }
        result.extend(stft.finish());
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
    fn sine_level_is_exact_for_all_sizes_and_windows() {
        for (size, window) in (9..=15)
            .map(|exponent| 1_usize << exponent)
            .flat_map(|size| Window::ALL.map(|window| (size, window)))
        {
            let bin = size / 16;
            for (amplitude, expected) in [(1.0, 0.0), (0.1, -20.0), (0.001, -60.0)] {
                let samples = sine(bin as f64 / size as f64, amplitude, size * 2);
                for power in spectra_with(window, size, &samples, 1000) {
                    let level = power_to_dbfs(power[bin]);
                    assert!(
                        (level - expected).abs() < 0.1,
                        "{size} {window:?}: {level} dBFS"
                    );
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
    fn windows_have_their_known_scalloping_loss() {
        // Worst case: the tone lies exactly between two bins.
        let samples = sine(100.5 / 1024.0, 1.0, 1024);
        for (window, loss) in [
            (Window::Hann, -1.42),
            (Window::Hamming, -1.75),
            (Window::BlackmanHarris, -0.83),
        ] {
            let power = &spectra_with(window, 1024, &samples, 1024)[0];
            let level = power_to_dbfs(power[100]);
            assert!((level - loss).abs() < 0.05, "{window:?}: {level}");
        }
    }

    #[test]
    fn constant_signal_and_invalid_samples() {
        let constant = spectra(512, &[1.0; 512], 512);
        assert!(power_to_dbfs(constant[0][0]).abs() < 0.1);
        let invalid = spectra(512, &[f32::NAN; 512], 512);
        assert!(invalid[0].iter().all(|power| *power == 0.0));
    }
}

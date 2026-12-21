//! Runs a decoder through the FFT and fills a cache.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::decode::{AudioInfo, DecodeError, Decoder};
use crate::render::View;
use crate::spectrogram::{Layout, Spectrogram, column_limit};
use crate::stft::{FFT_SIZES, Stft, Window};

/// Frames overlap by 75 % or more.
const HOPS_PER_FRAME: usize = 4;

/// What the user can choose for the analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    fft_size: usize,
    window: Window,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            fft_size: 4096,
            window: Window::Hann,
        }
    }
}

impl Settings {
    /// Returns `None` unless the size is a power of two in the supported range.
    #[must_use]
    pub fn new(fft_size: usize, window: Window) -> Option<Self> {
        (FFT_SIZES.contains(&fft_size) && fft_size.is_power_of_two())
            .then_some(Self { fft_size, window })
    }

    #[must_use]
    pub fn fft_size(&self) -> usize {
        self.fft_size
    }

    #[must_use]
    pub fn window(&self) -> Window {
        self.window
    }
}

/// Result of a finished analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    /// Decoded length in samples per channel.
    pub frames: u64,
    pub skipped_packets: u64,
    /// Average bit rate of the audio data, without the container.
    pub bits_per_second: u64,
    pub cancelled: bool,
}

/// Creates an empty cache for the whole file.
#[must_use]
pub fn new_cache(info: &AudioInfo, settings: Settings) -> Spectrogram {
    let hop = settings.fft_size / HOPS_PER_FRAME;
    let max_columns = column_limit(settings.fft_size, info.channels);
    // With the right number from the start, columns never have to be merged.
    let frames = info.expected_frames.unwrap_or(0) / hop as u64;
    Spectrogram::new(Layout {
        sample_rate: info.sample_rate,
        fft_size: settings.fft_size,
        channels: info.channels,
        first_sample: 0,
        hop,
        frames_per_column: frames.div_ceil(max_columns as u64).max(1),
        max_columns,
    })
}

/// Locks the cache, even if another thread panicked while holding it.
pub fn lock(cache: &Mutex<Spectrogram>) -> MutexGuard<'_, Spectrogram> {
    cache.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One transform per channel, with a buffer for finished frames.
struct Bank {
    transforms: Vec<Stft>,
    /// Frames of each channel, one after another.
    spectra: Vec<Vec<f32>>,
}

impl Bank {
    fn new(window: Window, layout: &Layout) -> Self {
        Self {
            transforms: (0..layout.channels)
                .map(|_| Stft::new(layout.fft_size, window, layout.hop))
                .collect(),
            spectra: vec![Vec::new(); layout.channels],
        }
    }

    fn push(&mut self, planes: &[Vec<f32>], skip: usize) {
        for ((stft, spectra), samples) in self
            .transforms
            .iter_mut()
            .zip(&mut self.spectra)
            .zip(planes)
        {
            stft.push(&samples[skip..], |power| spectra.extend_from_slice(power));
        }
    }

    fn finish(&mut self) {
        for (stft, spectra) in self.transforms.iter_mut().zip(&mut self.spectra) {
            stft.finish(|power| spectra.extend_from_slice(power));
        }
    }

    /// Moves finished frames into the cache.
    fn store(&mut self, cache: &mut Spectrogram) {
        for (channel, spectra) in self.spectra.iter_mut().enumerate() {
            for power in spectra.chunks_exact(cache.bins()) {
                cache.push(channel, power);
            }
            spectra.clear();
        }
    }
}

/// Analyses the whole file. `progress` receives the number of decoded samples per channel.
///
/// The cache is only locked for short moments, so it can be drawn in the meantime.
pub fn analyse(
    decoder: &mut Decoder,
    settings: Settings,
    cache: &Mutex<Spectrogram>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<Summary, DecodeError> {
    let mut bank = Bank::new(settings.window, lock(cache).layout());
    let mut planes = Vec::new();
    let mut cancelled = cancel.load(Ordering::Relaxed);

    while !cancelled && decoder.next_block(&mut planes)? {
        bank.push(&planes, 0);
        bank.store(&mut lock(cache));
        progress(decoder.position());
        cancelled = cancel.load(Ordering::Relaxed);
    }
    let frames = decoder.position();
    if !cancelled {
        if frames == 0 {
            return Err(DecodeError::Damaged);
        }
        bank.finish();
        let mut cache = lock(cache);
        bank.store(&mut cache);
        cache.finish(Some(frames));
    }
    let bits = u128::from(decoder.packet_bytes()) * 8;
    let rate = u128::from(decoder.info().sample_rate);
    Ok(Summary {
        frames,
        skipped_packets: decoder.skipped_packets(),
        bits_per_second: (bits * rate / u128::from(frames.max(1))) as u64,
        cancelled,
    })
}

/// Part of a file that is analysed again with a higher time resolution.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Section {
    layout: Layout,
    /// The last frame has to reach this sample with its centre.
    end: u64,
    /// Time range in seconds that the view asked for, without the margin.
    visible: (f64, f64),
}

impl Section {
    /// Plans a section for a view, or returns `None` if the overview is good enough.
    #[must_use]
    pub fn plan(overview: &Spectrogram, view: &View) -> Option<Self> {
        let full = overview.layout();
        let rate = f64::from(full.sample_rate);
        let (from, to) = overview.covered();
        let (start, end) = (view.time.0.max(from), view.time.1.min(to));
        let visible = (start, end);
        let samples_per_pixel = (view.time.1 - view.time.0) * rate / view.width as f64;
        if !view.is_valid() || start >= end || is_fine_enough(full, samples_per_pixel) {
            return None;
        }

        // A margin on both sides, so that small movements do not need a new section.
        let margin = (end - start) / 2.0;
        let start = ((start - margin).max(0.0) * rate) as u64;
        let end = ((end + margin).min(to) * rate) as u64;
        let max_columns = column_limit(full.fft_size, full.channels);
        // The memory limit can make columns wider than a pixel.
        let samples_per_column = samples_per_pixel.max((end - start) as f64 / max_columns as f64);
        let max_hop = full.fft_size / HOPS_PER_FRAME;
        let hop = (samples_per_column as usize).clamp(1, max_hop);
        let frames_per_column = ((samples_per_column / hop as f64) as u64).max(1);
        // One column of space before the first visible sample.
        let lead = full.fft_size as u64 / 2 + hop as u64 * frames_per_column;
        let layout = Layout {
            first_sample: start.saturating_sub(lead),
            hop,
            frames_per_column,
            max_columns,
            ..*full
        };
        let gains = layout.column_samples() * 4 <= full.column_samples() * 3;
        gains.then_some(Self {
            layout,
            end,
            visible,
        })
    }

    /// Whether this section already shows what `wanted` is meant for.
    #[must_use]
    pub fn replaces(&self, wanted: &Self) -> bool {
        let rate = f64::from(self.layout.sample_rate);
        let first_centre = self.layout.first_sample + self.layout.fft_size as u64 / 2;
        let starts_before =
            self.layout.first_sample == 0 || first_centre as f64 <= wanted.visible.0 * rate;
        // One sample of tolerance for rounding.
        let ends_after = self.end as f64 + 1.0 >= wanted.visible.1 * rate;
        let is_fine = self.layout.column_samples() * 2 <= wanted.layout.column_samples() * 3;
        starts_before && ends_after && is_fine
    }
}

/// Up to two pixels per column cannot be told from a perfect image.
fn is_fine_enough(layout: &Layout, samples_per_pixel: f64) -> bool {
    layout.column_samples() as f64 <= (samples_per_pixel * 2.0).max(1.0)
}

/// Analyses a section of a file. Returns `None` if it was cancelled.
pub fn analyse_section(
    path: &Path,
    settings: Settings,
    section: Section,
    cancel: &AtomicBool,
) -> Result<Option<Spectrogram>, DecodeError> {
    let first = section.layout.first_sample;
    let mut planes = Vec::new();
    let mut decoder = Decoder::open(path)?;
    let mut has_block = false;
    if first > 0 {
        has_block = decoder.seek(first).is_ok() && decoder.next_block(&mut planes)?;
        let start = decoder.position() - planes.first().map_or(0, Vec::len) as u64;
        if !has_block || start > first {
            // Not every file supports jumping. Reading from the start always works.
            decoder = Decoder::open(path)?;
            has_block = false;
        }
    }

    let mut cache = Spectrogram::new(section.layout);
    let mut bank = Bank::new(settings.window, &section.layout);
    let half = section.layout.fft_size as u64 / 2;
    let last = section.end + half + section.layout.column_samples();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        if !has_block && !decoder.next_block(&mut planes)? {
            bank.finish();
            bank.store(&mut cache);
            cache.finish(Some(decoder.position()));
            return Ok(Some(cache));
        }
        has_block = false;
        let length = planes.first().map_or(0, Vec::len);
        let start = decoder.position() - length as u64;
        let skip = first.saturating_sub(start).min(length as u64) as usize;
        bank.push(&planes, skip);
        bank.store(&mut cache);
        if decoder.position() >= last {
            cache.finish(None);
            return Ok(Some(cache));
        }
    }
}

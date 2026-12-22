//! Runs a decoder through the FFT and fills a cache.

use std::panic::resume_unwind;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError, mpsc};

use rayon::prelude::*;

use crate::decode::{AudioInfo, DecodeError, Decoder};
use crate::render::View;
use crate::spectrogram::{Layout, Spectrogram, column_limit};
use crate::stft::{FFT_SIZES, Stft, Window};
use crate::workers;

/// Frames overlap by 75 % or more.
const HOPS_PER_FRAME: usize = 4;
/// Spectra that are computed at once. More need more memory, but save no time.
const MAX_ROUND_VALUES: usize = 1 << 21;
/// Samples that are handed over at once.
const MAX_WAITING_SAMPLES: usize = 1 << 21;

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

/// Transforms the channels on several cores and stores the result.
struct Bank {
    transforms: Vec<Stft>,
    /// Frames of each channel, one after another.
    spectra: Vec<Vec<f32>>,
    /// Frames per channel that are transformed at once. Grows, so that the first columns
    /// appear immediately.
    round: usize,
    max_round: usize,
}

impl Bank {
    fn new(window: Window, layout: &Layout) -> Self {
        let bins = layout.fft_size / 2 + 1;
        Self {
            transforms: (0..layout.channels)
                .map(|_| Stft::new(layout.fft_size, window, layout.hop))
                .collect(),
            spectra: vec![Vec::new(); layout.channels],
            round: 1,
            max_round: (MAX_ROUND_VALUES / (bins * layout.channels.max(1))).max(1),
        }
    }

    fn push(&mut self, planes: &[Vec<f32>], skip: usize) {
        for (stft, samples) in self.transforms.iter_mut().zip(planes) {
            stft.push(&samples[skip..]);
        }
    }

    /// Moves complete frames into the cache as soon as there are enough of them, or all of
    /// them if `rest` is set. Returns whether the cache has changed.
    fn store(&mut self, cache: &Mutex<Spectrogram>, rest: bool, cancel: &AtomicBool) -> bool {
        let mut changed = false;
        loop {
            let ready = self.transforms.first().map_or(0, Stft::ready);
            let frames = ready.min(self.round);
            if frames == 0 || (frames < self.round && !rest) || cancel.load(Ordering::Relaxed) {
                return changed;
            }
            workers::install(|| {
                self.transforms
                    .par_iter_mut()
                    .zip(&mut self.spectra)
                    .for_each(|(stft, spectra)| {
                        spectra.resize(frames * stft.bins(), 0.0);
                        stft.take(frames, spectra);
                    });
                lock(cache).push_all(&self.spectra);
            });
            self.round = (self.round * 2).min(self.max_round);
            changed = true;
        }
    }

    /// Stores what is left at the end of the signal.
    fn finish(&mut self, cache: &Mutex<Spectrogram>, cancel: &AtomicBool) {
        self.store(cache, true, cancel);
        let last: Option<Vec<_>> = self.transforms.iter_mut().map(Stft::finish).collect();
        if let Some(last) = last {
            lock(cache).push_all(&last);
        }
    }
}

/// Decoded samples, one buffer per channel, and the position after them.
type Samples = (Vec<Vec<f32>>, u64);

/// Decodes in a thread of its own, so that reading, decoding and transforming overlap.
///
/// Calls `consume` with a few blocks at a time, until it returns `false`, the file ends or
/// the position `last` is reached.
fn decode_ahead(
    decoder: &mut Decoder,
    last: u64,
    cancel: &AtomicBool,
    mut consume: impl FnMut(Vec<Samples>) -> bool,
) -> Result<(), DecodeError> {
    let (sender, receiver) = mpsc::sync_channel(1);
    let read = move || {
        let mut blocks = Vec::new();
        let mut samples = 0;
        while !cancel.load(Ordering::Relaxed) && decoder.position() < last {
            let mut planes = Vec::new();
            let has_block = decoder.next_block(&mut planes);
            if let Ok(true) = has_block {
                samples += planes.iter().map(Vec::len).sum::<usize>();
                blocks.push((planes, decoder.position()));
                if !decoder.has_to_wait() && samples < MAX_WAITING_SAMPLES {
                    continue;
                }
            }
            samples = 0;
            // Fails if nobody wants the samples any more.
            if sender.send(std::mem::take(&mut blocks)).is_err() || !has_block? {
                break;
            }
        }
        // Not empty if the last position was reached.
        let _ = sender.send(blocks);
        Ok(())
    };
    std::thread::scope(|scope| {
        let reader = scope.spawn(read);
        for blocks in receiver {
            if !consume(blocks) {
                break;
            }
        }
        reader.join().unwrap_or_else(|panic| resume_unwind(panic))
    })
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
    let mut frames = decoder.position();
    decode_ahead(decoder, u64::MAX, cancel, |blocks| {
        for (planes, position) in blocks {
            bank.push(&planes, 0);
            frames = position;
            if bank.store(cache, false, cancel) {
                progress(position);
            }
        }
        !cancel.load(Ordering::Relaxed)
    })?;
    let mut cancelled = cancel.load(Ordering::Relaxed);
    if !cancelled {
        if frames == 0 {
            return Err(DecodeError::Damaged);
        }
        bank.finish(cache, cancel);
        cancelled = cancel.load(Ordering::Relaxed);
    }
    if !cancelled {
        lock(cache).finish(Some(frames));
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

    let cache = Mutex::new(Spectrogram::new(section.layout));
    let mut bank = Bank::new(settings.window, &section.layout);
    let half = section.layout.fft_size as u64 / 2;
    let last = section.end + half + section.layout.column_samples();
    let mut consume = |blocks: Vec<Samples>| {
        for (planes, position) in blocks {
            let length = planes.first().map_or(0, Vec::len);
            let start = position - length as u64;
            let skip = first.saturating_sub(start).min(length as u64) as usize;
            bank.push(&planes, skip);
            bank.store(&cache, false, cancel);
        }
        !cancel.load(Ordering::Relaxed)
    };
    if has_block {
        consume(vec![(planes, decoder.position())]);
    }
    decode_ahead(&mut decoder, last, cancel, consume)?;
    let is_end = decoder.position() < last;
    if is_end {
        bank.finish(&cache, cancel);
    } else {
        bank.store(&cache, true, cancel);
    }
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let mut cache = cache.into_inner().unwrap_or_else(PoisonError::into_inner);
    cache.finish(is_end.then(|| decoder.position()));
    Ok(Some(cache))
}

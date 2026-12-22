//! Cache of spectra with a limited number of columns.

use crate::level::{code_powers, power_to_code};

/// Memory for the levels of one cache.
const MAX_BYTES: usize = 128 << 20;
const MAX_COLUMNS: usize = 4096;
const MIN_COLUMNS: usize = 64;

/// Largest useful number of columns that stays within the memory limit.
#[must_use]
pub fn column_limit(fft_size: usize, channels: usize) -> usize {
    let bytes_per_column = (fft_size / 2 + 1) * channels.max(1) * size_of::<u16>();
    // Columns are merged in pairs, so the number has to be even.
    (MAX_BYTES / bytes_per_column).clamp(MIN_COLUMNS, MAX_COLUMNS) & !1
}

/// How FFT frames are laid out in a cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub sample_rate: u32,
    pub fft_size: usize,
    pub channels: usize,
    /// First sample of the first frame. Not zero for sections of a file.
    pub first_sample: u64,
    /// Distance between two frames in samples.
    pub hop: usize,
    pub frames_per_column: u64,
    /// Has to be even.
    pub max_columns: usize,
}

impl Layout {
    /// Width of one column in samples.
    #[must_use]
    pub fn column_samples(&self) -> u64 {
        self.hop as u64 * self.frames_per_column
    }
}

/// Average power per column, bin and channel, stored as level codes.
///
/// The length of a file is not always known in advance. When the cache is full,
/// neighbouring columns are merged, so it always covers everything analysed so far.
pub struct Spectrogram {
    layout: Layout,
    channels: Vec<Channel>,
    /// Length of the signal, once its end has been analysed.
    end_sample: Option<u64>,
}

struct Channel {
    /// Finished columns one after another, each with one code per bin.
    codes: Vec<u16>,
    /// Sum of the powers in the column that is being filled.
    sum: Vec<f32>,
    count: u64,
}

impl Spectrogram {
    /// # Panics
    /// If the layout is not usable, for example with an odd number of columns.
    #[must_use]
    pub fn new(layout: Layout) -> Self {
        assert!(layout.max_columns > 0 && layout.max_columns.is_multiple_of(2));
        assert!(layout.hop > 0 && layout.frames_per_column > 0);
        let bins = layout.fft_size / 2 + 1;
        let channels = (0..layout.channels)
            .map(|_| Channel {
                codes: Vec::new(),
                sum: vec![0.0; bins],
                count: 0,
            })
            .collect();
        Self {
            layout,
            channels,
            end_sample: None,
        }
    }

    #[must_use]
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    #[must_use]
    pub fn sample_rate(&self) -> u32 {
        self.layout.sample_rate
    }

    #[must_use]
    pub fn bins(&self) -> usize {
        self.layout.fft_size / 2 + 1
    }

    #[must_use]
    pub fn channels(&self) -> usize {
        self.channels.len()
    }

    /// Whether the end of the signal has been analysed.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.end_sample.is_some()
    }

    /// Number of finished columns in the given channel.
    #[must_use]
    pub fn columns(&self, channel: usize) -> usize {
        self.channels[channel].codes.len() / self.bins()
    }

    /// Level codes of one column, from the lowest to the highest frequency.
    #[must_use]
    pub fn column(&self, channel: usize, column: usize) -> &[u16] {
        let bins = self.bins();
        &self.channels[channel].codes[column * bins..(column + 1) * bins]
    }

    /// Width of one column in seconds.
    #[must_use]
    pub fn column_seconds(&self) -> f64 {
        self.layout.column_samples() as f64 / f64::from(self.layout.sample_rate)
    }

    /// Time at which the first column starts, in seconds.
    ///
    /// A frame represents the signal around its centre.
    #[must_use]
    pub fn start_seconds(&self) -> f64 {
        let half = (self.layout.fft_size as f64 - self.layout.hop as f64) / 2.0;
        (self.layout.first_sample as f64 + half) / f64::from(self.layout.sample_rate)
    }

    /// Time range that can be drawn, in seconds.
    ///
    /// The first and the last frame of a file also stand for the half window
    /// outside their centres.
    #[must_use]
    pub fn covered(&self) -> (f64, f64) {
        let columns = (0..self.channels())
            .map(|channel| self.columns(channel))
            .min()
            .unwrap_or(0);
        if columns == 0 {
            return (0.0, 0.0);
        }
        let start = if self.layout.first_sample == 0 {
            0.0
        } else {
            self.start_seconds()
        };
        let end = self.end_sample.map_or_else(
            || self.start_seconds() + columns as f64 * self.column_seconds(),
            |end| end as f64 / f64::from(self.layout.sample_rate),
        );
        (start, end)
    }

    /// Adds one FFT frame to a channel.
    ///
    /// # Panics
    /// If `power` does not have one value per bin.
    pub fn push(&mut self, channel: usize, power: &[f32]) {
        assert_eq!(power.len(), self.bins(), "one value per bin");
        if self.columns(channel) >= self.layout.max_columns {
            self.merge_pairs();
        }
        let frames_per_column = self.layout.frames_per_column;
        let target = &mut self.channels[channel];
        for (sum, value) in target.sum.iter_mut().zip(power) {
            *sum += value;
        }
        target.count += 1;
        if target.count >= frames_per_column {
            target.close_column();
        }
    }

    /// Adds frames to all channels, each with the same number of frames one after another.
    ///
    /// # Panics
    /// If a channel is missing or its values are not complete frames.
    pub fn push_all(&mut self, spectra: &[Vec<f32>]) {
        assert_eq!(spectra.len(), self.channels(), "one buffer per channel");
        let bins = self.bins();
        let frames = spectra.first().map_or(0, Vec::len) / bins;
        assert!(spectra.iter().all(|spectra| spectra.len() == frames * bins));
        for frame in 0..frames {
            for (channel, spectra) in spectra.iter().enumerate() {
                self.push(channel, &spectra[frame * bins..(frame + 1) * bins]);
            }
        }
    }

    /// Finishes the last column. `end_sample` is the length of the signal if its
    /// end has been reached.
    pub fn finish(&mut self, end_sample: Option<u64>) {
        for channel in &mut self.channels {
            if channel.count > 0 {
                channel.close_column();
            }
        }
        self.end_sample = end_sample;
    }

    fn merge_pairs(&mut self) {
        let bins = self.bins();
        let powers = code_powers();
        for channel in &mut self.channels {
            let columns = channel.codes.len() / bins;
            for target in 0..columns / 2 {
                for bin in 0..bins {
                    let a = powers[usize::from(channel.codes[target * 2 * bins + bin])];
                    let b = powers[usize::from(channel.codes[(target * 2 + 1) * bins + bin])];
                    channel.codes[target * bins + bin] = power_to_code((a + b) * 0.5);
                }
            }
            // Channels are filled in turn, so one can have a column without a partner.
            // It becomes the beginning of the column that is being filled.
            if columns % 2 == 1 {
                let weight = self.layout.frames_per_column as f32;
                for bin in 0..bins {
                    let code = channel.codes[(columns - 1) * bins + bin];
                    channel.sum[bin] += powers[usize::from(code)] * weight;
                }
                channel.count += self.layout.frames_per_column;
            }
            channel.codes.truncate(columns / 2 * bins);
        }
        self.layout.frames_per_column *= 2;
    }
}

impl Channel {
    fn close_column(&mut self) {
        let scale = 1.0 / self.count as f32;
        self.codes
            .extend(self.sum.iter().map(|sum| power_to_code(sum * scale)));
        self.sum.fill(0.0);
        self.count = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(channels: usize) -> Layout {
        Layout {
            sample_rate: 1000,
            fft_size: 4,
            channels,
            first_sample: 0,
            hop: 1,
            frames_per_column: 1,
            max_columns: 4,
        }
    }

    fn power(cache: &Spectrogram, channel: usize, column: usize) -> f32 {
        code_powers()[usize::from(cache.column(channel, column)[0])]
    }

    #[test]
    fn averages_power_when_the_cache_is_full() {
        let mut cache = Spectrogram::new(layout(1));
        for frame in 0..13 {
            cache.push(0, &[frame as f32; 3]);
        }
        cache.finish(Some(16));
        // 13 frames need 4 frames per column: 0..4, 4..8, 8..12 and 12.
        assert_eq!(cache.columns(0), 4);
        for (column, expected) in [1.5, 5.5, 9.5, 12.0].into_iter().enumerate() {
            let ratio = power(&cache, 0, column) / expected;
            assert!((ratio - 1.0).abs() < 0.005, "{column}: {ratio}");
        }
        assert!((cache.column_seconds() - 0.004).abs() < 1e-9);
        assert_eq!(cache.covered(), (0.0, 0.016));
    }

    #[test]
    fn channels_stay_aligned_when_they_are_filled_in_turn() {
        let mut cache = Spectrogram::new(layout(2));
        for block in 0..7 {
            for channel in 0..2 {
                for frame in block * 3..block * 3 + 3 {
                    cache.push(channel, &[frame as f32; 3]);
                }
            }
        }
        cache.finish(None);
        assert_eq!(cache.columns(0), cache.columns(1));
        for column in 0..cache.columns(0) {
            let ratio = power(&cache, 0, column) / power(&cache, 1, column);
            assert!((ratio - 1.0).abs() < 0.005);
        }
        assert!((power(&cache, 0, 0) - 3.5).abs() < 0.02);
    }

    #[test]
    fn memory_stays_limited() {
        for exponent in 9..=15 {
            for channels in [1, 2, 6, 32] {
                let size = 1_usize << exponent;
                let columns = column_limit(size, channels);
                assert!(columns.is_multiple_of(2) && columns <= MAX_COLUMNS);
                let bytes = columns * (size / 2 + 1) * channels * 2;
                assert!(bytes <= MAX_BYTES, "{size} {channels}: {bytes}");
            }
        }
        assert_eq!(column_limit(4096, 2), MAX_COLUMNS);
    }
}

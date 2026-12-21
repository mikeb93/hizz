//! Cache of power spectra with a limited number of columns.

/// Average power per column, bin and channel.
///
/// The length of a file is not always known in advance. When the cache is full,
/// neighbouring columns are merged, so it always covers everything analysed so far.
pub struct Spectrogram {
    sample_rate: u32,
    bins: usize,
    fft_size: usize,
    hop: usize,
    max_columns: usize,
    frames_per_column: u64,
    channels: Vec<Channel>,
}

#[derive(Default)]
struct Channel {
    /// Column after column, each with `bins` values.
    powers: Vec<f32>,
    /// Number of FFT frames in the last column.
    last_count: u64,
}

impl Spectrogram {
    /// # Panics
    /// If `max_columns` is odd or zero.
    #[must_use]
    pub fn new(sample_rate: u32, fft_size: usize, channels: usize, max_columns: usize) -> Self {
        assert!(
            max_columns > 0 && max_columns.is_multiple_of(2),
            "columns are merged in pairs"
        );
        Self {
            sample_rate,
            bins: fft_size / 2 + 1,
            fft_size,
            hop: fft_size / 4,
            max_columns,
            frames_per_column: 1,
            channels: (0..channels).map(|_| Channel::default()).collect(),
        }
    }

    #[must_use]
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    #[must_use]
    pub fn bins(&self) -> usize {
        self.bins
    }

    #[must_use]
    pub fn channels(&self) -> usize {
        self.channels.len()
    }

    /// Number of columns that are filled in the given channel.
    #[must_use]
    pub fn columns(&self, channel: usize) -> usize {
        self.channels[channel].powers.len() / self.bins
    }

    #[must_use]
    pub fn column(&self, channel: usize, column: usize) -> &[f32] {
        &self.channels[channel].powers[column * self.bins..(column + 1) * self.bins]
    }

    /// Width of one column in seconds.
    #[must_use]
    pub fn column_seconds(&self) -> f64 {
        self.frames_per_column as f64 * self.hop as f64 / f64::from(self.sample_rate)
    }

    /// Time at which the first column starts to be drawn, in seconds.
    ///
    /// A frame represents the signal around its centre.
    #[must_use]
    pub fn start_seconds(&self) -> f64 {
        (self.fft_size - self.hop) as f64 / 2.0 / f64::from(self.sample_rate)
    }

    /// Adds one FFT frame. All channels have to receive the same number of frames.
    ///
    /// # Panics
    /// If `power` does not have one value per bin.
    pub fn push(&mut self, channel: usize, frame: u64, power: &[f32]) {
        assert_eq!(power.len(), self.bins, "one value per bin");
        while frame / self.frames_per_column >= self.max_columns as u64 {
            self.merge_pairs();
        }
        let frames_per_column = self.frames_per_column;
        let target = &mut self.channels[channel];
        if target.last_count == 0 || target.last_count == frames_per_column {
            target.powers.extend_from_slice(power);
            target.last_count = 1;
            return;
        }
        target.last_count += 1;
        let weight = 1.0 / target.last_count as f32;
        let start = target.powers.len() - self.bins;
        for (mean, value) in target.powers[start..].iter_mut().zip(power) {
            *mean += (value - *mean) * weight;
        }
    }

    fn merge_pairs(&mut self) {
        let bins = self.bins;
        for channel in &mut self.channels {
            let columns = channel.powers.len() / bins;
            for target in 0..columns.div_ceil(2) {
                let first = target * 2;
                let has_second = first + 1 < columns;
                let is_last = target + 1 == columns.div_ceil(2);
                let full = self.frames_per_column as f32;
                let second_count = if first + 2 == columns {
                    channel.last_count as f32
                } else {
                    full
                };
                for bin in 0..bins {
                    let a = channel.powers[first * bins + bin];
                    channel.powers[target * bins + bin] = if has_second {
                        let b = channel.powers[(first + 1) * bins + bin];
                        (a * full + b * second_count) / (full + second_count)
                    } else {
                        a
                    };
                }
                if is_last && has_second {
                    channel.last_count += self.frames_per_column;
                }
            }
            channel.powers.truncate(columns.div_ceil(2) * bins);
        }
        self.frames_per_column *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_power_when_the_cache_is_full() {
        let mut cache = Spectrogram::new(1000, 4, 1, 4);
        for frame in 0..13_u64 {
            cache.push(0, frame, &[frame as f32; 3]);
        }
        // 13 frames need 4 frames per column: 0..4, 4..8, 8..12 and 12.
        assert_eq!(cache.columns(0), 4);
        let means: Vec<f32> = (0..4).map(|column| cache.column(0, column)[0]).collect();
        assert_eq!(means, [1.5, 5.5, 9.5, 12.0]);
        assert!((cache.column_seconds() - 0.004).abs() < 1e-9);
    }

    #[test]
    fn channels_stay_aligned_when_they_are_filled_in_turn() {
        let mut cache = Spectrogram::new(1000, 4, 2, 4);
        for block in 0..7_u64 {
            for channel in 0..2 {
                for frame in block * 3..block * 3 + 3 {
                    cache.push(channel, frame, &[frame as f32; 3]);
                }
            }
        }
        assert_eq!(cache.columns(0), cache.columns(1));
        for column in 0..cache.columns(0) {
            assert_eq!(cache.column(0, column), cache.column(1, column));
        }
        assert!((cache.column(0, 0)[0] - 3.5).abs() < 1e-5);
    }
}

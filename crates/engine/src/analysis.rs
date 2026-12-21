//! Runs a decoder through the FFT and fills the cache.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::decode::{DecodeError, Decoder};
use crate::spectrogram::Spectrogram;
use crate::stft::Stft;

pub const FFT_SIZE: usize = 4096;
const MAX_COLUMNS: usize = 4096;
const MIN_COLUMNS: usize = 256;

/// Result of a finished analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    /// Decoded length in samples per channel.
    pub frames: u64,
    pub skipped_packets: u64,
    pub cancelled: bool,
}

/// Creates an empty cache that fits the file.
#[must_use]
pub fn new_cache(decoder: &Decoder) -> Spectrogram {
    let info = decoder.info();
    // Files with many channels get fewer columns, so that memory stays limited.
    let columns = (MAX_COLUMNS * 2 / info.channels.next_power_of_two().max(2)).max(MIN_COLUMNS);
    Spectrogram::new(info.sample_rate, FFT_SIZE, info.channels, columns)
}

/// Locks the cache, even if another thread panicked while holding it.
pub fn lock(cache: &Mutex<Spectrogram>) -> MutexGuard<'_, Spectrogram> {
    cache.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Analyses the whole file. `progress` receives the number of decoded samples per channel.
pub fn analyse(
    decoder: &mut Decoder,
    cache: &Mutex<Spectrogram>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<Summary, DecodeError> {
    let channels = decoder.info().channels;
    let mut transforms: Vec<Stft> = (0..channels).map(|_| Stft::new(FFT_SIZE)).collect();
    let mut counts = vec![0_u64; channels];
    let mut planes = Vec::new();
    let mut frames = 0;

    while !cancel.load(Ordering::Relaxed) {
        if !decoder.next_block(&mut planes)? {
            let mut cache = lock(cache);
            for (channel, stft) in transforms.iter_mut().enumerate() {
                stft.finish(|power| {
                    cache.push(channel, counts[channel], power);
                    counts[channel] += 1;
                });
            }
            return if frames == 0 {
                Err(DecodeError::Damaged)
            } else {
                Ok(Summary {
                    frames,
                    skipped_packets: decoder.skipped_packets(),
                    cancelled: false,
                })
            };
        }
        frames += planes.first().map_or(0, Vec::len) as u64;
        {
            let mut cache = lock(cache);
            for (channel, (stft, samples)) in transforms.iter_mut().zip(&planes).enumerate() {
                stft.push(samples, |power| {
                    cache.push(channel, counts[channel], power);
                    counts[channel] += 1;
                });
            }
        }
        progress(frames);
    }
    Ok(Summary {
        frames,
        skipped_packets: decoder.skipped_packets(),
        cancelled: true,
    })
}

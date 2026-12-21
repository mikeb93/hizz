//! Helpers for all integration tests.
#![allow(dead_code)] // Not every test uses every helper.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use engine::analysis::{self, Settings, Summary};
use engine::decode::{AudioInfo, DecodeError, Decoder};
use engine::spectrogram::Spectrogram;

/// Path of a file from `npm run testdata`.
///
/// Tests are skipped if it is missing, unless `REQUIRE_TESTDATA` is set.
pub fn file(name: &str) -> Option<PathBuf> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../testdata/generated")
        .join(name);
    if path.exists() {
        return Some(path);
    }
    assert!(
        std::env::var_os("REQUIRE_TESTDATA").is_none(),
        "{name} is missing, run `npm run testdata`"
    );
    eprintln!("skipped, {name} is missing");
    None
}

pub struct Analysed {
    pub info: AudioInfo,
    pub cache: Spectrogram,
    pub summary: Summary,
}

pub fn analyse(path: &Path) -> Result<Analysed, DecodeError> {
    analyse_decoder(Decoder::open(path)?, Settings::default())
}

pub fn analyse_decoder(mut decoder: Decoder, settings: Settings) -> Result<Analysed, DecodeError> {
    let cache = Mutex::new(analysis::new_cache(decoder.info(), settings));
    let never = AtomicBool::new(false);
    let summary = analysis::analyse(&mut decoder, settings, &cache, &never, |_| {})?;
    Ok(Analysed {
        info: decoder.info().clone(),
        cache: cache.into_inner().unwrap(),
        summary,
    })
}

/// 16-bit WAV file in memory. Every channel is a function of the sample number.
pub fn wav(rate: u32, frames: u32, channels: &[&dyn Fn(u32) -> f64]) -> Vec<u8> {
    let block = channels.len() as u32 * 2;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + frames * block).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0");
    bytes.extend((channels.len() as u16).to_le_bytes());
    bytes.extend(rate.to_le_bytes());
    bytes.extend((rate * block).to_le_bytes());
    bytes.extend((block as u16).to_le_bytes());
    bytes.extend(b"\x10\0data");
    bytes.extend((frames * block).to_le_bytes());
    for frame in 0..frames {
        for channel in channels {
            let sample = (channel(frame) * 32767.0).round() as i16;
            bytes.extend(sample.to_le_bytes());
        }
    }
    bytes
}

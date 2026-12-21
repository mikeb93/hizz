//! Tests with files from `npm run testdata`.
//!
//! They are skipped if the files are missing, unless `REQUIRE_TESTDATA` is set.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use engine::analysis::{self, Summary};
use engine::decode::{AudioInfo, DecodeError, Decoder};
use engine::level::power_to_dbfs;
use engine::spectrogram::Spectrogram;

fn file(name: &str) -> Option<PathBuf> {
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

fn analyse(path: PathBuf) -> Result<(AudioInfo, Spectrogram, Summary), DecodeError> {
    let mut decoder = Decoder::open(&path)?;
    let cache = Mutex::new(analysis::new_cache(&decoder));
    let summary = analysis::analyse(&mut decoder, &cache, &AtomicBool::new(false), |_| {})?;
    Ok((decoder.info().clone(), cache.into_inner().unwrap(), summary))
}

/// Frequency and level of the loudest bin in the middle of the file.
fn peak(cache: &Spectrogram, channel: usize) -> (f64, f32) {
    let column = cache.column(channel, cache.columns(channel) / 2);
    let bin = (0..column.len())
        .max_by(|a, b| column[*a].total_cmp(&column[*b]))
        .unwrap();
    let hz = bin as f64 * f64::from(cache.sample_rate()) / 2.0 / (cache.bins() - 1) as f64;
    (hz, power_to_dbfs(column[bin]))
}

/// Between two bins a Hann window reads up to 1.42 dB too low.
fn assert_tone(cache: &Spectrogram, channel: usize, hz: f64, level: f32) {
    let (peak_hz, peak_level) = peak(cache, channel);
    let bin_width = f64::from(cache.sample_rate()) / analysis::FFT_SIZE as f64;
    assert!((peak_hz - hz).abs() <= bin_width, "{peak_hz} Hz");
    assert!(
        (level - 1.45..=level + 0.05).contains(&peak_level),
        "{peak_level} dBFS"
    );
}

#[test]
fn tone_has_the_right_frequency_and_level() {
    for (name, level) in [
        ("signal-sine-0dbfs.wav", 0.0),
        ("signal-sine-minus20dbfs.wav", -20.0),
    ] {
        let Some(path) = file(name) else { return };
        let (_, cache, summary) = analyse(path).unwrap();
        assert_tone(&cache, 0, 1000.0, level);
        assert_eq!(summary.frames, 96_000);
    }
}

#[test]
fn wav_and_flac_keep_channels_and_properties() {
    for rate in [44_100, 48_000, 96_000] {
        for bits in [16, 24] {
            for (layout, channels) in [("mono", 1), ("stereo", 2)] {
                for extension in ["wav", "flac"] {
                    let name = format!("format-{rate}-{bits}-{layout}.{extension}");
                    let Some(path) = file(&name) else { return };
                    let (info, cache, summary) = analyse(path).unwrap();
                    assert_eq!(info.sample_rate, rate, "{name}");
                    assert_eq!(info.channels, channels, "{name}");
                    assert_eq!(info.bits_per_sample, Some(bits), "{name}");
                    assert_eq!(info.expected_frames, Some(summary.frames), "{name}");
                    assert_eq!(summary.frames, u64::from(rate) * 2, "{name}");
                    for (channel, hz) in [1000.0, 3000.0].into_iter().take(channels).enumerate() {
                        assert_tone(&cache, channel, hz, -6.02);
                    }
                }
            }
        }
    }
}

#[test]
fn damaged_files_never_panic() {
    let Some(path) = file("broken-truncated.wav") else {
        return;
    };
    let (_, _, summary) = analyse(path).unwrap();
    assert!(summary.frames > 30_000 && summary.frames < 33_000);

    assert!(analyse(file("broken-empty.wav").unwrap()).is_err());
    assert!(analyse(file("broken-not-audio.flac").unwrap()).is_err());
    assert!(analyse(file("unsupported.wv").unwrap()).is_err());
    // Any result is fine, as long as it returns.
    let _ = analyse(file("broken-random.wav").unwrap());
}

#[test]
fn missing_files_are_reported() {
    let error = analyse(PathBuf::from("does-not-exist.wav")).err();
    assert_eq!(error, Some(DecodeError::NotFound));
}

#[test]
fn analysis_can_be_cancelled() {
    let Some(path) = file("signal-sweep.wav") else {
        return;
    };
    let mut decoder = Decoder::open(&path).unwrap();
    let cache = Mutex::new(analysis::new_cache(&decoder));
    let cancel = AtomicBool::new(false);
    let summary = analysis::analyse(&mut decoder, &cache, &cancel, |_| {
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    })
    .unwrap();
    assert!(summary.cancelled);
    assert!(summary.frames < 48_000);
}

//! Tests with files from `npm run testdata`.

mod common;

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use common::{analyse, file};
use engine::analysis::{self, Section, Settings};
use engine::decode::{DecodeError, Decoder};
use engine::level::code_to_dbfs;
use engine::render::{ChannelChoice, FrequencyScale, View, render};
use engine::spectrogram::Spectrogram;

/// Frequency and level of the loudest bin in the middle of the file.
fn peak(cache: &Spectrogram, channel: usize) -> (f64, f32) {
    let column = cache.column(channel, cache.columns(channel) / 2);
    let bin = (0..column.len()).max_by_key(|bin| column[*bin]).unwrap();
    let hz = bin as f64 * f64::from(cache.sample_rate()) / cache.layout().fft_size as f64;
    (hz, code_to_dbfs(column[bin]))
}

/// Between two bins a Hann window reads up to 1.42 dB too low.
fn assert_tone(name: &str, cache: &Spectrogram, channel: usize, hz: f64, level: f32) {
    let (peak_hz, peak_level) = peak(cache, channel);
    let bin_width = f64::from(cache.sample_rate()) / cache.layout().fft_size as f64;
    assert!((peak_hz - hz).abs() <= bin_width, "{name}: {peak_hz} Hz");
    assert!(
        (level - 1.5..=level + 0.1).contains(&peak_level),
        "{name}: {peak_level} dBFS"
    );
}

#[test]
fn tone_has_the_right_frequency_and_level() {
    for (name, level) in [
        ("signal-sine-0dbfs.wav", 0.0),
        ("signal-sine-minus20dbfs.wav", -20.0),
    ] {
        let Some(path) = file(name) else { return };
        let result = analyse(&path).unwrap();
        assert_tone(name, &result.cache, 0, 1000.0, level);
        assert_eq!(result.summary.frames, 96_000);
    }
}

/// Level of the tones in the files of a codec. The MP2 encoder of ffmpeg makes them slightly
/// louder, and its own decoder reads the same level.
fn encoded_level(codec: &str) -> f32 {
    if codec == "MP2" { -5.9 } else { -6.02 }
}

struct Format {
    suffix: &'static str,
    container: &'static str,
    codec: &'static str,
    /// Lossy formats have no bit depth and may add samples at the end.
    lossless: bool,
}

const FORMATS: [Format; 8] = [
    Format {
        suffix: ".wav",
        container: "WAV",
        codec: "PCM",
        lossless: true,
    },
    Format {
        suffix: ".aiff",
        container: "AIFF",
        codec: "PCM",
        lossless: true,
    },
    Format {
        suffix: ".flac",
        container: "FLAC",
        codec: "FLAC",
        lossless: true,
    },
    Format {
        suffix: "-alac.m4a",
        container: "MP4",
        codec: "ALAC",
        lossless: true,
    },
    Format {
        suffix: "-vorbis.ogg",
        container: "Ogg",
        codec: "Vorbis",
        lossless: false,
    },
    Format {
        suffix: ".mp2",
        container: "MP2",
        codec: "MP2",
        lossless: false,
    },
    Format {
        suffix: ".mp3",
        container: "MP3",
        codec: "MP3",
        lossless: false,
    },
    Format {
        suffix: ".opus",
        container: "Ogg",
        codec: "Opus",
        lossless: false,
    },
];

#[test]
fn every_format_keeps_channels_and_properties() {
    for format in &FORMATS {
        for rate in [44_100, 48_000, 96_000] {
            // MP2 and MP3 end at 48 kHz. Opus files are always 48 kHz.
            if (["MP2", "MP3"].contains(&format.codec) && rate > 48_000)
                || (format.codec == "Opus" && rate != 48_000)
            {
                continue;
            }
            for (layout, channels) in [("mono", 1), ("stereo", 2)] {
                let depths: &[Option<u32>] = if format.lossless {
                    &[Some(16), Some(24)]
                } else {
                    &[None]
                };
                for bits in depths {
                    let depth = bits.map_or(String::new(), |bits| format!("{bits}-"));
                    let name = format!("format-{rate}-{depth}{layout}{}", format.suffix);
                    let Some(path) = file(&name) else { continue };
                    let result = analyse(&path).unwrap();
                    let info = &result.info;
                    assert_eq!(info.container, format.container, "{name}");
                    assert_eq!(info.codec, format.codec, "{name}");
                    assert_eq!(info.sample_rate, rate, "{name}");
                    assert_eq!(info.channels, channels, "{name}");
                    assert_eq!(info.bits_per_sample, *bits, "{name}");
                    assert_eq!(result.summary.skipped_packets, 0, "{name}");
                    let frames = result.summary.frames;
                    let added = frames as i64 - i64::from(rate) * 2;
                    if format.lossless {
                        assert_eq!(added, 0, "{name}");
                        assert_eq!(info.expected_frames, Some(frames), "{name}");
                    } else {
                        assert!((0..3000).contains(&added), "{name}: {added}");
                    }
                    for (channel, hz) in [1000.0, 3000.0].into_iter().take(channels).enumerate() {
                        assert_tone(
                            &name,
                            &result.cache,
                            channel,
                            hz,
                            encoded_level(format.codec),
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn matroska_keeps_channels_and_properties() {
    for (name, codec, bits) in [
        ("format-pcm.mka", "PCM", Some(24)),
        ("format-flac.mka", "FLAC", Some(24)),
        ("format-alac.mka", "ALAC", Some(24)),
        ("format-mp2.mka", "MP2", None),
        ("format-mp3.mka", "MP3", None),
        ("format-vorbis.mka", "Vorbis", None),
        ("format-opus.mka", "Opus", None),
    ] {
        let Some(path) = file(name) else { continue };
        let result = analyse(&path).unwrap();
        let info = &result.info;
        assert_eq!((info.container, info.codec), ("Matroska", codec), "{name}");
        assert_eq!((info.sample_rate, info.channels), (48_000, 2), "{name}");
        assert_eq!(info.bits_per_sample, bits, "{name}");
        assert_eq!(result.summary.skipped_packets, 0, "{name}");
        let frames = result.summary.frames as i64;
        let allowed = if bits.is_some() { 0..1 } else { 0..3000 };
        assert!(allowed.contains(&(frames - 96_000)), "{name}: {frames}");
        let expected = info.expected_frames.unwrap() as i64;
        assert!((expected - frames).abs() < 3000, "{name}: {expected}");
        for (channel, hz) in [(0, 1000.0), (1, 3000.0)] {
            assert_tone(name, &result.cache, channel, hz, encoded_level(codec));
        }
    }
}

#[test]
fn bit_rate_is_measured() {
    let Some(path) = file("format-44100-16-stereo.wav") else {
        return;
    };
    assert_eq!(analyse(&path).unwrap().summary.bits_per_second, 1_411_200);
    let mp3 = analyse(&file("format-44100-stereo.mp3").unwrap()).unwrap();
    assert!((190_000..200_000).contains(&mp3.summary.bits_per_second));
}

/// First sample of the tone in each part of a file.
fn tone_starts(path: &Path) -> Vec<usize> {
    let mut samples = Vec::new();
    let mut planes = Vec::new();
    let mut decoder = Decoder::open(path).unwrap();
    while decoder.next_block(&mut planes).unwrap() {
        samples.extend_from_slice(&planes[0]);
    }
    assert_eq!(decoder.skipped_packets(), 0);
    let is_loud = |part: &[f32]| part.iter().any(|sample| sample.abs() > 0.25);
    // Quiet for 10 ms, then loud.
    (480..samples.len())
        .filter(|index| samples[*index].abs() > 0.25 && !is_loud(&samples[index - 480..*index]))
        .collect()
}

#[test]
fn the_time_axis_starts_where_the_audio_starts() {
    for name in [
        "start.wav",
        "start.mp3",
        "start-vorbis.ogg",
        "start-1.opus",
        "start-vorbis.mka",
        "start-opus.mka",
    ] {
        let Some(path) = file(name) else { continue };
        let starts = tone_starts(&path);
        assert_eq!(starts.len(), 1, "{name}: {starts:?}");
        assert!(starts[0].abs_diff(48_000) < 20, "{name}: {starts:?}");
    }
}

#[test]
fn joined_recordings_are_shown_completely() {
    let Some(path) = file("start-joined.opus") else {
        return;
    };
    let starts = tone_starts(&path);
    assert_eq!(starts.len(), 2, "{starts:?}");
    assert!(starts[0].abs_diff(48_000) < 20, "{starts:?}");
    assert!(starts[1].abs_diff(3 * 48_000) < 20, "{starts:?}");
    // A section in the second recording shows the same as the overview.
    let overview = analyse(&path).unwrap().cache;
    let view = View {
        channel: ChannelChoice::Single(0),
        width: 300,
        height: 100,
        time: (2.8, 3.2),
        frequency: (0.0, 2000.0),
        scale: FrequencyScale::Linear,
        level: (-60.0, 0.0),
    };
    let section = Section::plan(&overview, &view).unwrap();
    let never = AtomicBool::new(false);
    let detail = analysis::analyse_section(&path, Settings::default(), section, &never).unwrap();
    let pixels = render(&overview, detail.as_ref(), &view).unwrap();
    let level = |x: usize| pixels[50 * 300 + x];
    assert!(
        level(20) < 60 && level(280) > 180,
        "{} {}",
        level(20),
        level(280)
    );
}

#[test]
fn jumping_ends_up_at_the_right_position() {
    for (name, tolerance) in [
        ("signal-sweep.wav", 0.0),
        ("sweep.aiff", 0.0),
        ("sweep.flac", 0.0),
        ("sweep-alac.m4a", 0.0),
        ("sweep-vorbis.ogg", 1e-4),
        ("sweep.mp2", 1e-4),
        ("sweep.mp3", 1e-4),
        ("sweep.opus", 2e-2),
        ("sweep-flac.mka", 0.0),
        ("sweep-vorbis.mka", 1e-4),
        ("sweep-mp2.mka", 1e-4),
        ("sweep-mp3.mka", 1e-4),
        ("sweep-opus.mka", 2e-2),
    ] {
        let Some(path) = file(name) else { return };
        let mut planes = Vec::new();
        let mut expected = Vec::new();
        let mut decoder = Decoder::open(&path).unwrap();
        while decoder.next_block(&mut planes).unwrap() {
            expected.extend_from_slice(&planes[0]);
        }
        for target in [100_usize, 30_000, 100_001, 200_000] {
            let mut decoder = Decoder::open(&path).unwrap();
            decoder.seek(target as u64).unwrap();
            let mut checked = 0;
            while checked < 20_000 && decoder.next_block(&mut planes).unwrap() {
                let end = decoder.position() as usize;
                let start = end - planes[0].len();
                assert!(checked > 0 || start <= target, "{name}: {start} > {target}");
                for (index, sample) in (start..end).zip(&planes[0]).filter(|(i, _)| *i >= target) {
                    let error = (sample - expected[index]).abs();
                    assert!(
                        error <= tolerance,
                        "{name}: sample {index} is off by {error}"
                    );
                    checked += 1;
                }
            }
            assert!(
                checked >= 20_000,
                "{name}: only {checked} samples after {target}"
            );
        }
    }
}

#[test]
fn sections_show_the_same_as_the_overview() {
    let never = AtomicBool::new(false);
    for name in ["signal-sweep.wav", "sweep.flac", "sweep.mp3", "sweep.opus"] {
        let Some(path) = file(name) else { return };
        let overview = analyse(&path).unwrap().cache;
        for time in [(0.0, 0.5), (2.2, 2.4), (4.5, 5.0)] {
            let view = View {
                channel: ChannelChoice::Single(0),
                width: 300,
                height: 100,
                time,
                frequency: (0.0, 24_000.0),
                scale: FrequencyScale::Linear,
                level: (-80.0, 0.0),
            };
            let section = Section::plan(&overview, &view).unwrap();
            assert!(section.replaces(&section));
            let detail =
                analysis::analyse_section(&path, Settings::default(), section, &never).unwrap();
            let detail = detail.unwrap();
            let (from, to) = detail.covered();
            assert!(
                from <= time.0 && to >= time.1.min(overview.covered().1),
                "{name}"
            );
            // The brightest row follows the sweep in both images.
            let brightest = |pixels: &[u8], x: usize| {
                (0..100).max_by_key(|y| pixels[y * 300 + x]).unwrap() as i64
            };
            let coarse = render(&overview, None, &view).unwrap();
            let fine = render(&overview, Some(&detail), &view).unwrap();
            assert!(fine != coarse, "{name}: section is not used");
            for x in 0..300 {
                let distance = brightest(&coarse, x) - brightest(&fine, x);
                assert!(
                    distance.abs() <= 3,
                    "{name} {time:?}: {distance} rows at {x}"
                );
            }
        }
    }
}

#[test]
fn problems_are_told_apart() {
    let unsupported = |name: &str| DecodeError::Unsupported(Some(name.to_owned()));
    for (name, expected) in [
        ("broken-empty.wav", DecodeError::Unsupported(None)),
        ("broken-not-audio.flac", DecodeError::Unsupported(None)),
        ("unsupported.wv", unsupported("WavPack")),
        ("unsupported-ac3.mp4", unsupported("AC-3")),
        ("unsupported-aac.m4a", unsupported("AAC")),
        ("unsupported-aac.aac", unsupported("AAC")),
        ("unsupported-aac.mka", unsupported("AAC")),
        ("unsupported-ac3.mka", unsupported("AC-3")),
        (
            "unsupported-surround.opus",
            unsupported("Opus with 6 channels"),
        ),
        ("no-audio.mp4", DecodeError::NoAudioTrack),
    ] {
        let Some(path) = file(name) else { return };
        assert_eq!(analyse(&path).err(), Some(expected), "{name}");
    }
    let missing = analyse("does-not-exist.wav".as_ref()).err();
    assert_eq!(missing, Some(DecodeError::NotFound));
}

#[test]
fn truncated_files_show_what_is_left() {
    let Some(path) = file("broken-truncated.wav") else {
        return;
    };
    let frames = analyse(&path).unwrap().summary.frames;
    assert!((30_000..33_000).contains(&frames));
}

#[test]
fn analysis_can_be_cancelled() {
    let Some(path) = file("signal-sweep.wav") else {
        return;
    };
    let mut decoder = Decoder::open(&path).unwrap();
    let settings = Settings::default();
    let cache = Mutex::new(analysis::new_cache(decoder.info(), settings));
    let cancel = AtomicBool::new(false);
    let summary = analysis::analyse(&mut decoder, settings, &cache, &cancel, |_| {
        cancel.store(true, Ordering::Relaxed);
    })
    .unwrap();
    assert!(summary.cancelled);
    assert!(summary.frames < 48_000);
}

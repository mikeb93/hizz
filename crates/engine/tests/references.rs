//! Compares rendered images with checked-in references.
//!
//! After an intended change: `UPDATE_REFERENCES=1 cargo test -p engine --test references`,
//! then look at the images before committing them.

mod common;

use std::f64::consts::TAU;
use std::path::PathBuf;

use common::{analyse_decoder, wav};
use engine::analysis::Settings;
use engine::decode::Decoder;
use engine::render::{ChannelChoice, FrequencyScale, View, render};
use engine::stft::Window;

const WIDTH: usize = 240;
const HEIGHT: usize = 120;
/// Processors round differently, so neighbouring colours are fine.
const TOLERANCE: u8 = 2;

fn compare(name: &str, settings: Settings, channel: ChannelChoice, time: (f64, f64)) {
    let rate = 16_000;
    let seconds = |frame: u32| f64::from(frame) / f64::from(rate);
    // Left: a tone that rises from 0 to 8 kHz. Right: a steady tone with a click.
    let rising = |frame: u32| 0.5 * (TAU * 1000.0 * seconds(frame).powi(2)).sin();
    let steady = |frame: u32| {
        let click = if frame == rate * 2 { 0.9 } else { 0.0 };
        0.05 * (TAU * 3000.0 * seconds(frame)).sin() + click
    };
    let bytes = wav(rate, rate * 4, &[&rising, &steady]);
    let decoder = Decoder::from_bytes(bytes.into()).unwrap();
    let cache = analyse_decoder(decoder, settings).unwrap().cache;
    let view = View {
        channel,
        width: WIDTH,
        height: HEIGHT,
        time,
        frequency: (0.0, 8000.0),
        scale: FrequencyScale::Linear,
        level: (-110.0, 0.0),
    };
    let pixels = render(&cache, None, &view).unwrap();

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/references")
        .join(format!("{name}.pgm"));
    let header = format!("P5 {WIDTH} {HEIGHT} 255\n");
    if std::env::var_os("UPDATE_REFERENCES").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, [header.as_bytes(), &pixels].concat()).unwrap();
        return;
    }
    let reference = std::fs::read(&path).unwrap();
    let reference = reference.strip_prefix(header.as_bytes()).unwrap();
    assert_eq!(reference.len(), pixels.len());
    let different = pixels
        .iter()
        .zip(reference)
        .filter(|(a, b)| a.abs_diff(**b) > TOLERANCE)
        .count();
    assert_eq!(different, 0, "{name}: {different} pixels differ");
}

#[test]
fn default_settings() {
    compare(
        "left",
        Settings::default(),
        ChannelChoice::Single(0),
        (0.0, 4.0),
    );
    compare(
        "right",
        Settings::default(),
        ChannelChoice::Single(1),
        (0.0, 4.0),
    );
}

#[test]
fn average_with_other_settings() {
    let settings = Settings::new(512, Window::BlackmanHarris).unwrap();
    compare("average", settings, ChannelChoice::Average, (0.0, 4.0));
}

#[test]
fn part_of_the_file() {
    let settings = Settings::new(1024, Window::Hamming).unwrap();
    compare("zoomed", settings, ChannelChoice::Average, (1.8, 2.3));
}

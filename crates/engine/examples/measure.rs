//! Measures analysis and rendering:
//! `cargo run --release --example measure -- <file> [fft size]`

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use engine::analysis::{self, Section, Settings};
use engine::colormap::Colormap;
use engine::decode::Decoder;
use engine::render::{ChannelChoice, FrequencyScale, View, encode, render};
use engine::stft::Window;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("usage: measure <file>")?;
    let path = Path::new(&path);
    let fft_size = std::env::args()
        .nth(2)
        .map_or(Ok(4096), |size| size.parse())?;
    let settings = Settings::new(fft_size, Window::Hann).ok_or("invalid FFT size")?;
    let never = AtomicBool::new(false);

    let start = Instant::now();
    let mut decoder = Decoder::open(path)?;
    let cache = Mutex::new(analysis::new_cache(decoder.info(), settings));
    let mut first_block = None;
    let summary = analysis::analyse(&mut decoder, settings, &cache, &never, |_| {
        first_block.get_or_insert_with(|| start.elapsed());
    })?;
    let total = start.elapsed();
    let seconds = summary.frames as f64 / f64::from(decoder.info().sample_rate);
    println!(
        "audio {seconds:.1} s, first block {:.1?}, analysis {total:.1?}",
        first_block.unwrap_or_default()
    );

    let cache = analysis::lock(&cache);
    let view = |width, height, time| View {
        channel: ChannelChoice::Single(0),
        width,
        height,
        time,
        frequency: (0.0, f64::from(cache.sample_rate()) / 2.0),
        scale: FrequencyScale::Linear,
        level: (-110.0, 0.0),
    };
    for (width, height) in [(1200, 600), (2400, 1200), (3840, 2160)] {
        let mut times: Vec<_> = (0..20)
            .map(|_| {
                let start = Instant::now();
                let pixels = render(&cache, None, &view(width, height, (0.0, seconds)));
                pixels.map(|pixels| encode(&Colormap::Inferno.palette(), &pixels).len());
                start.elapsed()
            })
            .collect();
        times.sort();
        println!(
            "render {width}x{height}: median {:.1?}, max {:.1?}",
            times[10], times[19]
        );
    }

    for part in [0.1, 0.01, 0.0001] {
        let from = seconds * 0.9;
        let zoomed = view(2400, 600, (from, from + seconds * part));
        let Some(section) = Section::plan(&cache, &zoomed) else {
            println!("zoom to {part}: not needed");
            continue;
        };
        let start = Instant::now();
        let detail = analysis::analyse_section(path, settings, section, &never)?;
        println!("zoom to {part}: {:.1?}", start.elapsed());
        assert!(render(&cache, detail.as_ref(), &zoomed).is_some());
    }
    Ok(())
}

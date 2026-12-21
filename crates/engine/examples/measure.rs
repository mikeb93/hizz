//! Measures analysis and rendering: `cargo run --release --example measure -- <file>`

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use engine::analysis;
use engine::decode::Decoder;
use engine::render::{View, render};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("usage: measure <file>")?;
    let start = Instant::now();
    let mut decoder = Decoder::open(Path::new(&path))?;
    let cache = Mutex::new(analysis::new_cache(&decoder));
    let mut first_block = None;
    let summary = analysis::analyse(&mut decoder, &cache, &AtomicBool::new(false), |_| {
        first_block.get_or_insert_with(|| start.elapsed());
    })?;
    let total = start.elapsed();
    let seconds = summary.frames as f64 / f64::from(decoder.info().sample_rate);
    println!("audio {seconds:.1} s, first block {first_block:.1?}, analysis {total:.1?}");

    let cache = analysis::lock(&cache);
    for (width, height) in [(1200, 600), (2400, 1200), (3840, 2160)] {
        let view = View {
            channel: 0,
            width,
            height,
            time: (0.0, seconds),
            frequency: (0.0, f64::from(cache.sample_rate()) / 2.0),
            level: (-110.0, 0.0),
        };
        let start = Instant::now();
        let pixels = render(&cache, &view).ok_or("invalid view")?;
        println!(
            "render {width}x{height}: {:.1?}, {} bytes",
            start.elapsed(),
            pixels.len()
        );
    }
    Ok(())
}

//! Damaged files must never crash the application or keep it busy forever.

mod common;

use std::time::{Duration, Instant};

use common::{analyse_decoder, file};
use engine::analysis::Settings;
use engine::decode::{DecodeError, Decoder};

const FILES: [&str; 11] = [
    "signal-sweep.wav",
    "sweep.aiff",
    "sweep.flac",
    "sweep-alac.m4a",
    "sweep-vorbis.ogg",
    "sweep.mp2",
    "sweep.mp3",
    "sweep.opus",
    "sweep-flac.mka",
    "sweep-vorbis.mka",
    "sweep-opus.mka",
];
const VARIANTS: u64 = 200;

/// Small random number generator, so that every run is the same.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

fn check(name: &str, bytes: Vec<u8>) -> Result<u64, DecodeError> {
    let start = Instant::now();
    let result = Decoder::from_bytes(bytes.into())
        .and_then(|decoder| analyse_decoder(decoder, Settings::default()))
        .map(|result| result.summary.frames);
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "{name} takes too long"
    );
    result
}

/// Runs a test for every file at the same time.
fn for_every_file(test: impl Fn(&str, Vec<u8>) + Sync) {
    std::thread::scope(|scope| {
        for name in FILES {
            let Some(path) = file(name) else { return };
            let test = &test;
            scope.spawn(move || test(name, std::fs::read(path).unwrap()));
        }
    });
}

#[test]
fn random_changes_anywhere() {
    for_every_file(|name, original| {
        for seed in 1..=VARIANTS {
            let mut random = Random(seed);
            let mut bytes = original.clone();
            for _ in 0..1 + random.below(200) {
                let position = random.below(bytes.len());
                bytes[position] = random.below(256) as u8;
            }
            // Any result is fine, as long as there is one.
            let _ = check(name, bytes);
        }
    });
}

#[test]
fn random_changes_in_the_header() {
    for_every_file(|name, original| {
        for seed in 1..=VARIANTS {
            let mut random = Random(seed);
            let mut bytes = original.clone();
            // MP4 files from ffmpeg have their header at the end.
            let offset = if name.ends_with("m4a") {
                bytes.len() - 1200
            } else {
                0
            };
            for _ in 0..1 + random.below(4) {
                bytes[offset + random.below(200)] = random.below(256) as u8;
            }
            let _ = check(name, bytes);
        }
    });
}

#[test]
fn truncated_anywhere() {
    for_every_file(|name, original| {
        for part in 0..20 {
            let length = original.len() * part / 20;
            let result = check(name, original[..length].to_vec());
            // Everything but MP4 can be read up to the end that is left. Ogg stores about
            // one second in a page, and only whole pages can be read.
            if part >= 8 && !name.ends_with("m4a") {
                assert!(result.is_ok_and(|frames| frames > 0), "{name}: {part}/20");
            }
        }
    });
}

#[test]
fn damage_does_not_move_the_rest() {
    for_every_file(|name, original| {
        let intact = check(name, original.clone()).unwrap();
        let mut bytes = original;
        let middle = bytes.len() / 2;
        bytes[middle..middle + 300].fill(0x55);
        let damaged = check(name, bytes).unwrap();
        let difference = intact.abs_diff(damaged);
        // At most one packet.
        assert!(difference <= 4608, "{name}: {intact} and {damaged} samples");
    });
}

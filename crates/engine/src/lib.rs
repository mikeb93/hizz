//! Audio analysis: decoding, FFT, caching, colouring and export.
//!
//! This crate must not depend on Tauri, so it can be tested on its own.

pub mod analysis;
pub mod colormap;
pub mod decode;
mod identify;
pub mod level;
mod matroska;
mod mp4;
mod packets;
pub mod render;
pub mod spectrogram;
pub mod stft;
mod workers;

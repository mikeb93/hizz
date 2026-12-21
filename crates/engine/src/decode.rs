//! Streaming decoder on top of Symphonia.

use std::fmt;
use std::fs::File;
use std::io::ErrorKind;
use std::path::Path;

use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;

/// Why a file could not be opened or read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    NotFound,
    PermissionDenied,
    Unsupported,
    NoAudioTrack,
    Damaged,
    Io,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "file not found",
            Self::PermissionDenied => "permission denied",
            Self::Unsupported => "unsupported format",
            Self::NoAudioTrack => "no audio track",
            Self::Damaged => "damaged file",
            Self::Io => "read error",
        })
    }
}

impl std::error::Error for DecodeError {}

impl From<std::io::Error> for DecodeError {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            ErrorKind::NotFound => Self::NotFound,
            ErrorKind::PermissionDenied => Self::PermissionDenied,
            ErrorKind::UnexpectedEof => Self::Damaged,
            _ => Self::Io,
        }
    }
}

impl From<SymphoniaError> for DecodeError {
    fn from(error: SymphoniaError) -> Self {
        match error {
            SymphoniaError::IoError(error) => error.into(),
            SymphoniaError::Unsupported(_) => Self::Unsupported,
            _ => Self::Damaged,
        }
    }
}

/// Properties of the audio track. Unknown values are `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioInfo {
    pub codec: &'static str,
    pub sample_rate: u32,
    pub channels: usize,
    pub bits_per_sample: Option<u32>,
    /// Length according to the file header. It can differ from the decoded length.
    pub expected_frames: Option<u64>,
}

/// Decodes one audio track block by block.
pub struct Decoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    info: AudioInfo,
    skipped_packets: u64,
}

impl Decoder {
    /// Opens a file. The format is detected from the content; the extension is only a hint.
    pub fn open(path: &Path) -> Result<Self, DecodeError> {
        let file = File::open(path)?;
        if !file.metadata()?.is_file() {
            return Err(DecodeError::Unsupported);
        }
        let extension = path.extension().and_then(|extension| extension.to_str());
        Self::from_source(Box::new(file), extension)
    }

    pub fn from_source(
        source: Box<dyn MediaSource>,
        extension: Option<&str>,
    ) -> Result<Self, DecodeError> {
        let mut hint = Hint::new();
        if let Some(extension) = extension {
            hint.with_extension(extension);
        }
        let stream = MediaSourceStream::new(source, MediaSourceStreamOptions::default());
        // Every failure to recognise the container means that we cannot read this file.
        let format = symphonia::default::get_probe()
            .probe(
                &hint,
                stream,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|error| match DecodeError::from(error) {
                DecodeError::Damaged => DecodeError::Unsupported,
                other => other,
            })?;

        let track = format
            .default_track(TrackType::Audio)
            .ok_or(DecodeError::NoAudioTrack)?;
        let Some(CodecParameters::Audio(params)) = &track.codec_params else {
            return Err(DecodeError::NoAudioTrack);
        };
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())?;

        let sample_rate = params.sample_rate.filter(|rate| *rate > 0);
        let channels = params.channels.as_ref().map(|channels| channels.count());
        let (Some(sample_rate), Some(channels @ 1..)) = (sample_rate, channels) else {
            return Err(DecodeError::Damaged);
        };
        let info = AudioInfo {
            codec: decoder.codec_info().short_name,
            sample_rate,
            channels,
            bits_per_sample: params.bits_per_sample,
            expected_frames: track.num_frames.filter(|frames| *frames > 0),
        };
        Ok(Self {
            track_id: track.id,
            format,
            decoder,
            info,
            skipped_packets: 0,
        })
    }

    #[must_use]
    pub fn info(&self) -> &AudioInfo {
        &self.info
    }

    /// Number of packets that were damaged and left out.
    #[must_use]
    pub fn skipped_packets(&self) -> u64 {
        self.skipped_packets
    }

    /// Decodes the next block into one buffer per channel.
    ///
    /// Returns `false` at the end of the file. A truncated file ends early, so
    /// everything before the damage can still be shown.
    pub fn next_block(&mut self, planes: &mut Vec<Vec<f32>>) -> Result<bool, DecodeError> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => return Ok(false),
                Err(SymphoniaError::IoError(error)) if error.kind() != ErrorKind::UnexpectedEof => {
                    return Err(error.into());
                }
                Err(_) => {
                    self.skipped_packets += 1;
                    return Ok(false);
                }
            };
            if packet.track_id != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(buffer) => {
                    let same_layout = buffer.spec().channels().count() == self.info.channels
                        && buffer.spec().rate() == self.info.sample_rate;
                    if !same_layout {
                        self.skipped_packets += 1;
                        continue;
                    }
                    if buffer.frames() == 0 {
                        continue;
                    }
                    buffer.copy_to_vecs_planar(planes);
                    return Ok(true);
                }
                Err(_) => self.skipped_packets += 1,
            }
        }
    }
}

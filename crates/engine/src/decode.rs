//! Streaming decoder on top of Symphonia.

use std::fmt;
use std::fs::File;
use std::io::{Cursor, ErrorKind, Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, LazyLock};

use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::well_known::profiles::{
    CODEC_PROFILE_AAC_HE, CODEC_PROFILE_AAC_HE_V2,
};
use symphonia::core::codecs::audio::well_known::{CODEC_ID_AAC, CODEC_ID_ALAC};
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::packet::Packet;
use symphonia::core::units::{TimeBase, Timestamp};
use symphonia_adapter_libopus::OpusDecoder;

use crate::identify;

/// Files with more channels are most likely damaged and would need too much memory.
const MAX_CHANNELS: usize = 32;
/// Damaged parts are replaced by silence, at most this many seconds at once.
/// Longer gaps are more likely a wrong time stamp than missing audio.
const MAX_GAP_SECONDS: i64 = 30;
/// Longest block of silence that is returned at once.
const SILENCE_BLOCK: u64 = 1 << 16;
/// Lossy decoders need a moment after a jump until their output is right.
const WARM_UP_SECONDS: f64 = 0.25;

/// Why a file could not be opened or read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    NotFound,
    PermissionDenied,
    /// Contains the name of the format, if it was recognised.
    Unsupported(Option<String>),
    /// Copy-protected (DRM).
    Protected,
    NoAudioTrack,
    Damaged,
    Io,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "file not found",
            Self::PermissionDenied => "permission denied",
            Self::Unsupported(None) => "unsupported format",
            Self::Unsupported(Some(name)) => return write!(f, "unsupported format: {name}"),
            Self::Protected => "copy-protected file",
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
            SymphoniaError::Unsupported(_) => Self::Unsupported(None),
            _ => Self::Damaged,
        }
    }
}

/// Properties of the audio track. Unknown values are `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioInfo {
    pub container: &'static str,
    pub codec: &'static str,
    pub sample_rate: u32,
    pub channels: usize,
    /// Only for formats that store samples without loss.
    pub bits_per_sample: Option<u32>,
    /// Length according to the file header. It can differ from the decoded length.
    pub expected_frames: Option<u64>,
}

/// Decodes one audio track block by block.
pub struct Decoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    /// Time stamps show whether packets are missing.
    detects_gaps: bool,
    info: AudioInfo,
    /// Difference between time stamps and decoded samples, for example because the
    /// encoder added samples at the beginning.
    offset: i64,
    /// Samples per channel returned so far. Unknown right after a jump.
    position: Option<u64>,
    silence: u64,
    /// Decoded block that waits until the silence before it has been returned.
    held: Option<Vec<Vec<f32>>>,
    skipped_packets: u64,
    packet_bytes: u64,
}

impl Decoder {
    /// Opens a file. The format is detected from the content; the extension is only a hint.
    pub fn open(path: &Path) -> Result<Self, DecodeError> {
        let mut file = File::open(path)?;
        if !file.metadata()?.is_file() {
            return Err(DecodeError::Unsupported(None));
        }
        let extension = path.extension().and_then(|extension| extension.to_str());
        let open = || Ok(Box::new(File::open(path)?) as Box<dyn MediaSource>);
        Self::from_source(open, extension).map_err(|error| match error {
            DecodeError::Unsupported(None) | DecodeError::Damaged => identify::explain(&mut file),
            // The reader does not list tracks it cannot read.
            DecodeError::NoAudioTrack => match identify::explain(&mut file) {
                reason @ (DecodeError::Protected | DecodeError::Unsupported(Some(_))) => reason,
                _ => DecodeError::NoAudioTrack,
            },
            other => other,
        })
    }

    /// Opens a file that is already in memory.
    pub fn from_bytes(bytes: Arc<[u8]>) -> Result<Self, DecodeError> {
        Self::from_source(|| Ok(Box::new(Cursor::new(Arc::clone(&bytes)))), None)
    }

    fn from_source(
        open: impl Fn() -> Result<Box<dyn MediaSource>, DecodeError>,
        extension: Option<&str>,
    ) -> Result<Self, DecodeError> {
        let read = |source| guarded(|| Self::from_format(probe(source, extension)));
        match read(open()?) {
            // Some readers look at the end of the file first and give up if it is missing.
            // Without the ability to jump they read whatever is there.
            Err(DecodeError::Damaged) => read(Box::new(Unseekable(open()?))),
            result => result,
        }
    }

    fn from_format(
        format: Result<Box<dyn FormatReader>, DecodeError>,
    ) -> Result<Self, DecodeError> {
        let format = format?;
        let (container, detects_gaps) = match format.format_info().short_name {
            "wave" => ("WAV", false),
            "aiff" => ("AIFF", false),
            "flac" => ("FLAC", true),
            "ogg" => ("Ogg", true),
            "mp3" => ("MP3", false),
            "isomp4" => ("MP4", false),
            // Without a container nothing tells HE-AAC from AAC-LC.
            "aac" => return Err(DecodeError::Unsupported(Some("raw AAC".to_owned()))),
            _ => return Err(DecodeError::Unsupported(None)),
        };

        let track = format
            .default_track(TrackType::Audio)
            .ok_or(DecodeError::NoAudioTrack)?;
        let Some(CodecParameters::Audio(params)) = &track.codec_params else {
            return Err(DecodeError::NoAudioTrack);
        };
        let decoder = make_decoder(params)?;

        // MP4 headers cannot store rates above 65 kHz, the decoder knows better.
        let sample_rate = decoder.codec_params().sample_rate.or(params.sample_rate);
        let sample_rate = sample_rate.filter(|rate| *rate > 0);
        // HE-AAC announces the full rate, but the part we can decode has only half of it.
        if params.codec == CODEC_ID_AAC
            && params
                .sample_rate
                .is_some_and(|full| Some(full / 2) == sample_rate)
        {
            return Err(DecodeError::Unsupported(Some("HE-AAC".to_owned())));
        }
        let channels = params.channels.as_ref().map(|channels| channels.count());
        let (Some(sample_rate), Some(channels @ 1..)) = (sample_rate, channels) else {
            return Err(DecodeError::Damaged);
        };
        if channels > MAX_CHANNELS {
            return Err(DecodeError::Unsupported(Some(format!(
                "{channels} channels"
            ))));
        }
        let info = AudioInfo {
            container,
            codec: codec_name(decoder.codec_info().short_name),
            sample_rate,
            channels,
            bits_per_sample: bit_depth(params),
            expected_frames: None,
        };
        let duration = track.duration.map(|duration| duration.get() as i64);
        let num_frames = track.num_frames;
        let mut decoder = Self {
            track_id: track.id,
            time_base: track.time_base,
            detects_gaps,
            format,
            decoder,
            info,
            offset: 0,
            position: Some(0),
            silence: 0,
            held: None,
            skipped_packets: 0,
            packet_bytes: 0,
        };
        decoder.info.expected_frames = duration
            .map(|ticks| decoder.to_frames(ticks) as u64)
            .or(num_frames)
            .filter(|frames| *frames > 0);
        decoder.read_first_block()?;
        Ok(decoder)
    }

    #[must_use]
    pub fn info(&self) -> &AudioInfo {
        &self.info
    }

    /// Number of damaged packets. They are replaced by silence if their length is known.
    #[must_use]
    pub fn skipped_packets(&self) -> u64 {
        self.skipped_packets
    }

    /// Size of all packets read so far, without the container around them.
    #[must_use]
    pub fn packet_bytes(&self) -> u64 {
        self.packet_bytes
    }

    /// Position after the last returned block in samples per channel.
    #[must_use]
    pub fn position(&self) -> u64 {
        self.position.unwrap_or(0)
    }

    /// Decodes the next block into one buffer per channel.
    ///
    /// Returns `false` at the end of the file. A truncated file ends early, so
    /// everything before the damage can still be shown.
    pub fn next_block(&mut self, planes: &mut Vec<Vec<f32>>) -> Result<bool, DecodeError> {
        loop {
            if self.silence > 0 {
                let frames = self.silence.min(SILENCE_BLOCK);
                self.silence -= frames;
                planes.resize_with(self.info.channels, Vec::new);
                for plane in planes.iter_mut() {
                    plane.clear();
                    plane.resize(frames as usize, 0.0);
                }
                self.advance(frames);
                return Ok(true);
            }
            if let Some(held) = self.held.take() {
                *planes = held;
                self.advance(planes.first().map_or(0, Vec::len) as u64);
                return Ok(true);
            }
            let Some(packet) = self.next_packet()? else {
                return Ok(false);
            };
            let Some(frames) = self.decode(&packet, planes) else {
                self.skipped_packets += 1;
                // Keeps everything after the damage at the right time.
                if self.position.is_some() {
                    self.silence = self.to_frames(packet.dur.get() as i64).max(0) as u64;
                    self.silence = self.silence.min(self.max_gap());
                }
                continue;
            };
            if frames == 0 {
                continue;
            }
            let start = self.end_of(&packet) - frames as i64;
            let Some(position) = self.position else {
                // First block after a jump. Samples before the start do not count.
                let early = (-start).clamp(0, frames as i64) as usize;
                if early == frames {
                    continue;
                }
                planes
                    .iter_mut()
                    .for_each(|plane| drop(plane.drain(..early)));
                self.position = Some((start.max(0) + (frames - early) as i64) as u64);
                return Ok(true);
            };
            let gap = start - position as i64;
            if self.detects_gaps && gap > frames as i64 / 2 && gap as u64 <= self.max_gap() {
                self.skipped_packets += 1;
                self.silence = gap as u64;
                self.held = Some(std::mem::take(planes));
                continue;
            }
            self.advance(frames as u64);
            return Ok(true);
        }
    }

    /// Jumps to a position shortly before `frame`.
    ///
    /// The next block can start earlier, see [`Self::position`]. After an error the
    /// decoder has to be opened again.
    pub fn seek(&mut self, frame: u64) -> Result<(), DecodeError> {
        let rate = f64::from(self.info.sample_rate);
        let target = (frame as f64 - WARM_UP_SECONDS * rate).max(0.0) + self.offset as f64;
        let ticks = self.time_base.map_or(target, |base| {
            target / rate * f64::from(base.denom.get()) / f64::from(base.numer.get())
        });
        let to = SeekTo::Timestamp {
            ts: Timestamp::new(ticks as i64),
            track_id: self.track_id,
        };
        guarded(|| Ok(self.format.seek(SeekMode::Accurate, to)?))?;
        self.decoder.reset();
        self.position = None;
        self.silence = 0;
        self.held = None;
        Ok(())
    }

    /// Reads until the first samples, which reveals the offset.
    fn read_first_block(&mut self) -> Result<(), DecodeError> {
        let mut planes = Vec::new();
        while let Some(packet) = self.next_packet()? {
            match self.decode(&packet, &mut planes) {
                Some(0) => {}
                Some(frames) => {
                    self.offset = self.end_of(&packet) - frames as i64;
                    if self.skipped_packets > 0 {
                        // Damage at the beginning: trust the time stamps instead.
                        let start = self.offset.clamp(0, self.max_gap() as i64);
                        self.silence = start as u64;
                        self.offset -= start;
                    }
                    self.held = Some(planes);
                    return Ok(());
                }
                None => self.skipped_packets += 1,
            }
        }
        Err(DecodeError::Damaged)
    }

    fn next_packet(&mut self) -> Result<Option<Packet>, DecodeError> {
        loop {
            let result = guarded(|| Ok(self.format.next_packet()));
            match result? {
                Ok(Some(packet)) if packet.track_id == self.track_id => {
                    self.packet_bytes += packet.data.len() as u64;
                    return Ok(Some(packet));
                }
                Ok(Some(_)) => {}
                Ok(None) => return Ok(None),
                Err(SymphoniaError::IoError(error)) if error.kind() != ErrorKind::UnexpectedEof => {
                    return Err(error.into());
                }
                Err(_) => {
                    self.skipped_packets += 1;
                    return Ok(None);
                }
            }
        }
    }

    /// Returns the number of samples per channel, or `None` for a damaged packet.
    fn decode(&mut self, packet: &Packet, planes: &mut Vec<Vec<f32>>) -> Option<usize> {
        let buffer = guarded(|| Ok(self.decoder.decode(packet)?)).ok()?;
        let same_layout = buffer.spec().channels().count() == self.info.channels
            && buffer.spec().rate() == self.info.sample_rate;
        if !same_layout {
            return None;
        }
        buffer.copy_to_vecs_planar(planes);
        Some(buffer.frames())
    }

    fn advance(&mut self, frames: u64) {
        self.position = Some(self.position() + frames);
    }

    fn max_gap(&self) -> u64 {
        (MAX_GAP_SECONDS * i64::from(self.info.sample_rate)) as u64
    }

    /// Position of the end of a packet. The start is less reliable, because samples
    /// can be cut off there.
    fn end_of(&self, packet: &Packet) -> i64 {
        let end = packet.pts.get().saturating_add_unsigned(packet.dur.get());
        self.to_frames(end) - self.offset
    }

    fn to_frames(&self, ticks: i64) -> i64 {
        let Some(base) = self.time_base else {
            return ticks;
        };
        let (numer, denom) = (i128::from(base.numer.get()), i128::from(base.denom.get()));
        let frames = i128::from(ticks) * numer * i128::from(self.info.sample_rate) / denom;
        // Leaves room for calculations with damaged time stamps.
        frames.clamp(-(1 << 60), 1 << 60) as i64
    }
}

/// Treats a panic in the decoding libraries as damage. It happens for some files with
/// senseless numbers in their header.
fn guarded<T>(work: impl FnOnce() -> Result<T, DecodeError>) -> Result<T, DecodeError> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(Err(DecodeError::Damaged))
}

/// Source that can only be read from start to end.
struct Unseekable(Box<dyn MediaSource>);

impl Read for Unseekable {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buffer)
    }
}

impl Seek for Unseekable {
    fn seek(&mut self, _: SeekFrom) -> std::io::Result<u64> {
        Err(ErrorKind::Unsupported.into())
    }
}

impl MediaSource for Unseekable {
    fn is_seekable(&self) -> bool {
        false
    }

    fn byte_len(&self) -> Option<u64> {
        None
    }
}

fn probe(
    source: Box<dyn MediaSource>,
    extension: Option<&str>,
) -> Result<Box<dyn FormatReader>, DecodeError> {
    let mut hint = Hint::new();
    if let Some(extension) = extension {
        hint.with_extension(extension);
    }
    let stream = MediaSourceStream::new(source, MediaSourceStreamOptions::default());
    Ok(symphonia::default::get_probe().probe(
        &hint,
        stream,
        FormatOptions::default(),
        MetadataOptions::default(),
    )?)
}

fn make_decoder(params: &AudioCodecParameters) -> Result<Box<dyn AudioDecoder>, DecodeError> {
    static CODECS: LazyLock<CodecRegistry> = LazyLock::new(|| {
        let mut registry = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut registry);
        registry.register_audio_decoder::<OpusDecoder>();
        registry
    });
    if params.codec == CODEC_ID_AAC
        && let Some(CODEC_PROFILE_AAC_HE | CODEC_PROFILE_AAC_HE_V2) = params.profile
    {
        return Err(DecodeError::Unsupported(Some("HE-AAC".to_owned())));
    }
    CODECS
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|error| {
            let channels = params
                .channels
                .as_ref()
                .map_or(0, |channels| channels.count());
            let name = CODECS
                .get_audio_decoder(params.codec)
                .map(|codec| codec_name(codec.codec.info.short_name));
            match (DecodeError::from(error), name) {
                (DecodeError::Unsupported(None), Some(name)) if channels > 2 => {
                    DecodeError::Unsupported(Some(format!("{name} with {channels} channels")))
                }
                (error, _) => error,
            }
        })
}

fn codec_name(short_name: &'static str) -> &'static str {
    match short_name {
        "flac" => "FLAC",
        "alac" => "ALAC",
        "aac" => "AAC",
        "mp3" => "MP3",
        "vorbis" => "Vorbis",
        "opus" => "Opus",
        "pcm_alaw" => "A-law",
        "pcm_mulaw" => "µ-law",
        name if name.starts_with("pcm_f") => "PCM float",
        name if name.starts_with("pcm_") => "PCM",
        name => name,
    }
}

fn bit_depth(params: &AudioCodecParameters) -> Option<u32> {
    if params.codec == CODEC_ID_ALAC {
        // The reader leaves it out, but the ALAC header has it after the packet
        // length (4 bytes) and the version (1 byte).
        let depth = params.extra_data.as_ref()?.get(5)?;
        return matches!(depth, 16 | 20 | 24 | 32).then_some((*depth).into());
    }
    params.bits_per_sample
}

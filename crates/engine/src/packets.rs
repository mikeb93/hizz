//! Reads packets ahead and decodes them on several cores.
//!
//! The result is the same as with one decoder that gets one packet after another.

use std::collections::VecDeque;

use rayon::prelude::*;
use symphonia::core::codecs::audio::well_known::{CODEC_ID_MP2, CODEC_ID_MP3, CODEC_ID_VORBIS};
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoder};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatReader;
use symphonia::core::packet::Packet;

use crate::decode::{DecodeError, guarded, make_decoder};
use crate::workers;

/// Limits of a batch, so that the memory does not depend on the file.
const MAX_BATCH_PACKETS: usize = 1024;
const MAX_BATCH_SAMPLES: u64 = 1 << 21;
const MAX_BATCH_BYTES: usize = 8 << 20;
/// Assumed for packets without a length, which Matroska allows.
const USUAL_PACKET_FRAMES: u64 = 4096;
/// Packets that a decoder gets before its output counts, if it depends on earlier packets.
const WARM_UP_PACKETS: usize = 16;
/// The last packets of the warm-up have to match the output of the decoder before.
const COMPARED_PACKETS: usize = 2;

/// One buffer per channel.
pub type Planes = Vec<Vec<f32>>;

/// Decoded packet.
pub struct Block {
    /// Size of the packet in bytes.
    pub bytes: usize,
    /// Time stamps of its start and end and its length in ticks.
    pub start: i64,
    pub end: i64,
    pub duration: u64,
    /// `None` if the packet is damaged.
    pub planes: Option<Planes>,
}

/// Why there are no more packets.
pub type End = Result<(), SymphoniaError>;

#[derive(Default)]
struct Batch {
    packets: Vec<Packet>,
    /// Comes after the last packet.
    end: Option<Result<End, DecodeError>>,
}

pub struct PacketDecoder {
    params: AudioCodecParameters,
    track_id: u32,
    channels: usize,
    sample_rate: u32,
    /// The first one has decoded the latest packet, the others help with large batches.
    decoders: Vec<Box<dyn AudioDecoder>>,
    /// `None` if packets have to be decoded one after another.
    warm_up: Option<usize>,
    ready: VecDeque<Block>,
    end: Option<Result<End, DecodeError>>,
    ahead: Option<Batch>,
    /// Grows with every batch, so that the first samples are available at once.
    batch_packets: usize,
}

impl PacketDecoder {
    pub fn new(
        track_id: u32,
        params: AudioCodecParameters,
        decoder: Box<dyn AudioDecoder>,
        (channels, sample_rate): (usize, u32),
    ) -> Self {
        let warm_up = match decoder.codec_info().short_name {
            "flac" | "alac" => Some(0),
            name if name.starts_with("pcm_") => Some(0),
            _ if matches!(params.codec, CODEC_ID_MP2 | CODEC_ID_MP3 | CODEC_ID_VORBIS) => {
                Some(WARM_UP_PACKETS)
            }
            // Opus never forgets earlier packets completely.
            _ => None,
        };
        Self {
            params,
            track_id,
            channels,
            sample_rate,
            decoders: vec![decoder],
            warm_up,
            ready: VecDeque::new(),
            end: None,
            ahead: None,
            batch_packets: 1,
        }
    }

    /// Forgets everything that was read ahead. Necessary after a jump.
    pub fn reset(&mut self) {
        self.decoders[0].reset();
        self.ready.clear();
        self.end = None;
        self.ahead = None;
        self.batch_packets = 1;
    }

    /// Whether the next block has to be read and decoded first.
    pub fn is_empty(&self) -> bool {
        self.ready.is_empty()
    }

    /// Returns the next block or the reason why there is none.
    pub fn next(
        &mut self,
        format: &mut dyn FormatReader,
    ) -> Result<Result<Block, End>, DecodeError> {
        loop {
            if let Some(block) = self.ready.pop_front() {
                return Ok(Ok(block));
            }
            if let Some(end) = self.end.take() {
                return end.map(Err);
            }
            workers::install(|| self.fill(format));
        }
    }

    /// Decodes one batch and reads the next one at the same time.
    fn fill(&mut self, format: &mut dyn FormatReader) {
        let track_id = self.track_id;
        let channels = self.channels as u64;
        let batch = self
            .ahead
            .take()
            .unwrap_or_else(|| read_batch(format, track_id, channels, self.batch_packets));
        self.batch_packets = (self.batch_packets * 2).min(MAX_BATCH_PACKETS);
        let limit = self.batch_packets;
        // Reading ahead is only worthwhile if the first batches were not enough.
        let reads_ahead = batch.end.is_none() && limit >= 8;
        let (ahead, ()) = rayon::join(
            || reads_ahead.then(|| read_batch(format, track_id, channels, limit)),
            || self.decode(&batch.packets),
        );
        self.ahead = ahead;
        self.end = batch.end;
    }

    fn decode(&mut self, packets: &[Packet]) {
        let parts = self.warm_up.map_or(1, |warm_up| {
            // Otherwise the warm-up takes longer than it saves.
            let shortest = (warm_up * 2).max(2);
            (packets.len() / shortest).clamp(1, rayon::current_num_threads())
        });
        while self.decoders.len() < parts {
            let Ok(decoder) = make_decoder(&self.params) else {
                break;
            };
            self.decoders.push(decoder);
        }
        let parts = parts.min(self.decoders.len());
        let warm_up = self.warm_up.unwrap_or(0);
        let spec = (self.channels, self.sample_rate);
        let start = |part: usize| packets.len() * part / parts;

        let mut results: Vec<Vec<Option<Planes>>> = self.decoders[..parts]
            .par_iter_mut()
            .enumerate()
            .with_max_len(1)
            .map(|(part, decoder)| {
                let mut from = start(part);
                if part > 0 && warm_up > 0 {
                    decoder.reset();
                    from -= warm_up;
                    let skipped = warm_up - COMPARED_PACKETS;
                    for packet in &packets[from..from + skipped] {
                        let _ = guarded(|| Ok(decoder.decode(packet)?.frames()));
                    }
                    from += skipped;
                }
                packets[from..start(part + 1)]
                    .iter()
                    .map(|packet| decode(decoder.as_mut(), packet, spec))
                    .collect()
            })
            .collect();

        let mut latest = 0;
        for part in 1..parts {
            if warm_up == 0 {
                latest = part;
                continue;
            }
            let compared: Vec<_> = results[part].drain(..COMPARED_PACKETS).collect();
            let before = &results[part - 1];
            let expected = &before[before.len() - COMPARED_PACKETS..];
            if compared.iter().all(Option::is_some) && compared == expected {
                latest = part;
                continue;
            }
            // Happens near damaged packets. The decoder before knows how to continue.
            let decoder = &mut self.decoders[latest];
            results[part] = packets[start(part)..start(part + 1)]
                .iter()
                .map(|packet| decode(decoder.as_mut(), packet, spec))
                .collect();
        }
        self.decoders.swap(0, latest);

        let planes = results.into_iter().flatten();
        self.ready
            .extend(packets.iter().zip(planes).map(|(packet, planes)| Block {
                bytes: packet.data.len(),
                start: packet.pts.get(),
                end: packet.pts.get().saturating_add_unsigned(packet.dur.get()),
                duration: packet.dur.get(),
                planes,
            }));
    }
}

fn read_batch(format: &mut dyn FormatReader, track_id: u32, channels: u64, limit: usize) -> Batch {
    let mut batch = Batch::default();
    let mut samples = 0_u64;
    let mut bytes = 0;
    while batch.packets.len() < limit && samples < MAX_BATCH_SAMPLES && bytes < MAX_BATCH_BYTES {
        match guarded(|| Ok(format.next_packet())) {
            Ok(Ok(Some(packet))) if packet.track_id == track_id => {
                let frames = match packet.dur.get() {
                    0 => USUAL_PACKET_FRAMES,
                    frames => frames,
                };
                samples = samples.saturating_add(frames.saturating_mul(channels));
                bytes += packet.data.len();
                batch.packets.push(packet);
            }
            Ok(Ok(Some(_))) => {}
            Ok(Ok(None)) => batch.end = Some(Ok(Ok(()))),
            Ok(Err(error)) => batch.end = Some(Ok(Err(error))),
            Err(error) => batch.end = Some(Err(error)),
        }
        if batch.end.is_some() {
            break;
        }
    }
    batch
}

/// Returns `None` for a damaged packet.
fn decode(decoder: &mut dyn AudioDecoder, packet: &Packet, spec: (usize, u32)) -> Option<Planes> {
    let buffer = guarded(|| Ok(decoder.decode(packet)?)).ok()?;
    if (buffer.spec().channels().count(), buffer.spec().rate()) != spec {
        return None;
    }
    let mut planes = Planes::new();
    buffer.copy_to_vecs_planar(&mut planes);
    Some(planes)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::path::Path;

    use symphonia::core::codecs::CodecParameters;

    use super::*;
    use crate::decode::probe;

    #[test]
    fn several_cores_decode_the_same_as_one() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/generated");
        for name in ["sweep.flac", "sweep.mp2", "sweep.mp3", "sweep-vorbis.ogg"] {
            // The integration tests report missing files.
            let Ok(bytes) = std::fs::read(folder.join(name)) else {
                continue;
            };
            let mut format = probe(Box::new(Cursor::new(bytes)), None).unwrap();
            let track = format.tracks()[0].clone();
            let Some(CodecParameters::Audio(params)) = track.codec_params else {
                panic!("{name} has no audio");
            };
            let channels = params.channels.as_ref().unwrap().count();
            let spec = (channels, params.sample_rate.unwrap());
            let mut packets = read_batch(format.as_mut(), track.id, 1, usize::MAX).packets;
            for damaged in [false, true] {
                if damaged {
                    for packet in packets.iter_mut().step_by(7) {
                        let middle = packet.data.len() / 2;
                        packet.data[middle..].fill(0x55);
                    }
                }
                let mut one = make_decoder(&params).unwrap();
                let expected: Vec<_> = packets
                    .iter()
                    .map(|packet| decode(one.as_mut(), packet, spec))
                    .collect();

                let decoder = make_decoder(&params).unwrap();
                let mut several = PacketDecoder::new(track.id, params.clone(), decoder, spec);
                workers::install(|| several.decode(&packets));
                let result: Vec<_> = several
                    .ready
                    .into_iter()
                    .map(|block| block.planes)
                    .collect();
                assert!(result == expected, "{name}, damaged: {damaged}");
            }
        }
    }
}

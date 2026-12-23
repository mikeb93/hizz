//! Recognises file types that cannot be opened, so that the message can name them.

use std::io::{Read, Seek, SeekFrom};

use crate::decode::DecodeError;
use crate::mp4;

/// Finds out why the content could not be opened.
pub(crate) fn explain(source: &mut (impl Read + Seek)) -> DecodeError {
    let mut head = Vec::new();
    if source.rewind().is_err() || source.by_ref().take(4096).read_to_end(&mut head).is_err() {
        return DecodeError::Io;
    }
    if head.get(4..8) == Some(b"ftyp") {
        return match mp4::sample_entry(source).as_ref() {
            Some(b"drms" | b"enca" | b"drmi") => DecodeError::Protected,
            Some(b"alac") => DecodeError::Damaged,
            Some(entry) => DecodeError::Unsupported(sample_entry_name(entry).map(str::to_owned)),
            None => DecodeError::Damaged,
        };
    }
    if head.starts_with(b"\x1a\x45\xdf\xa3") {
        return match matroska_codec(source) {
            Some(name) => DecodeError::Unsupported(Some(name)),
            None => DecodeError::Damaged,
        };
    }
    if is_raw_aac(source, &head) {
        return DecodeError::Unsupported(Some("AAC".to_owned()));
    }
    match signature(&head) {
        Some((_, true)) => DecodeError::Damaged,
        Some((name, false)) => DecodeError::Unsupported(Some(name.to_owned())),
        None => DecodeError::Unsupported(None),
    }
}

/// Whether the file consists of AAC packets without a container, maybe after a tag.
fn is_raw_aac(source: &mut (impl Read + Seek), head: &[u8]) -> bool {
    let start = match head {
        // The size of the tag has 7 bits per byte and leaves out the 10 bytes at its start.
        [b'I', b'D', b'3', _, _, _, a, b, c, d, ..] => [a, b, c, d]
            .iter()
            .fold(0, |size, byte| size << 7 | u64::from(**byte & 0x7f))
            .saturating_add(10),
        _ => 0,
    };
    let mut sync = [0; 2];
    source.seek(SeekFrom::Start(start)).is_ok()
        && source.read_exact(&mut sync).is_ok()
        // The bits in between name the version. MP3 has other values in the last two of them.
        && sync[0] == 0xff
        && sync[1] & 0xf6 == 0xf0
}

/// Name of the first audio codec in a Matroska or WebM file, unless it is a supported one.
fn matroska_codec(source: &mut (impl Read + Seek)) -> Option<String> {
    /// The list of tracks is close to the start.
    const SEARCHED_BYTES: u64 = 1 << 20;
    let mut head = Vec::new();
    source.rewind().ok()?;
    source.take(SEARCHED_BYTES).read_to_end(&mut head).ok()?;
    // An element with the ID 0x86, its length in one byte and a text such as "A_AC3".
    let id = head.windows(4).enumerate().find_map(|(index, bytes)| {
        let [0x86, length @ 0x83..=0xa0, b'A', b'_'] = bytes else {
            return None;
        };
        let text = head.get(index + 2..)?.get(..usize::from(length & 0x7f))?;
        std::str::from_utf8(text).ok()
    })?;
    let id = id.trim_end_matches('\0').strip_prefix("A_")?;
    let name = match id.split('/').next()? {
        "MPEG" if id != "MPEG/L1" => return None,
        "FLAC" | "ALAC" | "VORBIS" | "OPUS" | "PCM" => return None,
        "AAC" => "AAC",
        "AC3" => "AC-3",
        "EAC3" => "E-AC-3",
        "DTS" => "DTS",
        "TRUEHD" => "Dolby TrueHD",
        "MPC" => "Musepack",
        "TTA1" => "TTA",
        "WAVPACK4" => "WavPack",
        _ => id,
    };
    Some(name.to_owned())
}

/// Name of the format and whether this application supports it in general.
fn signature(head: &[u8]) -> Option<(&'static str, bool)> {
    const SIGNATURES: &[(usize, &[u8], &str, bool)] = &[
        (8, b"WAVE", "WAV", true),
        (8, b"AIFF", "AIFF", true),
        (8, b"AIFC", "AIFF", true),
        (0, b"fLaC", "FLAC", true),
        (0, b"OggS", "Ogg", true),
        (0, b"ID3", "MP3", true),
        (0, b"wvpk", "WavPack", false),
        (0, b"MAC ", "Monkey's Audio", false),
        (0, b"MPCK", "Musepack", false),
        (0, b"MP+", "Musepack", false),
        (0, b"TTA1", "TTA", false),
        (0, b"OFR ", "OptimFROG", false),
        (0, b"DSD ", "DSD", false),
        (0, b"FRM8", "DSD", false),
        (0, b"caff", "CAF", false),
        (0, b"#!AMR", "AMR", false),
        (0, b"MThd", "MIDI", false),
        (
            0,
            b"\x30\x26\xb2\x75\x8e\x66\xcf\x11",
            "Windows Media",
            false,
        ),
        (0, b"\x7f\xfe\x80\x01", "DTS", false),
        (0, b"\x0b\x77", "AC-3", false),
        (8, b"AVI ", "AVI", false),
    ];
    SIGNATURES
        .iter()
        .find(|(offset, bytes, ..)| {
            head.get(*offset..)
                .is_some_and(|rest| rest.starts_with(bytes))
        })
        .map(|(_, _, name, supported)| (*name, *supported))
}

fn sample_entry_name(entry: &[u8; 4]) -> Option<&'static str> {
    Some(match entry {
        b"mp4a" => "AAC",
        b"ac-3" => "AC-3",
        b"ec-3" => "E-AC-3",
        b"ac-4" => "AC-4",
        b"dtsc" | b"dtsh" | b"dtsl" | b"dtse" => "DTS",
        b"samr" | b"sawb" => "AMR",
        b"mlpa" => "Dolby TrueHD",
        b"mha1" | b"mhm1" => "MPEG-H",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::mp4::tests::atom;

    fn mp4(entry: &[u8; 4]) -> Vec<u8> {
        let table = [&[0, 0, 0, 0, 0, 0, 0, 1][..], &atom(entry, &[0; 28])].concat();
        let handler = atom(b"hdlr", b"\0\0\0\0\0\0\0\0soun\0\0\0\0");
        let info = atom(b"minf", &atom(b"stbl", &atom(b"stsd", &table)));
        let track = atom(b"trak", &atom(b"mdia", &[handler, info].concat()));
        [atom(b"ftyp", b"M4A \0\0\0\0"), atom(b"moov", &track)].concat()
    }

    fn explain_bytes(bytes: &[u8]) -> DecodeError {
        explain(&mut Cursor::new(bytes))
    }

    #[test]
    fn protected_files_are_recognised() {
        for entry in [b"drms", b"enca"] {
            assert_eq!(explain_bytes(&mp4(entry)), DecodeError::Protected);
        }
    }

    #[test]
    fn other_formats_are_named() {
        let unsupported = |name: &str| DecodeError::Unsupported(Some(name.to_owned()));
        assert_eq!(explain_bytes(&mp4(b"ac-3")), unsupported("AC-3"));
        assert_eq!(explain_bytes(&mp4(b"mp4a")), unsupported("AAC"));
        assert_eq!(explain_bytes(b"\xff\xf1\x50\x80"), unsupported("AAC"));
        assert_eq!(
            explain_bytes(b"ID3\x04\0\0\0\0\0\x02..\xff\xf9"),
            unsupported("AAC")
        );
        assert_eq!(explain_bytes(b"wvpk\0\0\0\0"), unsupported("WavPack"));
        assert_eq!(explain_bytes(b"hello"), DecodeError::Unsupported(None));
        assert_eq!(explain_bytes(b""), DecodeError::Unsupported(None));
    }

    #[test]
    fn codecs_in_matroska_are_named() {
        let matroska = |codec: &str| {
            let length = 0x80 | codec.len() as u8;
            let id = [&[0x86, length], codec.as_bytes()].concat();
            explain_bytes(&[b"\x1a\x45\xdf\xa3..".as_slice(), &id].concat())
        };
        let unsupported = |name: &str| DecodeError::Unsupported(Some(name.to_owned()));
        assert_eq!(matroska("A_AAC/MPEG4/LC"), unsupported("AAC"));
        assert_eq!(matroska("A_DTS/LOSSLESS"), unsupported("DTS"));
        assert_eq!(matroska("A_MS/ACM"), unsupported("MS/ACM"));
        assert_eq!(matroska("A_OPUS"), DecodeError::Damaged);
        assert_eq!(matroska("V_VP9"), DecodeError::Damaged);
    }

    #[test]
    fn broken_files_of_supported_formats_are_damaged() {
        // The start of an MP3 packet after a tag.
        assert_eq!(
            explain_bytes(b"ID3\x04\0\0\0\0\0\x02..\xff\xfb"),
            DecodeError::Damaged
        );
        assert_eq!(explain_bytes(b"RIFF\0\0\0\0WAVE"), DecodeError::Damaged);
        assert_eq!(explain_bytes(&mp4(b"alac")), DecodeError::Damaged);
        let truncated = &mp4(b"alac")[..40];
        assert_eq!(explain_bytes(truncated), DecodeError::Damaged);
    }
}

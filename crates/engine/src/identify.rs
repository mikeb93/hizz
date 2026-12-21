//! Recognises file types that cannot be opened, so that the message can name them.

use std::io::{Read, Seek};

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
            Some(b"mp4a" | b"alac") => DecodeError::Damaged,
            Some(entry) => DecodeError::Unsupported(sample_entry_name(entry).map(str::to_owned)),
            None => DecodeError::Damaged,
        };
    }
    match signature(&head) {
        Some((_, true)) => DecodeError::Damaged,
        Some((name, false)) => DecodeError::Unsupported(Some(name.to_owned())),
        None => DecodeError::Unsupported(None),
    }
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
        (0, b"\x1a\x45\xdf\xa3", "Matroska/WebM", false),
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
        assert_eq!(explain_bytes(b"wvpk\0\0\0\0"), unsupported("WavPack"));
        assert_eq!(explain_bytes(b"hello"), DecodeError::Unsupported(None));
        assert_eq!(explain_bytes(b""), DecodeError::Unsupported(None));
    }

    #[test]
    fn broken_files_of_supported_formats_are_damaged() {
        assert_eq!(explain_bytes(b"RIFF\0\0\0\0WAVE"), DecodeError::Damaged);
        assert_eq!(explain_bytes(&mp4(b"mp4a")), DecodeError::Damaged);
        let truncated = &mp4(b"mp4a")[..40];
        assert_eq!(explain_bytes(truncated), DecodeError::Damaged);
    }
}

//! Reads the few things from MP4 files that Symphonia does not pass on.

use std::io::{Read, Seek, SeekFrom};

/// Start and end position in the file.
type Range = (u64, u64);

/// Start time of the audio in the edit list, in the time unit of the track. Encoders of lossy
/// formats put additional samples in front of it, which players leave out.
pub(crate) fn edit_start(source: &mut (impl Read + Seek)) -> Option<i64> {
    let movie = movie(source)?;
    let (track, _) = audio_track(source, movie)?;
    let (start, end) = descend(source, track, &[*b"edts", *b"elst"])?;
    let is_long = read_at::<1>(source, start)? == [1];
    let size = if is_long { 20 } else { 12 };
    // Entries without a start time only delay the track. There is hardly more than one.
    (0..8)
        .map(|index| start + 8 + index * size)
        .take_while(|entry| entry + size <= end)
        .find_map(|entry| {
            let time = if is_long {
                i64::from_be_bytes(read_at(source, entry + 8)?)
            } else {
                i32::from_be_bytes(read_at(source, entry + 4)?).into()
            };
            (time >= 0).then_some(time)
        })
}

/// Type of the first audio sample entry.
pub(crate) fn sample_entry(source: &mut (impl Read + Seek)) -> Option<[u8; 4]> {
    let movie = movie(source)?;
    let (_, media) = audio_track(source, movie)?;
    let table = descend(source, media, &[*b"minf", *b"stbl", *b"stsd"])?;
    // Version, flags, number of entries and the size of the first entry.
    read_at::<4>(source, table.0 + 12)
}

fn movie(source: &mut (impl Read + Seek)) -> Option<Range> {
    let end = source.seek(SeekFrom::End(0)).ok()?;
    find_box(source, (0, end), *b"moov")
}

/// The first audio track and its media box.
fn audio_track(source: &mut (impl Read + Seek), mut movie: Range) -> Option<(Range, Range)> {
    while let Some(track) = find_box(source, movie, *b"trak") {
        movie.0 = track.1;
        let Some(media) = find_box(source, track, *b"mdia") else {
            continue;
        };
        let is_audio = find_box(source, media, *b"hdlr")
            .and_then(|handler| read_at::<4>(source, handler.0 + 8))
            .is_some_and(|kind| &kind == b"soun");
        if is_audio {
            return Some((track, media));
        }
    }
    None
}

/// Follows a path of nested boxes.
fn descend(source: &mut (impl Read + Seek), outer: Range, names: &[[u8; 4]]) -> Option<Range> {
    names
        .iter()
        .try_fold(outer, |range, name| find_box(source, range, *name))
}

/// Content of the first box with this name.
fn find_box(
    source: &mut (impl Read + Seek),
    (mut position, end): Range,
    name: [u8; 4],
) -> Option<Range> {
    while position + 8 <= end {
        let header = read_at::<8>(source, position)?;
        let mut size = u64::from(u32::from_be_bytes(header[..4].try_into().ok()?));
        let mut header_size = 8;
        if size == 1 {
            size = u64::from_be_bytes(read_at::<8>(source, position + 8)?);
            header_size = 16;
        } else if size == 0 {
            size = end - position;
        }
        // Every step moves forward by at least one header, so this always ends.
        let next = position.checked_add(size.max(header_size))?.min(end);
        if header[4..] == name {
            return Some(((position + header_size).min(next), next));
        }
        position = next;
    }
    None
}

fn read_at<const N: usize>(source: &mut (impl Read + Seek), position: u64) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    source.seek(SeekFrom::Start(position)).ok()?;
    source.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Cursor;

    use super::*;

    pub(crate) fn atom(name: &[u8; 4], content: &[u8]) -> Vec<u8> {
        let mut bytes = (content.len() as u32 + 8).to_be_bytes().to_vec();
        bytes.extend_from_slice(name);
        bytes.extend_from_slice(content);
        bytes
    }

    #[test]
    fn edit_list_tells_the_start() {
        // An empty entry of 1000 ticks, then the audio from tick 1024.
        let mut list = vec![0, 0, 0, 0, 0, 0, 0, 2];
        for number in [1000_i32, -1, 0x10000, 9000, 1024, 0x10000] {
            list.extend(number.to_be_bytes());
        }
        let edits = atom(b"edts", &atom(b"elst", &list));
        let start_of = |edits: &[u8]| {
            let media = atom(b"mdia", &atom(b"hdlr", b"\0\0\0\0\0\0\0\0soun\0\0\0\0"));
            let track = atom(b"trak", &[edits, &media].concat());
            edit_start(&mut Cursor::new(atom(b"moov", &track)))
        };
        assert_eq!(start_of(&edits), Some(1024));
        assert_eq!(start_of(&[]), None);
    }
}

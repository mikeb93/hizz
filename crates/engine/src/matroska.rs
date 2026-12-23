//! Makes jumping in Matroska files exact.
//!
//! The list of points to jump to can name the exact block within a cluster. Symphonia 0.6.1
//! then never reads the time of the cluster, and everything in it gets a wrong time stamp.
//! Without that detail it reads the whole cluster, and the time stamps are right. So this
//! detail is hidden: the ID of the element is replaced by the one for unused space.

use std::io::{Read, Seek, SeekFrom};

use symphonia::core::io::MediaSource;

const EBML: u32 = 0x1a45_dfa3;
const SEGMENT: u32 = 0x1853_8067;
const CUES: u32 = 0x1c53_bb6b;
const CUE_POINT: u32 = 0xbb;
const CUE_TRACK_POSITIONS: u32 = 0xb7;
const CUE_RELATIVE_POSITION: u32 = 0xf0;
const VOID: u8 = 0xec;

/// Returns other formats unchanged.
pub(crate) fn with_exact_times(
    mut source: Box<dyn MediaSource>,
) -> std::io::Result<Box<dyn MediaSource>> {
    let hidden = relative_positions(&mut source).unwrap_or_default();
    source.rewind()?;
    if hidden.is_empty() {
        return Ok(source);
    }
    Ok(Box::new(Hiding {
        source,
        hidden,
        position: 0,
    }))
}

struct Element {
    id: u32,
    at: u64,
    start: u64,
    end: u64,
}

/// Where the elements to hide are in the file, in ascending order.
fn relative_positions(source: &mut (impl Read + Seek)) -> Option<Vec<u64>> {
    let header = element(source, 0, u64::MAX).filter(|header| header.id == EBML)?;
    let length = source.seek(SeekFrom::End(0)).ok()?;
    let segment = element(source, header.end, length).filter(|segment| segment.id == SEGMENT)?;
    let mut found = Vec::new();
    for cues in children(source, &segment, CUES) {
        // One block in memory instead of many small reads.
        let mut bytes = Vec::new();
        source.seek(SeekFrom::Start(cues.start)).ok()?;
        let size = cues.end - cues.start;
        source.by_ref().take(size).read_to_end(&mut bytes).ok()?;
        let mut bytes = std::io::Cursor::new(bytes);
        let list = Element {
            id: CUES,
            at: 0,
            start: 0,
            end: bytes.get_ref().len() as u64,
        };
        for point in children(&mut bytes, &list, CUE_POINT) {
            for positions in children(&mut bytes, &point, CUE_TRACK_POSITIONS) {
                let details = children(&mut bytes, &positions, CUE_RELATIVE_POSITION);
                found.extend(details.iter().map(|detail| cues.start + detail.at));
            }
        }
    }
    found.sort_unstable();
    Some(found)
}

fn children(source: &mut (impl Read + Seek), parent: &Element, id: u32) -> Vec<Element> {
    let mut found = Vec::new();
    let mut position = parent.start;
    while let Some(child) = element(source, position, parent.end) {
        position = child.end;
        if child.id == id {
            found.push(child);
        }
    }
    found
}

/// Reads the ID and the size of an element. An unknown size reaches up to `limit`.
fn element(source: &mut (impl Read + Seek), at: u64, limit: u64) -> Option<Element> {
    if at >= limit {
        return None;
    }
    source.seek(SeekFrom::Start(at)).ok()?;
    let mut head = Vec::new();
    source.by_ref().take(12).read_to_end(&mut head).ok()?;
    let id_length = head.first()?.leading_zeros() as usize + 1;
    let id = head.get(..id_length.min(5)).filter(|id| id.len() <= 4)?;
    let id = id.iter().fold(0, |id, byte| id << 8 | u32::from(*byte));
    let size = head.get(id_length..)?;
    let size_length = size.first()?.leading_zeros() as usize + 1;
    let size = size.get(..size_length).filter(|size| size.len() <= 8)?;
    let size = size
        .iter()
        .fold(0, |size, byte| size << 8 | u64::from(*byte));
    let mask = (1 << (7 * size_length)) - 1;
    let start = at + (id_length + size_length) as u64;
    let end = match size & mask {
        size if size == mask => limit,
        size => start.saturating_add(size).min(limit),
    };
    (start <= end).then_some(Element { id, at, start, end })
}

struct Hiding {
    source: Box<dyn MediaSource>,
    hidden: Vec<u64>,
    position: u64,
}

impl Read for Hiding {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let length = self.source.read(buffer)?;
        let end = self.position + length as u64;
        let first = self.hidden.partition_point(|at| *at < self.position);
        for at in self.hidden[first..].iter().take_while(|at| **at < end) {
            buffer[(at - self.position) as usize] = VOID;
        }
        self.position = end;
        Ok(length)
    }
}

impl Seek for Hiding {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.position = self.source.seek(to)?;
        Ok(self.position)
    }
}

impl MediaSource for Hiding {
    fn is_seekable(&self) -> bool {
        self.source.is_seekable()
    }

    fn byte_len(&self) -> Option<u64> {
        self.source.byte_len()
    }
}

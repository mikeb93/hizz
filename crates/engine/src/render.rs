//! Turns cached levels into pixels.

use std::num::NonZero;
use std::ops::Range;
use std::thread;

use crate::colormap::{Palette, TRANSPARENT};
use crate::level::{MIN_DBFS, code_powers, code_to_dbfs, power_to_code};
use crate::spectrogram::Spectrogram;

/// Largest accepted image side in pixels.
pub const MAX_SIDE: usize = 8192;
/// More threads do not make drawing noticeably faster.
const MAX_THREADS: usize = 8;
/// Side of the squares in which pixels are reordered, to use the processor cache well.
const TILE: usize = 64;

/// Which channel of the file an image shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelChoice {
    Single(usize),
    /// Average power of all channels. Unlike a mix of the samples, signals with
    /// opposite phase do not cancel each other out.
    Average,
}

/// How frequencies are spread over the height of an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrequencyScale {
    #[default]
    Linear,
    /// Every octave gets the same height.
    Logarithmic,
}

/// Section of a spectrogram and the size it is drawn at.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub channel: ChannelChoice,
    pub width: usize,
    pub height: usize,
    /// Visible time range in seconds.
    pub time: (f64, f64),
    /// Visible frequency range in Hz, lowest first. Must not start at 0 on a
    /// logarithmic scale.
    pub frequency: (f64, f64),
    pub scale: FrequencyScale,
    /// Levels of the darkest and the brightest colour in dBFS.
    pub level: (f32, f32),
}

impl View {
    pub(crate) fn is_valid(&self) -> bool {
        [self.width, self.height]
            .iter()
            .all(|side| (1..=MAX_SIDE).contains(side))
            && is_range(self.time)
            && is_range(self.frequency)
            && (self.scale == FrequencyScale::Linear || self.frequency.0 > 0.0)
            && is_range((self.level.0.into(), self.level.1.into()))
    }

    fn seconds_per_pixel(&self) -> f64 {
        (self.time.1 - self.time.0) / self.width as f64
    }

    fn channels(&self, cache: &Spectrogram) -> Option<Range<usize>> {
        let channels = match self.channel {
            ChannelChoice::Single(channel) => channel..channel.checked_add(1)?,
            ChannelChoice::Average => 0..cache.channels(),
        };
        (channels.end <= cache.channels()).then_some(channels)
    }

    /// Frequency at a distance from the upper edge, in pixels.
    fn frequency_at(&self, y: f64) -> f64 {
        let (low, high) = self.frequency;
        let part = 1.0 - y / self.height as f64;
        match self.scale {
            FrequencyScale::Linear => low + part * (high - low),
            FrequencyScale::Logarithmic => low * (high / low).powf(part),
        }
    }
}

fn is_range((low, high): (f64, f64)) -> bool {
    low.is_finite() && high.is_finite() && low < high
}

/// Renders one colour number per pixel, row by row from the highest to the lowest frequency.
///
/// `detail` is a section with a higher resolution. It is used wherever it covers the
/// view. Parts that have not been analysed yet get the number [`TRANSPARENT`].
/// Returns `None` if the view does not make sense for this spectrogram.
#[must_use]
pub fn render(
    overview: &Spectrogram,
    detail: Option<&Spectrogram>,
    view: &View,
) -> Option<Vec<u8>> {
    if !view.is_valid() {
        return None;
    }
    let channels = view.channels(overview)?;
    let rows: Vec<(usize, usize)> = (0..view.height)
        .map(|y| bins_of_row(overview, view, y))
        .collect();

    // First column by column, because that is how the cache is organised.
    let mut turned = vec![TRANSPARENT; view.width * view.height];
    in_parallel(&mut turned, view.height, |first_x, part| {
        let mut painter = Painter::new(view, &rows, overview.bins(), channels.clone());
        for (index, output) in part.chunks_exact_mut(view.height).enumerate() {
            if let Some((cache, range)) = source_of(overview, detail, view, first_x + index) {
                painter.paint(cache, range, output);
            }
        }
    });

    let mut pixels = vec![TRANSPARENT; turned.len()];
    in_parallel(&mut pixels, view.width, |first_y, part| {
        for (tile, output) in part.chunks_mut(view.width * TILE).enumerate() {
            let first_y = first_y + tile * TILE;
            for left in (0..view.width).step_by(TILE) {
                let right = (left + TILE).min(view.width);
                for (y, row) in output.chunks_exact_mut(view.width).enumerate() {
                    for (x, pixel) in (left..right).zip(&mut row[left..right]) {
                        *pixel = turned[x * view.height + first_y + y];
                    }
                }
            }
        }
    });
    Some(pixels)
}

/// Level that [`render`] shows at a pixel, in dBFS.
///
/// Returns `None` outside of the image and where nothing has been analysed yet.
#[must_use]
pub fn probe(
    overview: &Spectrogram,
    detail: Option<&Spectrogram>,
    view: &View,
    (x, y): (usize, usize),
) -> Option<f32> {
    if !view.is_valid() || x >= view.width || y >= view.height {
        return None;
    }
    let rows = [bins_of_row(overview, view, y)];
    let mut painter = Painter::new(view, &rows, overview.bins(), view.channels(overview)?);
    let (cache, columns) = source_of(overview, detail, view, x)?;
    let code = painter.with_codes(cache, columns, |codes, _| loudest(codes, rows[0]));
    Some(code_to_dbfs(code).max(MIN_DBFS))
}

/// Bytes of an image for the UI: the palette, followed by the colour number of every pixel.
///
/// This is a quarter of the size of RGBA pixels, without any loss.
#[must_use]
pub fn encode(palette: &Palette, pixels: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(size_of::<Palette>() + pixels.len());
    bytes.extend_from_slice(palette.as_flattened());
    bytes.extend_from_slice(pixels);
    bytes
}

/// Splits `data` into parts of whole lines and works on them at the same time.
fn in_parallel(data: &mut [u8], line: usize, work: impl Fn(usize, &mut [u8]) + Sync) {
    let threads = thread::available_parallelism().map_or(1, NonZero::get);
    let lines = (data.len() / line).div_ceil(threads.min(MAX_THREADS));
    let work = &work;
    thread::scope(|scope| {
        for (index, part) in data.chunks_mut(lines * line).enumerate() {
            scope.spawn(move || work(index * lines, part));
        }
    });
}

/// Cache and columns that a pixel column shows.
fn source_of<'a>(
    overview: &'a Spectrogram,
    detail: Option<&'a Spectrogram>,
    view: &View,
    x: usize,
) -> Option<(&'a Spectrogram, (usize, usize))> {
    let width = view.seconds_per_pixel();
    let from = view.time.0 + x as f64 * width;
    detail
        // Far more columns than pixels would only cost time.
        .filter(|detail| detail.column_seconds() * 8.0 >= width)
        .into_iter()
        .chain([overview])
        .find_map(|cache| columns_at(cache, from, width).map(|range| (cache, range)))
}

/// Columns that a pixel starting at `from` shows, or `None` outside of the cache.
fn columns_at(cache: &Spectrogram, from: f64, width: f64) -> Option<(usize, usize)> {
    let (start, end) = cache.covered();
    let columns = (0..cache.channels())
        .map(|channel| cache.columns(channel))
        .min()?;
    if columns == 0 || from < start || from >= end {
        return None;
    }
    let to_column =
        |seconds: f64| ((seconds - cache.start_seconds()) / cache.column_seconds()).max(0.0);
    let first = (to_column(from) as usize).min(columns - 1);
    let last = (to_column(from + width) as usize).clamp(first + 1, columns.max(first + 1));
    Some((first, last))
}

/// Draws single pixel columns and keeps the memory for it.
struct Painter<'a> {
    rows: &'a [(usize, usize)],
    channels: Range<usize>,
    /// Level of colour 1 and number of colours per level code.
    scale: (f32, f32),
    mean: Vec<f32>,
    codes: Vec<u16>,
    /// The last painted columns. Neighbouring pixels often show the same ones.
    previous: Option<(f64, (usize, usize))>,
    colours: Vec<u8>,
}

impl<'a> Painter<'a> {
    fn new(view: &View, rows: &'a [(usize, usize)], bins: usize, channels: Range<usize>) -> Self {
        let db_per_code = code_to_dbfs(1) - code_to_dbfs(0);
        let per_db = 254.0 / (view.level.1 - view.level.0);
        Self {
            rows,
            channels,
            scale: (
                (code_to_dbfs(0) - view.level.0) * per_db + 1.5,
                per_db * db_per_code,
            ),
            mean: vec![0.0; bins],
            codes: vec![0; bins],
            previous: None,
            colours: vec![TRANSPARENT; rows.len()],
        }
    }

    fn paint(&mut self, cache: &Spectrogram, (first, last): (usize, usize), output: &mut [u8]) {
        // The column width tells the two caches apart.
        let key = Some((cache.column_seconds(), (first, last)));
        if self.previous != key {
            self.previous = key;
            self.with_codes(cache, (first, last), |codes, painter| {
                painter.pick_colours(codes);
            });
        }
        output.copy_from_slice(&self.colours);
    }

    /// Passes on the level codes of some columns, averaged if necessary.
    fn with_codes<T>(
        &mut self,
        cache: &Spectrogram,
        (first, last): (usize, usize),
        work: impl FnOnce(&[u16], &mut Self) -> T,
    ) -> T {
        if self.channels.len() == 1 && last - first == 1 {
            return work(cache.column(self.channels.start, first), self);
        }
        self.average(cache, first, last);
        let codes = std::mem::take(&mut self.codes);
        let result = work(&codes, self);
        self.codes = codes;
        result
    }

    fn average(&mut self, cache: &Spectrogram, first: usize, last: usize) {
        let powers = code_powers();
        self.mean.fill(0.0);
        for channel in self.channels.clone() {
            for column in first..last {
                for (sum, code) in self.mean.iter_mut().zip(cache.column(channel, column)) {
                    *sum += powers[usize::from(*code)];
                }
            }
        }
        let scale = 1.0 / (self.channels.len() * (last - first)) as f32;
        for (code, sum) in self.codes.iter_mut().zip(&self.mean) {
            *code = power_to_code(sum * scale);
        }
    }

    fn pick_colours(&mut self, codes: &[u16]) {
        let (offset, per_code) = self.scale;
        for (colour, bins) in self.colours.iter_mut().zip(self.rows) {
            let code = loudest(codes, *bins);
            *colour = (f32::from(code) * per_code + offset).clamp(1.0, 255.0) as u8;
        }
    }
}

/// The maximum keeps narrow peaks visible at their true level.
fn loudest(codes: &[u16], (low, high): (usize, usize)) -> u16 {
    codes[low..high].iter().copied().max().unwrap_or(0)
}

/// Bins covered by a pixel row, at least one.
fn bins_of_row(cache: &Spectrogram, view: &View, y: usize) -> (usize, usize) {
    let nyquist = f64::from(cache.sample_rate()) / 2.0;
    let bins_per_hz = (cache.bins() - 1) as f64 / nyquist;
    // Bin n is centred on its frequency and reaches half a bin to both sides.
    let to_bin = |hz: f64| (hz * bins_per_hz).round().max(0.0) as usize;
    let low = to_bin(view.frequency_at((y + 1) as f64)).min(cache.bins() - 1);
    let high = to_bin(view.frequency_at(y as f64)).clamp(low + 1, cache.bins().max(low + 1));
    (low, high)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spectrogram::Layout;

    fn view() -> View {
        View {
            channel: ChannelChoice::Single(0),
            width: 8,
            height: 5,
            time: (0.0, 8.0),
            frequency: (0.0, 4.0),
            scale: FrequencyScale::Linear,
            level: (-100.0, 0.0),
        }
    }

    /// Two channels with bins at 0, 1, 2, 3 and 4 Hz. The first one has a tone at 1 Hz.
    fn cache(frames: u64, ended: bool) -> Spectrogram {
        let mut cache = Spectrogram::new(Layout {
            sample_rate: 8,
            fft_size: 8,
            channels: 2,
            first_sample: 0,
            hop: 2,
            frames_per_column: 1,
            max_columns: 64,
        });
        for _ in 0..frames {
            cache.push(0, &[0.0, 1.0, 0.0, 0.0, 0.0]);
            cache.push(1, &[0.0; 5]);
        }
        cache.finish(ended.then_some(frames * 2 + 6));
        cache
    }

    #[test]
    fn low_frequencies_are_at_the_bottom() {
        let pixels = render(&cache(40, true), None, &view()).unwrap();
        for (y, row) in pixels.as_chunks::<8>().0.iter().enumerate() {
            let expected = if y == 3 { 255 } else { 1 };
            assert!(row.iter().all(|pixel| *pixel == expected), "row {y}");
        }
    }

    #[test]
    fn average_uses_the_power_of_all_channels() {
        let mut view = view();
        view.channel = ChannelChoice::Average;
        let pixels = render(&cache(40, true), None, &view).unwrap();
        // Half the power is -3 dB, so 3 % below full scale.
        assert_eq!(pixels[3 * 8], 247);
    }

    #[test]
    fn octaves_have_the_same_height_on_a_logarithmic_scale() {
        let mut view = view();
        view.scale = FrequencyScale::Logarithmic;
        view.height = 300;
        view.frequency = (0.5, 4.0);
        let pixels = render(&cache(40, true), None, &view).unwrap();
        // The bin at 1 Hz reaches from 0.5 to 1.5 Hz, which is 1.58 of 3 octaves.
        let loud = pixels.chunks(8).filter(|row| row[0] == 255).count();
        assert!((157..=160).contains(&loud), "{loud}");
        assert_eq!(pixels[299 * 8], 255);
        view.frequency.0 = 0.0;
        assert!(render(&cache(40, true), None, &view).is_none());
    }

    #[test]
    fn readings_match_the_image() {
        for (channel, tone) in [
            (ChannelChoice::Single(0), 0.0),
            (ChannelChoice::Average, -3.01),
        ] {
            let view = View { channel, ..view() };
            let cache = cache(40, true);
            let level = |x, y| probe(&cache, None, &view, (x, y));
            assert!((level(2, 3).unwrap() - tone).abs() < 0.01);
            assert_eq!(level(2, 0), Some(MIN_DBFS));
            assert_eq!(level(8, 0), None);
            assert_eq!(level(0, 5), None);
        }
        assert_eq!(probe(&cache(4, false), None, &view(), (7, 3)), None);
    }

    #[test]
    fn unanalysed_columns_are_transparent() {
        let pixels = render(&cache(4, false), None, &view()).unwrap();
        assert_ne!(pixels[0], TRANSPARENT);
        assert_eq!(pixels[7], TRANSPARENT);
        let empty = render(&cache(0, false), None, &view()).unwrap();
        assert!(empty.iter().all(|pixel| *pixel == TRANSPARENT));
    }

    #[test]
    fn invalid_views_are_rejected() {
        let cache = cache(4, true);
        let change = |edit: fn(&mut View)| {
            let mut view = view();
            edit(&mut view);
            render(&cache, None, &view)
        };
        assert!(change(|view| view.width = 0).is_none());
        assert!(change(|view| view.height = MAX_SIDE + 1).is_none());
        assert!(change(|view| view.channel = ChannelChoice::Single(2)).is_none());
        assert!(change(|view| view.time = (1.0, 1.0)).is_none());
        assert!(change(|view| view.frequency.1 = f64::NAN).is_none());
        assert!(change(|view| view.level = (0.0, -10.0)).is_none());
    }
}

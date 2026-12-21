//! Turns cached levels into pixels.

use std::num::NonZero;
use std::thread;

use crate::colormap::{Palette, TRANSPARENT};
use crate::level::{code_powers, code_to_dbfs, power_to_code};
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

/// Section of a spectrogram and the size it is drawn at.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub channel: ChannelChoice,
    pub width: usize,
    pub height: usize,
    /// Visible time range in seconds.
    pub time: (f64, f64),
    /// Visible frequency range in Hz, lowest first.
    pub frequency: (f64, f64),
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
            && is_range((self.level.0.into(), self.level.1.into()))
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
    let channels = match view.channel {
        ChannelChoice::Single(channel) => channel..channel + 1,
        ChannelChoice::Average => 0..overview.channels(),
    };
    if !view.is_valid() || channels.end > overview.channels() {
        return None;
    }
    let seconds_per_pixel = (view.time.1 - view.time.0) / view.width as f64;
    // Far more columns than pixels would only cost time.
    let detail = detail.filter(|detail| detail.column_seconds() * 8.0 >= seconds_per_pixel);
    let rows: Vec<(usize, usize)> = (0..view.height)
        .map(|y| bins_of_row(overview, view, y))
        .collect();

    // First column by column, because that is how the cache is organised.
    let mut turned = vec![TRANSPARENT; view.width * view.height];
    in_parallel(&mut turned, view.height, |first_x, part| {
        let mut painter = Painter::new(view, &rows, overview.bins(), channels.clone());
        for (index, output) in part.chunks_exact_mut(view.height).enumerate() {
            let from = view.time.0 + (first_x + index) as f64 * seconds_per_pixel;
            let source = [detail, Some(overview)]
                .into_iter()
                .flatten()
                .find_map(|cache| {
                    columns_at(cache, from, seconds_per_pixel).map(|range| (cache, range))
                });
            if let Some((cache, range)) = source {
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
    channels: std::ops::Range<usize>,
    /// Level of colour 1 and number of colours per level code.
    scale: (f32, f32),
    mean: Vec<f32>,
    codes: Vec<u16>,
    /// The last painted columns. Neighbouring pixels often show the same ones.
    previous: Option<(f64, (usize, usize))>,
    colours: Vec<u8>,
}

impl<'a> Painter<'a> {
    fn new(
        view: &View,
        rows: &'a [(usize, usize)],
        bins: usize,
        channels: std::ops::Range<usize>,
    ) -> Self {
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
            if self.channels.len() == 1 && last - first == 1 {
                self.pick_colours(cache.column(self.channels.start, first));
            } else {
                self.average(cache, first, last);
                let codes = std::mem::take(&mut self.codes);
                self.pick_colours(&codes);
                self.codes = codes;
            }
        }
        output.copy_from_slice(&self.colours);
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
        for (colour, (low, high)) in self.colours.iter_mut().zip(self.rows) {
            // The maximum keeps narrow peaks visible at their true level.
            let code = codes[*low..*high].iter().copied().max().unwrap_or(0);
            *colour = (f32::from(code) * per_code + offset).clamp(1.0, 255.0) as u8;
        }
    }
}

/// Bins covered by a pixel row, at least one.
fn bins_of_row(cache: &Spectrogram, view: &View, y: usize) -> (usize, usize) {
    let nyquist = f64::from(cache.sample_rate()) / 2.0;
    let bins_per_hz = (cache.bins() - 1) as f64 / nyquist;
    let hz_per_pixel = (view.frequency.1 - view.frequency.0) / view.height as f64;
    let top = view.frequency.1 - y as f64 * hz_per_pixel;
    // Bin n is centred on its frequency and reaches half a bin to both sides.
    let to_bin = |hz: f64| (hz * bins_per_hz).round().max(0.0) as usize;
    let low = to_bin(top - hz_per_pixel).min(cache.bins() - 1);
    let high = to_bin(top).clamp(low + 1, cache.bins().max(low + 1));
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

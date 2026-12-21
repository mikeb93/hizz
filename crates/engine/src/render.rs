//! Turns cached power values into pixels.

use crate::colormap::inferno;
use crate::level::power_to_dbfs;
use crate::spectrogram::Spectrogram;

/// Largest accepted image side in pixels.
pub const MAX_SIDE: usize = 8192;

/// Section of a spectrogram and the size it is drawn at.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub channel: usize,
    pub width: usize,
    pub height: usize,
    /// Visible time range in seconds.
    pub time: (f64, f64),
    /// Visible frequency range in Hz, lowest first.
    pub frequency: (f64, f64),
    /// Levels of the darkest and the brightest colour in dBFS.
    pub level: (f32, f32),
}

/// Renders RGBA pixels, row by row from the highest to the lowest frequency.
///
/// Columns that have not been analysed yet stay transparent. Returns `None` if the
/// view does not make sense for this spectrogram.
#[must_use]
pub fn render(cache: &Spectrogram, view: &View) -> Option<Vec<u8>> {
    let sizes_ok = [view.width, view.height]
        .iter()
        .all(|side| (1..=MAX_SIDE).contains(side));
    let ranges_ok = is_range(view.time)
        && is_range(view.frequency)
        && is_range((view.level.0.into(), view.level.1.into()));
    if !sizes_ok || !ranges_ok || view.channel >= cache.channels() {
        return None;
    }

    let mut pixels = vec![0; view.width * view.height * 4];
    let columns = cache.columns(view.channel);
    if columns == 0 {
        return Some(pixels);
    }

    let rows: Vec<(usize, usize)> = (0..view.height)
        .map(|y| bins_of_row(cache, view, y))
        .collect();
    let seconds_per_pixel = (view.time.1 - view.time.0) / view.width as f64;
    let to_column =
        |seconds: f64| ((seconds - cache.start_seconds()) / cache.column_seconds()).floor();
    // The last frame also stands for the half window behind its centre.
    let end_seconds = 2.0f64.mul_add(
        cache.start_seconds(),
        columns as f64 * cache.column_seconds(),
    );
    let mut mean = vec![0.0_f32; cache.bins()];
    let mut previous = None;
    let mut colours = vec![[0_u8; 3]; view.height];

    for x in 0..view.width {
        let from = view.time.0 + x as f64 * seconds_per_pixel;
        if from < 0.0 || from > end_seconds {
            continue;
        }
        let first = (to_column(from).max(0.0) as usize).min(columns - 1);
        let last = (to_column(from + seconds_per_pixel).max(0.0) as usize)
            .clamp(first + 1, columns.max(first + 1));
        if previous != Some((first, last)) {
            average_columns(cache, view.channel, first, last, &mut mean);
            for (colour, (low, high)) in colours.iter_mut().zip(&rows) {
                // The maximum keeps narrow peaks visible at their true level.
                let power = mean[*low..*high].iter().copied().fold(0.0, f32::max);
                let level = power_to_dbfs(power);
                *colour = inferno((level - view.level.0) / (view.level.1 - view.level.0));
            }
            previous = Some((first, last));
        }
        for (y, colour) in colours.iter().enumerate() {
            let offset = (y * view.width + x) * 4;
            pixels[offset..offset + 3].copy_from_slice(colour);
            pixels[offset + 3] = u8::MAX;
        }
    }
    Some(pixels)
}

fn is_range((low, high): (f64, f64)) -> bool {
    low.is_finite() && high.is_finite() && low < high
}

fn average_columns(
    cache: &Spectrogram,
    channel: usize,
    first: usize,
    last: usize,
    mean: &mut [f32],
) {
    mean.copy_from_slice(cache.column(channel, first));
    for column in first + 1..last {
        for (sum, power) in mean.iter_mut().zip(cache.column(channel, column)) {
            *sum += power;
        }
    }
    let scale = 1.0 / (last - first) as f32;
    for value in mean {
        *value *= scale;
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

    fn view() -> View {
        View {
            channel: 0,
            width: 8,
            height: 5,
            time: (0.0, 8.0),
            frequency: (0.0, 4.0),
            level: (-100.0, 0.0),
        }
    }

    /// Bins at 0, 1, 2, 3 and 4 Hz, with a full-scale tone at 1 Hz.
    fn cache(frames: u64) -> Spectrogram {
        let mut cache = Spectrogram::new(8, 8, 1, 64);
        for frame in 0..frames {
            cache.push(0, frame, &[0.0, 1.0, 0.0, 0.0, 0.0]);
        }
        cache
    }

    #[test]
    fn low_frequencies_are_at_the_bottom() {
        let pixels = render(&cache(40), &view()).unwrap();
        let bright: Vec<usize> = (0..5)
            .filter(|y| pixels[y * 8 * 4..][..3] == inferno(1.0))
            .collect();
        assert_eq!(bright, [3]);
    }

    #[test]
    fn unanalysed_columns_are_transparent() {
        let pixels = render(&cache(4), &view()).unwrap();
        assert_eq!(pixels[3], 255);
        assert_eq!(pixels[7 * 4 + 3], 0);
        let empty = render(&cache(0), &view()).unwrap();
        assert!(empty.iter().all(|value| *value == 0));
    }

    #[test]
    fn invalid_views_are_rejected() {
        let cache = cache(4);
        let change = |edit: fn(&mut View)| {
            let mut view = view();
            edit(&mut view);
            render(&cache, &view)
        };
        assert!(change(|view| view.width = 0).is_none());
        assert!(change(|view| view.height = MAX_SIDE + 1).is_none());
        assert!(change(|view| view.channel = 1).is_none());
        assert!(change(|view| view.time = (1.0, 1.0)).is_none());
        assert!(change(|view| view.frequency.1 = f64::NAN).is_none());
        assert!(change(|view| view.level = (0.0, -10.0)).is_none());
    }
}

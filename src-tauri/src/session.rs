//! The open file, its running analysis and the messages to the UI.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use engine::analysis::{self, Section, Settings};
use engine::colormap::Colormap;
use engine::decode::{DecodeError, Decoder};
use engine::render::{View, encode, probe, render};
use engine::spectrogram::Spectrogram;
use serde::Serialize;
use tauri::ipc::Channel;

/// Shortest time between two progress messages.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(50);

/// Messages to the UI. `id` identifies the analysis, so outdated ones can be ignored.
#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Event {
    Dragging {
        active: bool,
    },
    /// The user chose an entry of the menu bar.
    #[cfg(target_os = "macos")]
    Menu {
        item: String,
    },
    Opened {
        id: u32,
        /// Stays the same when a file is analysed again with other settings.
        file: u32,
        name: String,
        /// Number of files that were chosen as well, but not opened.
        ignored_files: usize,
        container: String,
        codec: String,
        sample_rate: u32,
        channels: usize,
        bits_per_sample: Option<u32>,
        /// Length according to the file header.
        expected_seconds: Option<f64>,
    },
    Progress {
        id: u32,
        seconds: f64,
    },
    Finished {
        id: u32,
        seconds: f64,
        skipped_packets: u64,
        bits_per_second: u64,
    },
    /// A section with a higher resolution is ready to be drawn.
    Refined {
        id: u32,
    },
    Failed {
        id: u32,
        name: String,
        reason: Reason,
        /// Name of an unsupported format, if it was recognised.
        format: Option<String>,
        /// Description for support requests, in English.
        detail: String,
    },
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    NotFound,
    PermissionDenied,
    Unsupported,
    Protected,
    NoAudioTrack,
    Damaged,
    Io,
    Internal,
}

impl From<&DecodeError> for Reason {
    fn from(error: &DecodeError) -> Self {
        match error {
            DecodeError::NotFound => Self::NotFound,
            DecodeError::PermissionDenied => Self::PermissionDenied,
            DecodeError::Unsupported(_) => Self::Unsupported,
            DecodeError::Protected => Self::Protected,
            DecodeError::NoAudioTrack => Self::NoAudioTrack,
            DecodeError::Damaged => Self::Damaged,
            DecodeError::Io => Self::Io,
        }
    }
}

/// State shared by the window, the commands and the analysis thread.
#[derive(Default, Clone)]
pub struct Session(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    channel: Option<Channel<Event>>,
    /// Messages from before the UI was ready.
    waiting: Vec<Event>,
    settings: Settings,
    last_id: u32,
    current: Option<Analysis>,
}

/// What the user opened.
#[derive(Clone)]
struct Source {
    path: PathBuf,
    file: u32,
    ignored_files: usize,
}

type Caches = (Arc<Mutex<Spectrogram>>, Option<Arc<Spectrogram>>);

struct Analysis {
    id: u32,
    source: Source,
    settings: Settings,
    cancel: Arc<AtomicBool>,
    cache: Option<Arc<Mutex<Spectrogram>>>,
    /// Finished section with a higher resolution.
    detail: Option<(Section, Arc<Spectrogram>)>,
    /// Section that is being analysed or could not be read.
    pending: Option<(Section, Arc<AtomicBool>)>,
}

impl Analysis {
    fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some((_, cancel)) = &self.pending {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

impl Session {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Registers the UI and delivers what happened before it was ready.
    pub fn connect(&self, channel: Channel<Event>) {
        let mut state = self.state();
        for event in std::mem::take(&mut state.waiting) {
            // Sending only fails if the window is already gone.
            let _ = channel.send(event);
        }
        state.channel = Some(channel);
    }

    pub fn send(&self, event: Event) {
        let mut state = self.state();
        if let Some(channel) = &state.channel {
            let _ = channel.send(event);
        } else {
            state.waiting.push(event);
        }
    }

    /// Opens the first of the files. The UI tells the user about the others.
    pub fn open(&self, paths: Vec<PathBuf>) {
        let ignored_files = paths.len().saturating_sub(1);
        let Some(path) = paths.into_iter().next() else {
            return;
        };
        let mut state = self.state();
        let source = Source {
            path,
            file: state.last_id + 1,
            ignored_files,
        };
        self.start(&mut state, source);
    }

    /// Changes the settings and analyses the open file again.
    pub fn change_settings(&self, settings: Settings) {
        let mut state = self.state();
        if state.settings == settings {
            return;
        }
        state.settings = settings;
        if let Some(source) = state.current.as_ref().map(|current| current.source.clone()) {
            self.start(&mut state, source);
        }
    }

    /// Cancels the running analysis and starts a new one in its own thread.
    fn start(&self, state: &mut State, source: Source) {
        if let Some(previous) = &state.current {
            previous.cancel();
        }
        state.last_id += 1;
        let id = state.last_id;
        let settings = state.settings;
        let cancel = Arc::new(AtomicBool::new(false));
        state.current = Some(Analysis {
            id,
            source: source.clone(),
            settings,
            cancel: Arc::clone(&cancel),
            cache: None,
            detail: None,
            pending: None,
        });
        let session = self.clone();
        std::thread::spawn(move || {
            let name = source.path.file_name().unwrap_or_default();
            let name = name.to_string_lossy().into_owned();
            // A panic in a decoder must not take the application down.
            let result = catch_unwind(AssertUnwindSafe(|| {
                session.analyse(id, &source, &name, settings, &cancel)
            }));
            let (reason, detail, format) = match result {
                Ok(Ok(())) => return,
                Ok(Err(error)) => {
                    let (reason, detail) = (Reason::from(&error), error.to_string());
                    match error {
                        DecodeError::Unsupported(format) => (reason, detail, format),
                        _ => (reason, detail, None),
                    }
                }
                Err(_) => (Reason::Internal, "decoder panicked".to_owned(), None),
            };
            if !cancel.load(Ordering::Relaxed) {
                session.send(Event::Failed {
                    id,
                    name,
                    reason,
                    format,
                    detail,
                });
            }
        });
    }

    pub fn cancel(&self) {
        if let Some(analysis) = &self.state().current {
            analysis.cancel();
        }
    }

    /// Draws a view and starts to analyse it in more detail if that is worthwhile.
    pub fn render(
        &self,
        id: u32,
        view: &View,
        colormap: Colormap,
    ) -> Result<Vec<u8>, &'static str> {
        let (cache, detail) = self.caches(id).ok_or("outdated")?;
        let (pixels, wanted) = {
            let cache = analysis::lock(&cache);
            let pixels = render(&cache, detail.as_deref(), view).ok_or("invalid view")?;
            let wanted = cache.is_complete().then(|| Section::plan(&cache, view));
            (pixels, wanted.flatten())
        };
        if let Some(section) = wanted {
            self.refine(id, section);
        }
        Ok(encode(&colormap.palette(), &pixels))
    }

    /// Draws a view for export. Unlike [`Self::render`], it waits until the image has
    /// its full resolution.
    pub fn render_final(
        &self,
        id: u32,
        view: &View,
        colormap: Colormap,
    ) -> Result<Vec<u8>, &'static str> {
        let (cache, mut detail) = self.caches(id).ok_or("outdated")?;
        let wanted = Section::plan(&analysis::lock(&cache), view);
        if let Some(section) = wanted {
            detail = Some(self.finished_section(id, section)?);
        }
        Self::draw(&cache, detail.as_deref(), view, colormap)
    }

    /// Returns a section from the last time or analyses it now.
    fn finished_section(
        &self,
        id: u32,
        section: Section,
    ) -> Result<Arc<Spectrogram>, &'static str> {
        let (path, settings, cancel) = {
            let state = self.state();
            let current = state.current.as_ref().filter(|current| current.id == id);
            let current = current.ok_or("outdated")?;
            // The channels of a file are drawn one after another from the same section.
            if let Some((known, detail)) = &current.detail
                && known.replaces(&section)
            {
                return Ok(Arc::clone(detail));
            }
            (
                current.source.path.clone(),
                current.settings,
                Arc::clone(&current.cancel),
            )
        };
        let result = catch_unwind(AssertUnwindSafe(|| {
            analysis::analyse_section(&path, settings, section, &cancel)
        }));
        let Ok(Ok(Some(detail))) = result else {
            return Err("section not readable");
        };
        let detail = Arc::new(detail);
        let mut state = self.state();
        if let Some(current) = state.current.as_mut().filter(|current| current.id == id) {
            current.detail = Some((section, Arc::clone(&detail)));
        }
        Ok(detail)
    }

    fn draw(
        cache: &Mutex<Spectrogram>,
        detail: Option<&Spectrogram>,
        view: &View,
        colormap: Colormap,
    ) -> Result<Vec<u8>, &'static str> {
        let pixels = render(&analysis::lock(cache), detail, view).ok_or("invalid view")?;
        Ok(encode(&colormap.palette(), &pixels))
    }

    /// Level at a pixel of a view, or `None` if there is nothing to read.
    pub fn probe(&self, id: u32, view: &View, pixel: (usize, usize)) -> Option<f32> {
        let (cache, detail) = self.caches(id)?;
        probe(&analysis::lock(&cache), detail.as_deref(), view, pixel)
    }

    /// Name of the open file without its extension.
    pub fn file_stem(&self) -> Option<String> {
        let state = self.state();
        let stem = state.current.as_ref()?.source.path.file_stem()?;
        Some(stem.to_string_lossy().into_owned())
    }

    /// Overview and the finished section of an analysis, unless it is outdated.
    fn caches(&self, id: u32) -> Option<Caches> {
        let state = self.state();
        let current = state.current.as_ref().filter(|current| current.id == id)?;
        let detail = current.detail.as_ref();
        Some((
            current.cache.clone()?,
            detail.map(|(_, detail)| Arc::clone(detail)),
        ))
    }

    /// Analyses a section in the background, unless an equivalent one exists.
    fn refine(&self, id: u32, section: Section) {
        let mut state = self.state();
        let Some(current) = state.current.as_mut().filter(|current| current.id == id) else {
            return;
        };
        let finished = current.detail.as_ref().map(|(section, _)| section);
        let pending = current.pending.as_ref().map(|(section, _)| section);
        if finished
            .into_iter()
            .chain(pending)
            .any(|known| known.replaces(&section))
        {
            return;
        }
        if let Some((_, cancel)) = &current.pending {
            cancel.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        current.pending = Some((section, Arc::clone(&cancel)));
        let path = current.source.path.clone();
        let settings = current.settings;
        let session = self.clone();
        std::thread::spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(|| {
                analysis::analyse_section(&path, settings, section, &cancel)
            }));
            // After an error the overview stays visible. The section remains registered,
            // so that it is not tried again and again.
            if let Ok(Ok(Some(detail))) = result {
                session.show_detail(id, section, detail);
            }
        });
    }

    fn show_detail(&self, id: u32, section: Section, detail: Spectrogram) {
        {
            let mut state = self.state();
            let Some(current) = state.current.as_mut().filter(|current| current.id == id) else {
                return;
            };
            if current
                .pending
                .as_ref()
                .is_none_or(|(pending, _)| *pending != section)
            {
                return;
            }
            current.pending = None;
            current.detail = Some((section, Arc::new(detail)));
        }
        self.send(Event::Refined { id });
    }

    fn analyse(
        &self,
        id: u32,
        source: &Source,
        name: &str,
        settings: Settings,
        cancel: &AtomicBool,
    ) -> Result<(), DecodeError> {
        let mut decoder = Decoder::open(&source.path)?;
        let info = decoder.info().clone();
        let to_seconds = |frames: u64| frames as f64 / f64::from(info.sample_rate);
        let cache = Arc::new(Mutex::new(analysis::new_cache(&info, settings)));
        {
            let mut state = self.state();
            match &mut state.current {
                Some(current) if current.id == id => current.cache = Some(Arc::clone(&cache)),
                _ => return Ok(()),
            }
        }
        self.send(Event::Opened {
            id,
            file: source.file,
            name: name.to_owned(),
            ignored_files: source.ignored_files,
            container: info.container.to_owned(),
            codec: info.codec.to_owned(),
            sample_rate: info.sample_rate,
            channels: info.channels,
            bits_per_sample: info.bits_per_sample,
            expected_seconds: info.expected_frames.map(to_seconds),
        });

        let mut last_progress: Option<Instant> = None;
        let summary = analysis::analyse(&mut decoder, settings, &cache, cancel, |frames| {
            if last_progress.is_none_or(|last| last.elapsed() >= PROGRESS_INTERVAL) {
                last_progress = Some(Instant::now());
                self.send(Event::Progress {
                    id,
                    seconds: to_seconds(frames),
                });
            }
        })?;
        if !summary.cancelled {
            self.send(Event::Finished {
                id,
                seconds: to_seconds(summary.frames),
                skipped_packets: summary.skipped_packets,
                bits_per_second: summary.bits_per_second,
            });
        }
        Ok(())
    }
}

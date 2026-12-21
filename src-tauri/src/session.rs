//! The open file, its running analysis and the messages to the UI.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use engine::analysis;
use engine::decode::{DecodeError, Decoder};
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
    Opened {
        id: u32,
        name: String,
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
    },
    Failed {
        id: u32,
        name: String,
        reason: Reason,
    },
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    NotFound,
    PermissionDenied,
    Unsupported,
    NoAudioTrack,
    Damaged,
    Io,
    Internal,
}

impl From<DecodeError> for Reason {
    fn from(error: DecodeError) -> Self {
        match error {
            DecodeError::NotFound => Self::NotFound,
            DecodeError::PermissionDenied => Self::PermissionDenied,
            DecodeError::Unsupported => Self::Unsupported,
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
    last_id: u32,
    current: Option<Analysis>,
}

struct Analysis {
    id: u32,
    cancel: Arc<AtomicBool>,
    cache: Option<Arc<Mutex<Spectrogram>>>,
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

    /// Cancels the running analysis and starts a new one in its own thread.
    pub fn open(&self, path: PathBuf) {
        let cancel = Arc::new(AtomicBool::new(false));
        let id = {
            let mut state = self.state();
            if let Some(previous) = &state.current {
                previous.cancel.store(true, Ordering::Relaxed);
            }
            state.last_id += 1;
            let id = state.last_id;
            state.current = Some(Analysis {
                id,
                cancel: Arc::clone(&cancel),
                cache: None,
            });
            id
        };
        let session = self.clone();
        std::thread::spawn(move || {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            // A panic in a decoder must not take the application down.
            let result = catch_unwind(AssertUnwindSafe(|| {
                session.analyse(id, &path, &name, &cancel)
            }));
            let reason = match result {
                Ok(Ok(())) => return,
                Ok(Err(error)) => error.into(),
                Err(_) => Reason::Internal,
            };
            if !cancel.load(Ordering::Relaxed) {
                session.send(Event::Failed { id, name, reason });
            }
        });
    }

    pub fn cancel(&self) {
        if let Some(analysis) = &self.state().current {
            analysis.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Cache of the given analysis, if it is still the current one.
    pub fn cache(&self, id: u32) -> Option<Arc<Mutex<Spectrogram>>> {
        let state = self.state();
        let analysis = state.current.as_ref().filter(|current| current.id == id)?;
        analysis.cache.clone()
    }

    fn analyse(
        &self,
        id: u32,
        path: &Path,
        name: &str,
        cancel: &AtomicBool,
    ) -> Result<(), DecodeError> {
        let mut decoder = Decoder::open(path)?;
        let info = decoder.info().clone();
        let to_seconds = |frames: u64| frames as f64 / f64::from(info.sample_rate);
        let cache = Arc::new(Mutex::new(analysis::new_cache(&decoder)));
        {
            let mut state = self.state();
            match &mut state.current {
                Some(current) if current.id == id => current.cache = Some(Arc::clone(&cache)),
                _ => return Ok(()),
            }
        }
        self.send(Event::Opened {
            id,
            name: name.to_owned(),
            codec: info.codec.to_owned(),
            sample_rate: info.sample_rate,
            channels: info.channels,
            bits_per_sample: info.bits_per_sample,
            expected_seconds: info.expected_frames.map(to_seconds),
        });

        let mut last_progress: Option<Instant> = None;
        let summary = analysis::analyse(&mut decoder, &cache, cancel, |frames| {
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
            });
        }
        Ok(())
    }
}

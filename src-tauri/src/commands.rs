//! Commands the UI can call. The UI never passes file paths.

use engine::analysis::Settings;
use engine::render::{ChannelChoice, View};
use engine::stft::Window;
use serde::Deserialize;
use tauri::ipc::{Channel, Response};
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::session::{Event, Session};

/// Only filters the dialog. The content decides whether a file can be opened.
const EXTENSIONS: &[&str] = &[
    "wav", "wave", "aif", "aiff", "aifc", "flac", "m4a", "m4b", "mp4", "mp3", "ogg", "oga", "opus",
];

#[tauri::command]
pub fn connect(session: State<'_, Session>, channel: Channel<Event>) {
    session.connect(channel);
}

#[tauri::command]
pub fn choose_file(window: WebviewWindow, session: State<'_, Session>) {
    let session = session.inner().clone();
    window
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter("Audio", EXTENSIONS)
        .pick_file(move |file| {
            if let Some(path) = file.and_then(|file| file.into_path().ok()) {
                session.open(vec![path]);
            }
        });
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowName {
    Hann,
    Hamming,
    BlackmanHarris,
}

/// Changes the analysis settings and applies them to the open file.
#[tauri::command]
pub fn set_analysis(
    session: State<'_, Session>,
    fft_size: usize,
    window: WindowName,
) -> Result<(), &'static str> {
    let window = match window {
        WindowName::Hann => Window::Hann,
        WindowName::Hamming => Window::Hamming,
        WindowName::BlackmanHarris => Window::BlackmanHarris,
    };
    session.change_settings(Settings::new(fft_size, window).ok_or("invalid settings")?);
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewRequest {
    id: u32,
    /// `None` is the average of all channels.
    channel: Option<usize>,
    width: usize,
    height: usize,
    time: (f64, f64),
    frequency: (f64, f64),
    level: (f32, f32),
}

/// Returns an image as raw bytes, see [`engine::render::encode`].
#[tauri::command(async)]
pub fn render_view(
    session: State<'_, Session>,
    request: ViewRequest,
) -> Result<Response, &'static str> {
    let view = View {
        channel: request
            .channel
            .map_or(ChannelChoice::Average, ChannelChoice::Single),
        width: request.width,
        height: request.height,
        time: request.time,
        frequency: request.frequency,
        level: request.level,
    };
    session.render(request.id, &view).map(Response::new)
}

/// Prints the measurements of the UI and quits. Only part of benchmark builds.
#[cfg(feature = "bench")]
#[tauri::command]
pub fn finish_benchmark(app: tauri::AppHandle, report: String) {
    println!("{report}");
    app.exit(0);
}

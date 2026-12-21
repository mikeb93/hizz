//! Commands the UI can call. The UI never passes file paths.

use engine::analysis;
use engine::render::{View, render};
use serde::Deserialize;
use tauri::ipc::{Channel, Response};
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::session::{Event, Session};

const EXTENSIONS: &[&str] = &["wav", "wave", "flac"];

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
                session.open(path);
            }
        });
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewRequest {
    id: u32,
    channel: usize,
    width: usize,
    height: usize,
    time: (f64, f64),
    frequency: (f64, f64),
    level: (f32, f32),
}

/// Returns RGBA pixels as raw bytes.
#[tauri::command(async)]
pub fn render_view(
    session: State<'_, Session>,
    request: ViewRequest,
) -> Result<Response, &'static str> {
    let cache = session.cache(request.id).ok_or("outdated")?;
    let view = View {
        channel: request.channel,
        width: request.width,
        height: request.height,
        time: request.time,
        frequency: request.frequency,
        level: request.level,
    };
    let pixels = render(&analysis::lock(&cache), &view).ok_or("invalid view")?;
    Ok(Response::new(pixels))
}

/// Prints the measurements of the UI and quits. Only part of benchmark builds.
#[cfg(feature = "bench")]
#[tauri::command]
pub fn finish_benchmark(app: tauri::AppHandle, report: String) {
    println!("{report}");
    app.exit(0);
}

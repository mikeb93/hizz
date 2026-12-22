//! Commands the UI can call. The UI never passes file paths.

use std::sync::{Mutex, PoisonError};

use arboard::{Clipboard, ImageData};
use engine::render::{ChannelChoice, View};
use serde::{Deserialize, Serialize};
#[cfg(target_os = "macos")]
use tauri::Manager;
use tauri::ipc::{Channel, InvokeBody, Request, Response};
use tauri::{AppHandle, State, Theme, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::session::{Event, Session};
use crate::settings::{ColormapName, ScaleName, Settings, Store, ThemeName};

/// Only filters the dialog. The content decides whether a file can be opened.
const EXTENSIONS: &[&str] = &[
    "wav", "wave", "aif", "aiff", "aifc", "flac", "m4a", "mp2", "mp3", "ogg", "oga", "opus", "mka",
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Start {
    settings: Settings,
    /// Language of the system, e.g. `de-AT`.
    system_language: Option<String>,
}

/// What the UI needs before it can show anything.
#[tauri::command]
pub fn start(store: State<'_, Store>) -> Start {
    Start {
        settings: store.get(),
        system_language: sys_locale::get_locale(),
    }
}

/// Tells the menu bar whether a file is open.
#[cfg(target_os = "macos")]
#[tauri::command]
pub fn update_menu(items: State<'_, crate::menu::FileItems>, has_file: bool) {
    items.enable(has_file);
}

#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}

/// Applies and stores the settings. A new FFT size or window starts a new analysis.
#[tauri::command(async)]
pub fn save_settings(
    window: WebviewWindow,
    session: State<'_, Session>,
    store: State<'_, Store>,
    settings: Settings,
) -> Result<(), &'static str> {
    let analysis = settings.analysis().filter(|_| settings.is_valid());
    session.change_settings(analysis.ok_or("invalid settings")?);
    // Only on a change: on Linux, following the system asks the desktop for its theme, which
    // blocks the whole app for seconds if there is no answer.
    if settings.theme != store.get().theme {
        // Without an own theme the window follows the system.
        let _ = window.set_theme(theme_of(settings.theme));
    }
    #[cfg(target_os = "macos")]
    if settings.language != store.get().language {
        let _ = crate::menu::show(window.app_handle(), settings.language);
    }
    store.set(settings).map_err(|_| "settings not stored")
}

pub fn theme_of(name: ThemeName) -> Option<Theme> {
    match name {
        ThemeName::System => None,
        ThemeName::Light => Some(Theme::Light),
        ThemeName::Dark => Some(Theme::Dark),
    }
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
    scale: ScaleName,
    level: (f32, f32),
    colormap: ColormapName,
    /// Waits for the full resolution, for exported images.
    #[serde(default)]
    is_final: bool,
}

impl ViewRequest {
    fn view(&self) -> View {
        View {
            channel: self
                .channel
                .map_or(ChannelChoice::Average, ChannelChoice::Single),
            width: self.width,
            height: self.height,
            time: self.time,
            frequency: self.frequency,
            scale: self.scale.into(),
            level: self.level,
        }
    }
}

/// Returns an image as raw bytes, see [`engine::render::encode`].
#[tauri::command(async)]
pub fn render_view(
    session: State<'_, Session>,
    request: ViewRequest,
) -> Result<Response, &'static str> {
    let (view, colormap) = (request.view(), request.colormap.into());
    if request.is_final {
        session.render_final(request.id, &view, colormap)
    } else {
        session.render(request.id, &view, colormap)
    }
    .map(Response::new)
}

/// Level in dBFS that the image of a view shows at a pixel.
#[tauri::command(async)]
pub fn probe_point(
    session: State<'_, Session>,
    request: ViewRequest,
    x: usize,
    y: usize,
) -> Option<f32> {
    session.probe(request.id, &request.view(), (x, y))
}

/// Asks where to save the PNG file in the body of the request.
///
/// Returns `false` if the user cancelled.
#[tauri::command(async)]
pub fn save_image(
    window: WebviewWindow,
    session: State<'_, Session>,
    request: Request<'_>,
) -> Result<bool, &'static str> {
    let InvokeBody::Raw(png) = request.body() else {
        return Err("no image");
    };
    // Nobody can answer the dialog in an automatic test.
    #[cfg(feature = "self-test")]
    if let Some(path) = std::env::var_os("SELF_TEST_IMAGE") {
        return std::fs::write(path, png)
            .map(|()| true)
            .map_err(|_| "not writable");
    }
    let name = session.file_stem().unwrap_or_default();
    let target = window
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter("PNG", &["png"])
        .set_file_name(format!("{name}.png"))
        .blocking_save_file();
    let Some(path) = target.and_then(|file| file.into_path().ok()) else {
        return Ok(false);
    };
    std::fs::write(path, png).map_err(|_| "not writable")?;
    Ok(true)
}

/// Stays open, because on Linux the image is gone when the clipboard is closed.
#[derive(Default)]
pub struct SystemClipboard(Mutex<Option<Clipboard>>);

/// Copies the RGBA pixels in the body of the request.
#[tauri::command(async)]
pub fn copy_image(
    clipboard: State<'_, SystemClipboard>,
    request: Request<'_>,
) -> Result<(), &'static str> {
    let InvokeBody::Raw(pixels) = request.body() else {
        return Err("no image");
    };
    let width = request.headers().get("width");
    let width = width.and_then(|value| value.to_str().ok()?.parse::<usize>().ok());
    let width = width.filter(|width| *width > 0).ok_or("no size")?;
    let height = pixels.len() / 4 / width;
    if height == 0 || width * height * 4 != pixels.len() {
        return Err("wrong size");
    }
    let mut clipboard = clipboard.0.lock().unwrap_or_else(PoisonError::into_inner);
    if clipboard.is_none() {
        *clipboard = Clipboard::new().ok();
    }
    let image = ImageData {
        width,
        height,
        bytes: pixels.into(),
    };
    clipboard
        .as_mut()
        .and_then(|clipboard| clipboard.set_image(image).ok())
        .ok_or("clipboard not available")
}

/// Prints the results of a test that the UI has run and quits.
#[cfg(feature = "self-test")]
#[tauri::command]
pub fn finish_test(app: AppHandle, report: String, success: bool) {
    println!("{report}");
    app.exit(i32::from(!success));
}

/// What the UI should test. Nothing after an update, which starts another version.
#[cfg(feature = "self-test")]
#[tauri::command]
pub fn test_plan(app: AppHandle) -> Option<String> {
    let version = std::env::var("SELF_TEST_VERSION").ok()?;
    let is_same = app.package_info().version.to_string() == version;
    std::env::var("SELF_TEST_PLAN").ok().filter(|_| is_same)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// The systems need the list of file types in their own formats.
    #[test]
    fn open_with_offers_the_same_types_on_all_systems() {
        let expected: BTreeSet<&str> = EXTENSIONS.iter().copied().collect();
        for config in [
            include_str!("../tauri.macos.conf.json"),
            include_str!("../tauri.linux.conf.json"),
        ] {
            let config: serde_json::Value = serde_json::from_str(config).unwrap();
            let associations = config["bundle"]["fileAssociations"].as_array().unwrap();
            let types: BTreeSet<&str> = associations
                .iter()
                .flat_map(|association| association["ext"].as_array().unwrap())
                .map(|extension| extension.as_str().unwrap())
                .collect();
            assert_eq!(types, expected);
        }
        let installer: BTreeSet<&str> = include_str!("../windows/file-types.nsh")
            .lines()
            .filter_map(|line| line.split("${ACTION} \"").nth(1)?.strip_suffix('"'))
            .collect();
        assert_eq!(installer, expected);
    }
}

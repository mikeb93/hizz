// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod session;

use std::path::PathBuf;

use tauri::{DragDropEvent, Manager, Theme, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::session::{Event, Session};

/// Theme override for checking both appearances, e.g. `APP_THEME=dark`.
/// Release builds always follow the system.
fn theme_override() -> Option<Theme> {
    if !cfg!(debug_assertions) {
        return None;
    }
    match std::env::var("APP_THEME").as_deref() {
        Ok("dark") => Some(Theme::Dark),
        Ok("light") => Some(Theme::Light),
        _ => None,
    }
}

fn main() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Session::default())
        .invoke_handler(tauri::generate_handler![
            commands::connect,
            commands::choose_file,
            commands::render_view,
            #[cfg(feature = "bench")]
            commands::finish_benchmark,
        ])
        .on_window_event(|window, event| {
            let session = window.state::<Session>();
            match event {
                WindowEvent::DragDrop(DragDropEvent::Enter { .. }) => {
                    session.send(Event::Dragging { active: true });
                }
                WindowEvent::DragDrop(DragDropEvent::Leave) => {
                    session.send(Event::Dragging { active: false });
                }
                WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
                    session.send(Event::Dragging { active: false });
                    if let Some(path) = paths.first() {
                        session.open(path.clone());
                    }
                }
                WindowEvent::Destroyed => session.cancel(),
                _ => {}
            }
        })
        .setup(|app| {
            // The product name lives in tauri.conf.json only.
            let title = app
                .config()
                .product_name
                .clone()
                .unwrap_or_else(|| app.package_info().name.clone());
            WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title(title)
                .theme(theme_override())
                .inner_size(1200.0, 760.0)
                .min_inner_size(800.0, 520.0)
                .build()?;
            if let Some(path) = std::env::args_os().nth(1) {
                app.state::<Session>().open(PathBuf::from(path));
            }
            Ok(())
        })
        .run(tauri::generate_context!());

    if let Err(error) = result {
        eprintln!("failed to start application: {error}");
        std::process::exit(1);
    }
}

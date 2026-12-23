// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
#[cfg(target_os = "macos")]
mod menu;
mod session;
mod settings;
#[cfg(variant = "direct")]
mod statistics;
mod storage;
#[cfg(variant = "direct")]
mod support;
#[cfg(variant = "direct")]
mod updates;
#[cfg(variant = "direct")]
mod website;

use std::path::PathBuf;

use tauri::{DragDropEvent, Manager, Theme, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::session::{Event, Session};
use crate::settings::Store;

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
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder
        .enable_macos_default_menu(false)
        .manage(menu::FileItems::default())
        .on_menu_event(|app, event| {
            let item = event.id().0.clone();
            app.state::<Session>().send(Event::Menu { item });
        });
    #[cfg(variant = "direct")]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    let result = builder
        .plugin(tauri_plugin_dialog::init())
        .manage(Session::default())
        .manage(commands::SystemClipboard::default())
        .invoke_handler(tauri::generate_handler![
            commands::connect,
            commands::choose_file,
            commands::render_view,
            commands::start,
            commands::quit,
            commands::save_settings,
            commands::probe_point,
            commands::save_image,
            commands::copy_image,
            #[cfg(target_os = "macos")]
            commands::update_menu,
            #[cfg(variant = "direct")]
            support::count_file,
            #[cfg(variant = "direct")]
            support::silence_support,
            #[cfg(variant = "direct")]
            website::open_download_page,
            #[cfg(variant = "direct")]
            updates::update_options,
            #[cfg(variant = "direct")]
            updates::set_automatic_updates,
            #[cfg(variant = "direct")]
            updates::look_for_update,
            #[cfg(all(variant = "direct", not(target_os = "linux")))]
            updates::install_update,
            #[cfg(variant = "direct")]
            statistics::statistics_choice,
            #[cfg(variant = "direct")]
            statistics::allow_statistics,
            #[cfg(variant = "direct")]
            statistics::report_use,
            #[cfg(feature = "self-test")]
            commands::finish_test,
            #[cfg(feature = "self-test")]
            commands::test_plan,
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
                    session.open(paths.clone());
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
            let folder = if cfg!(feature = "self-test") {
                // Tests start with the defaults and leave the user's settings alone.
                std::env::var_os("SELF_TEST_FOLDER").map_or_else(
                    || std::env::temp_dir().join(format!("self-test-{}", std::process::id())),
                    PathBuf::from,
                )
            } else {
                app.path().app_config_dir()?
            };
            let store = Store::load(folder.join("settings.json"));
            let settings = store.get();
            if let Some(analysis) = settings.analysis() {
                app.state::<Session>().change_settings(analysis);
            }
            app.manage(store);
            #[cfg(variant = "direct")]
            app.manage(support::Support::load(folder.join("support.json")));
            #[cfg(variant = "direct")]
            app.manage(updates::Updates::new(folder.join("updates.json")));
            #[cfg(variant = "direct")]
            app.manage(statistics::Statistics::new(folder.join("statistics.json")));
            #[cfg(target_os = "macos")]
            menu::show(app.handle(), settings.language)?;
            let theme = theme_override().or(commands::theme_of(settings.theme));
            let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title(title)
                .theme(theme)
                .inner_size(1200.0, 760.0)
                .min_inner_size(800.0, 520.0);
            // The header of the UI takes the place of the title bar.
            #[cfg(target_os = "macos")]
            let window = window
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                .hidden_title(true)
                .traffic_light_position(tauri::LogicalPosition::new(16.0, 31.0));
            window.build()?;
            let paths = std::env::args_os().skip(1).map(PathBuf::from).collect();
            app.state::<Session>().open(paths);
            Ok(())
        })
        .build(tauri::generate_context!());

    match result {
        Ok(app) => app.run(|app, event| {
            // Finder passes files in an event, the other systems as arguments.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = event {
                let paths = urls.iter().filter_map(|url| url.to_file_path().ok());
                app.state::<Session>().open(paths.collect());
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.unminimize();
                }
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app, event);
        }),
        Err(error) => {
            eprintln!("failed to start application: {error}");
            std::process::exit(1);
        }
    }
}

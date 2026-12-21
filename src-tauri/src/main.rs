// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::{Theme, WebviewUrl, WebviewWindowBuilder};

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
            Ok(())
        })
        .run(tauri::generate_context!());

    if let Err(error) = result {
        eprintln!("failed to start application: {error}");
        std::process::exit(1);
    }
}

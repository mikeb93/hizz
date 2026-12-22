//! The menu bar of macOS. On Windows and Linux the window contains everything.

use std::sync::{Mutex, PoisonError};

use tauri::menu::{
    AboutMetadata, Menu, MenuBuilder, MenuItem, MenuItemBuilder, PredefinedMenuItem, SubmenuBuilder,
};
use tauri::{AppHandle, Manager, Wry};

use crate::settings::LanguageName;

struct Texts {
    about: &'static str,
    settings: &'static str,
    services: &'static str,
    hide: &'static str,
    hide_others: &'static str,
    show_all_apps: &'static str,
    quit: &'static str,
    file: &'static str,
    open: &'static str,
    export: &'static str,
    close: &'static str,
    edit: &'static str,
    copy: &'static str,
    select_all: &'static str,
    view: &'static str,
    zoom_in: &'static str,
    zoom_out: &'static str,
    show_all: &'static str,
    fullscreen: &'static str,
    window: &'static str,
    minimise: &'static str,
    zoom: &'static str,
    to_front: &'static str,
    help: &'static str,
    licenses: &'static str,
}

/// `{}` stands for the name of the app.
const ENGLISH: Texts = Texts {
    about: "About {}",
    settings: "Settings…",
    services: "Services",
    hide: "Hide {}",
    hide_others: "Hide Others",
    show_all_apps: "Show All",
    quit: "Quit {}",
    file: "File",
    open: "Open…",
    export: "Export…",
    close: "Close Window",
    edit: "Edit",
    copy: "Copy",
    select_all: "Select All",
    view: "View",
    zoom_in: "Zoom In",
    zoom_out: "Zoom Out",
    show_all: "Show Whole File",
    fullscreen: "Enter Full Screen",
    window: "Window",
    minimise: "Minimise",
    zoom: "Zoom",
    to_front: "Bring All to Front",
    help: "Help",
    licenses: "Open Source Licences",
};

const GERMAN: Texts = Texts {
    about: "Über {}",
    settings: "Einstellungen…",
    services: "Dienste",
    hide: "{} ausblenden",
    hide_others: "Andere ausblenden",
    show_all_apps: "Alle einblenden",
    quit: "{} beenden",
    file: "Ablage",
    open: "Öffnen…",
    export: "Exportieren…",
    close: "Fenster schließen",
    edit: "Bearbeiten",
    copy: "Kopieren",
    select_all: "Alles auswählen",
    view: "Darstellung",
    zoom_in: "Vergrößern",
    zoom_out: "Verkleinern",
    show_all: "Ganze Datei zeigen",
    fullscreen: "Vollbild",
    window: "Fenster",
    minimise: "Im Dock ablegen",
    zoom: "Zoomen",
    to_front: "Alle nach vorne bringen",
    help: "Hilfe",
    licenses: "Open-Source-Lizenzen",
};

/// Entries that make no sense without an open file.
#[derive(Default)]
pub struct FileItems(Mutex<(bool, Vec<MenuItem<Wry>>)>);

impl FileItems {
    pub fn enable(&self, enabled: bool) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.0 = enabled;
        for item in &state.1 {
            let _ = item.set_enabled(enabled);
        }
    }
}

/// Shows the menu in a language. The UI handles what the user chooses, see `App.svelte`.
pub fn show(app: &AppHandle, language: LanguageName) -> tauri::Result<()> {
    let is_german = match language {
        LanguageName::German => true,
        LanguageName::English => false,
        LanguageName::System => {
            sys_locale::get_locale().is_some_and(|locale| locale.to_lowercase().starts_with("de"))
        }
    };
    let menu = build(app, if is_german { &GERMAN } else { &ENGLISH })?;
    #[cfg(variant = "direct")]
    if let Some(application) = menu.items()?.first().and_then(|item| item.as_submenu()) {
        let text = crate::updates::menu_text(is_german);
        // Below "About", where other apps have it as well.
        application.insert(&MenuItemBuilder::with_id("updates", text).build(app)?, 1)?;
    }
    app.set_menu(menu)?;
    Ok(())
}

fn build(app: &AppHandle, texts: &Texts) -> tauri::Result<Menu<Wry>> {
    let name = app.config().product_name.clone().unwrap_or_default();
    let named = |text: &str| text.replace("{}", &name);
    let item = |id: &str, text: &str, key: &str| {
        let item = MenuItemBuilder::with_id(id, text);
        if key.is_empty() {
            item.build(app)
        } else {
            item.accelerator(key).build(app)
        }
    };
    let export = item("export", texts.export, "Cmd+E")?;
    let zoom_in = item("zoomIn", texts.zoom_in, "Cmd+=")?;
    let zoom_out = item("zoomOut", texts.zoom_out, "Cmd+-")?;
    let show_all = item("showAll", texts.show_all, "Cmd+0")?;

    let about = AboutMetadata {
        name: Some(name.clone()),
        version: Some(app.package_info().version.to_string()),
        ..AboutMetadata::default()
    };
    let application = SubmenuBuilder::new(app, &name)
        .about_with_text(named(texts.about), Some(about))
        .separator()
        .item(&item("settings", texts.settings, "Cmd+,")?)
        .separator()
        .services_with_text(texts.services)
        .separator()
        .hide_with_text(named(texts.hide))
        .hide_others_with_text(texts.hide_others)
        .show_all_with_text(texts.show_all_apps)
        .separator()
        .quit_with_text(named(texts.quit))
        .build()?;
    let file = SubmenuBuilder::new(app, texts.file)
        .item(&item("open", texts.open, "Cmd+O")?)
        .item(&export)
        .separator()
        .close_window_with_text(texts.close)
        .build()?;
    let edit = SubmenuBuilder::new(app, texts.edit)
        .copy_with_text(texts.copy)
        .select_all_with_text(texts.select_all)
        .build()?;
    let view = SubmenuBuilder::new(app, texts.view)
        .items(&[&zoom_in, &zoom_out, &show_all])
        .separator()
        .item(&PredefinedMenuItem::fullscreen(
            app,
            Some(texts.fullscreen),
        )?)
        .build()?;
    let window = SubmenuBuilder::new(app, texts.window)
        .minimize_with_text(texts.minimise)
        .maximize_with_text(texts.zoom)
        .separator()
        .bring_all_to_front_with_text(texts.to_front)
        .build()?;
    let help = SubmenuBuilder::new(app, texts.help)
        .item(&item("licenses", texts.licenses, "")?)
        .build()?;
    window.set_as_windows_menu_for_nsapp()?;
    help.set_as_help_menu_for_nsapp()?;

    let items = app.state::<FileItems>();
    let is_enabled = {
        let mut state = items.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.1 = vec![export, zoom_in, zoom_out, show_all];
        state.0
    };
    items.enable(is_enabled);
    MenuBuilder::new(app)
        .items(&[&application, &file, &edit, &view, &window, &help])
        .build()
}

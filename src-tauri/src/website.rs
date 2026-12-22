//! Opens the website. Only part of the version that is offered there.

/// Parts of the website in German and English. Its address is `homepage` in tauri.conf.json.
const DOWNLOAD_PAGE_DE: &str = concat!(env!("HOMEPAGE"), "#download");
const DOWNLOAD_PAGE_EN: &str = concat!(env!("HOMEPAGE"), "en.html#download");

/// Opens the page for downloads and support in the standard browser.
#[tauri::command(async)]
pub fn open_download_page(language: &str) -> Result<(), &'static str> {
    let page = if language == "de" {
        DOWNLOAD_PAGE_DE
    } else {
        DOWNLOAD_PAGE_EN
    };
    #[cfg(target_os = "macos")]
    let (program, arguments) = ("open", [page]);
    #[cfg(windows)]
    let (program, arguments) = ("rundll32", ["url.dll,FileProtocolHandler", page]);
    #[cfg(all(unix, not(target_os = "macos")))]
    let (program, arguments) = ("xdg-open", [page]);
    let result = std::process::Command::new(program).args(arguments).status();
    if result.is_ok_and(|status| status.success()) {
        Ok(())
    } else {
        Err("no browser")
    }
}

//! Decides when the app may ask for support. Only part of the version from the website.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::storage;

/// Parts of the website in German and English. Its address is `homepage` in tauri.conf.json.
const SUPPORT_PAGE_DE: &str = concat!(env!("HOMEPAGE"), "#download");
const SUPPORT_PAGE_EN: &str = concat!(env!("HOMEPAGE"), "en.html#download");
const FILES_BEFORE_FIRST_NOTICE: u32 = 5;
const DAYS_BEFORE_FIRST_NOTICE: u32 = 3;
const DAYS_BETWEEN_NOTICES: i64 = 60;

/// Stays on this computer. Days are counted from 1 January 1970, in local time.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Usage {
    analysed_files: u32,
    days_of_use: u32,
    last_day: Option<i64>,
    last_notice: Option<i64>,
    is_silenced: bool,
}

impl Usage {
    /// Counts an analysed file and returns whether to show the notice now.
    fn count_file(&mut self, today: i64) -> bool {
        self.analysed_files = self.analysed_files.saturating_add(1);
        if self.last_day != Some(today) {
            self.days_of_use = self.days_of_use.saturating_add(1);
            self.last_day = Some(today);
        }
        let is_due = !self.is_silenced
            && self.analysed_files >= FILES_BEFORE_FIRST_NOTICE
            && self.days_of_use >= DAYS_BEFORE_FIRST_NOTICE
            && self
                .last_notice
                .is_none_or(|last| today.saturating_sub(last) >= DAYS_BETWEEN_NOTICES);
        if is_due {
            self.last_notice = Some(today);
        }
        is_due
    }
}

pub struct Support {
    path: PathBuf,
    usage: Mutex<Usage>,
}

impl Support {
    pub fn load(path: PathBuf) -> Self {
        let usage = std::fs::read(&path)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default();
        Self {
            path,
            usage: Mutex::new(usage),
        }
    }

    fn change<T>(&self, change: impl FnOnce(&mut Usage) -> T) -> Result<T, &'static str> {
        let mut usage = self.usage.lock().unwrap_or_else(PoisonError::into_inner);
        let result = change(&mut usage);
        // If the counters cannot be stored, the notice must not appear again and again.
        storage::write_json(&self.path, &*usage).map_err(|_| "counters not stored")?;
        Ok(result)
    }
}

/// Counts an analysed file and returns whether to show the notice now.
#[tauri::command(async)]
pub fn count_file(support: State<'_, Support>, today: i64) -> Result<bool, &'static str> {
    support.change(|usage| usage.count_file(today))
}

/// The user does not want to see the notice again.
#[tauri::command(async)]
pub fn silence_support(support: State<'_, Support>) -> Result<(), &'static str> {
    support.change(|usage| usage.is_silenced = true)
}

/// Opens the page in the standard browser. The app itself never uses the network.
#[tauri::command(async)]
pub fn open_support_page(language: &str) -> Result<(), &'static str> {
    let page = if language == "de" {
        SUPPORT_PAGE_DE
    } else {
        SUPPORT_PAGE_EN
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_five_files_and_three_days() {
        let mut usage = Usage::default();
        // Many files on two days are not enough.
        for day in [100, 100, 100, 100, 100, 100, 104, 104] {
            assert!(!usage.count_file(day));
        }
        assert!(usage.count_file(110));

        // Three days are not enough without five files.
        let mut usage = Usage::default();
        assert_eq!(
            [1, 2, 3, 4, 5].map(|day| usage.count_file(day)),
            [false, false, false, false, true]
        );
    }

    #[test]
    fn appears_at_most_every_sixty_days() {
        let mut usage = Usage {
            analysed_files: 100,
            days_of_use: 50,
            ..Usage::default()
        };
        assert!(usage.count_file(1000));
        assert!(!usage.count_file(1000));
        assert!(!usage.count_file(1059));
        assert!(usage.count_file(1060));
        // A clock that was set back does not bring it up.
        assert!(!usage.count_file(500));
        usage.is_silenced = true;
        assert!(!usage.count_file(5000));
    }

    #[test]
    fn counters_survive_a_restart() {
        let folder = std::env::temp_dir().join(format!("support-test-{}", std::process::id()));
        let path = folder.join("support.json");
        let support = Support::load(path.clone());
        support.change(|usage| usage.count_file(7)).unwrap();
        support.change(|usage| usage.is_silenced = true).unwrap();
        let usage = Support::load(path).usage.into_inner().unwrap();
        assert_eq!((usage.analysed_files, usage.last_day), (1, Some(7)));
        assert!(usage.is_silenced);
        std::fs::remove_dir_all(folder).unwrap();
    }
}

//! Looks for new versions and installs them. Only part of the version from the website.
//!
//! This is the only place where the app uses the network. It makes no request unless the user
//! has agreed to a daily one or asks for it.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

use crate::storage;

const DAY: u64 = 24 * 60 * 60;
/// For a connection that does not answer. A slow one may take as long as it needs.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Stays on this computer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Choice {
    /// Whether to look for updates every day. `None` until the user has decided.
    automatic: Option<bool>,
    /// Seconds since 1 January 1970.
    last_check: Option<u64>,
}

impl Choice {
    fn is_due(&self, now: u64) -> bool {
        // A clock that was set back must not stop the checks for good.
        self.automatic == Some(true)
            && self
                .last_check
                .is_none_or(|last| now < last || now - last >= DAY)
    }
}

pub struct Updates {
    path: PathBuf,
    /// Taken while the file is changed.
    file: Mutex<()>,
    found: Mutex<Option<Update>>,
}

impl Updates {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            file: Mutex::default(),
            found: Mutex::default(),
        }
    }

    /// Always read from the file, because another window can be a process of its own.
    fn choice(&self) -> Choice {
        std::fs::read(&self.path)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    fn found(&self) -> MutexGuard<'_, Option<Update>> {
        self.found.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, change: impl FnOnce(&mut Choice)) -> Result<(), &'static str> {
        let _guard = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        let mut choice = self.choice();
        change(&mut choice);
        storage::write_json(&self.path, &choice).map_err(|_| "choice not stored")
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

/// Entry of the menu bar.
#[cfg(target_os = "macos")]
pub fn menu_text(is_german: bool) -> &'static str {
    if is_german {
        "Nach Updates suchen…"
    } else {
        "Check for Updates…"
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateOptions {
    automatic: Option<bool>,
    /// On Linux, the package manager is responsible for installed programs.
    can_install: bool,
}

#[tauri::command(async)]
pub fn update_options(updates: State<'_, Updates>) -> UpdateOptions {
    UpdateOptions {
        automatic: updates.choice().automatic,
        can_install: !cfg!(target_os = "linux"),
    }
}

/// Stores whether the app may look for updates every day.
#[tauri::command(async)]
pub fn set_automatic_updates(
    updates: State<'_, Updates>,
    automatic: bool,
) -> Result<(), &'static str> {
    updates.change(|choice| choice.automatic = Some(automatic))
}

async fn check(app: &AppHandle) -> Result<Option<Update>, Error> {
    app.updater_builder()
        .configure_client(|client| client.connect_timeout(TIMEOUT).read_timeout(TIMEOUT))
        .build()?
        .check()
        .await
}

/// Returns the number of a newer version. Unless asked for by hand, there is only a request if
/// the user has agreed and the last one was at least a day ago.
#[tauri::command]
pub async fn look_for_update(
    app: AppHandle,
    updates: State<'_, Updates>,
    by_hand: bool,
) -> Result<Option<String>, &'static str> {
    if !by_hand && !updates.choice().is_due(now()) {
        return Ok(None);
    }
    let answer = check(&app).await;
    // Without a connection, the next try does not have to wait for a day.
    if !matches!(&answer, Err(Error::Reqwest(error)) if error.is_connect() || error.is_timeout()) {
        let _ = updates.change(|choice| choice.last_check = Some(now()));
    }
    let update = answer.map_err(|error| {
        eprintln!("no information about updates: {error}");
        "no answer"
    })?;
    let version = update.as_ref().map(|update| update.version.clone());
    *updates.found() = update;
    Ok(version)
}

/// Whether an update was refused because it does not come from us.
#[cfg(not(target_os = "linux"))]
fn is_refusal(error: &Error) -> bool {
    matches!(
        error,
        Error::Minisign(_)
            | Error::Base64(_)
            | Error::SignatureUtf8(_)
            | Error::SignedVersionMismatch { .. }
            | Error::MissingSignedVersion
    )
}

/// Loads the update that was found, checks its signature, installs it and starts the new
/// version. Reports the loaded part, 0 to 1.
#[cfg(not(target_os = "linux"))]
#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    updates: State<'_, Updates>,
    progress: tauri::ipc::Channel<f64>,
) -> Result<(), &'static str> {
    let report = |error: Error| {
        eprintln!("update not installed: {error}");
        if is_refusal(&error) {
            "refused"
        } else {
            "failed"
        }
    };
    let update = updates.found().clone().ok_or("failed")?;
    let mut loaded = 0;
    #[allow(clippy::cast_precision_loss)]
    let on_chunk = |length: usize, total: Option<u64>| {
        loaded += length;
        if let Some(total) = total.filter(|total| *total > 0) {
            let _ = progress.send(loaded as f64 / total as f64);
        }
    };
    // Loading fails if the signature is not valid.
    let package = update.download(on_chunk, || {}).await.map_err(report)?;
    // May ask for a password on macOS. On Windows, the installer takes over and the app quits.
    tauri::async_runtime::spawn_blocking(move || update.install(package))
        .await
        .map_err(|_| "failed")?
        .map_err(report)?;
    app.request_restart();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_the_server_only_with_consent_and_once_a_day() {
        let mut choice = Choice::default();
        assert!(!choice.is_due(1_000_000));
        choice.automatic = Some(false);
        assert!(!choice.is_due(1_000_000));
        choice.automatic = Some(true);
        assert!(choice.is_due(1_000_000));
        choice.last_check = Some(1_000_000);
        assert!(!choice.is_due(1_000_000));
        assert!(!choice.is_due(1_000_000 + DAY - 1));
        assert!(choice.is_due(1_000_000 + DAY));
        assert!(choice.is_due(999_999));
    }

    #[test]
    fn choice_survives_a_restart_and_damage_means_no_consent() {
        let folder = std::env::temp_dir().join(format!("updates-test-{}", std::process::id()));
        let path = folder.join("updates.json");
        let updates = Updates::new(path.clone());
        assert_eq!(updates.choice(), Choice::default());
        updates
            .change(|choice| choice.automatic = Some(true))
            .unwrap();
        updates
            .change(|choice| choice.last_check = Some(7))
            .unwrap();
        let expected = Choice {
            automatic: Some(true),
            last_check: Some(7),
        };
        assert_eq!(Updates::new(path.clone()).choice(), expected);
        std::fs::write(&path, "{\"automatic\": tr").unwrap();
        assert!(!updates.choice().is_due(u64::MAX));
        std::fs::remove_dir_all(folder).unwrap();
    }
}

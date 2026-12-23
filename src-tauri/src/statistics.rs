//! Counts installations. Only part of the version from the website.
//!
//! If the user has agreed, the app reports itself once as new and then once in every month in
//! which it is used. A report only consists of its address, for example `count/active/linux`.
//! It contains no ID number, and `website/_worker.js` only stores sums.

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::storage::SharedFile;

const TIMEOUT: Duration = Duration::from_secs(30);

/// Stays on this computer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Choice {
    /// Whether the app may report itself. `None` until the user has decided.
    allowed: Option<bool>,
    reported: Reported,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Reported {
    /// Whether this installation was already counted as new.
    as_new: bool,
    /// Last month with a report, for example "2027-01".
    month: Option<String>,
}

/// What to send, and what to go back to if that does not work.
struct Report {
    kind: &'static str,
    before: Reported,
}

impl Choice {
    /// Marks the report of this month as sent and returns it, if there is one to send.
    fn claim(&mut self, month: &str) -> Option<Report> {
        if self.allowed != Some(true) || self.reported.month.as_deref() == Some(month) {
            return None;
        }
        let now = Reported {
            as_new: true,
            month: Some(month.to_owned()),
        };
        let before = std::mem::replace(&mut self.reported, now);
        let kind = if before.as_new { "active" } else { "new" };
        Some(Report { kind, before })
    }
}

pub struct Statistics {
    file: SharedFile<Choice>,
}

impl Statistics {
    pub fn new(path: PathBuf) -> Self {
        Self {
            file: SharedFile::new(path),
        }
    }
}

/// Where reports go. Tests never reach the real website.
fn server() -> Option<String> {
    if cfg!(feature = "self-test") {
        std::env::var("SELF_TEST_SERVER").ok()
    } else {
        Some(concat!(env!("HOMEPAGE"), "count/").to_owned())
    }
}

/// Returns whether the server has counted the report.
async fn send(address: String) -> Result<bool, reqwest::Error> {
    // This only fails if there is already a provider.
    #[expect(
        deprecated,
        reason = "the updater uses the same, another one would be a new package"
    )]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .user_agent("Hizz")
        .timeout(TIMEOUT)
        .build()?;
    let response = client.post(address).send().await?;
    // Other pages, such as the login of a public network, answer with something else.
    Ok(response.status() == reqwest::StatusCode::NO_CONTENT)
}

/// Whether the user allows reports, `None` until there is a decision.
#[tauri::command(async)]
pub fn statistics_choice(statistics: State<'_, Statistics>) -> Option<bool> {
    statistics.file.read().allowed
}

#[tauri::command(async)]
pub fn allow_statistics(
    statistics: State<'_, Statistics>,
    allowed: bool,
) -> Result<(), &'static str> {
    statistics
        .file
        .change(|choice| choice.allowed = Some(allowed))
        .map_err(|_| "choice not stored")
}

/// Reports the app if the user has agreed and it was not yet counted in this month.
#[tauri::command]
pub async fn report_use(
    statistics: State<'_, Statistics>,
    month: String,
) -> Result<(), &'static str> {
    // Stored before sending. If the file cannot be written, the app must not report itself again
    // and again.
    let claim = statistics.file.change(|choice| choice.claim(&month));
    let Some(report) = claim.map_err(|_| "report not stored")? else {
        return Ok(());
    };
    let is_counted = match server() {
        Some(server) => {
            let address = format!("{server}{}/{}", report.kind, std::env::consts::OS);
            send(address).await.unwrap_or(false)
        }
        None => false,
    };
    if is_counted {
        return Ok(());
    }
    // Lets the next try start again.
    let _ = statistics
        .file
        .change(|choice| choice.reported = report.before);
    Err("not counted")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_only_with_consent_and_once_a_month() {
        let mut choice = Choice::default();
        let mut kind = |allowed, month| {
            choice.allowed = allowed;
            choice.claim(month).map(|report| report.kind)
        };
        assert_eq!(kind(None, "2027-01"), None);
        assert_eq!(kind(Some(false), "2027-01"), None);
        assert_eq!(kind(Some(true), "2027-01"), Some("new"));
        assert_eq!(kind(Some(true), "2027-01"), None);
        assert_eq!(kind(Some(true), "2027-02"), Some("active"));
        // Taking the consent back and giving it again does not make it a new installation.
        assert_eq!(kind(Some(false), "2027-03"), None);
        assert_eq!(kind(Some(true), "2027-03"), Some("active"));
    }

    #[test]
    fn a_failed_report_is_tried_again() {
        let mut choice = Choice {
            allowed: Some(true),
            ..Choice::default()
        };
        let report = choice.claim("2027-01").unwrap();
        choice.reported = report.before;
        assert_eq!(choice.claim("2027-01").unwrap().kind, "new");
        let report = choice.claim("2027-02").unwrap();
        choice.reported = report.before;
        assert_eq!(choice.claim("2027-02").unwrap().kind, "active");
    }

    #[test]
    fn choice_survives_a_restart_and_damage_means_no_consent() {
        let folder = std::env::temp_dir().join(format!("statistics-test-{}", std::process::id()));
        let path = folder.join("statistics.json");
        let file = Statistics::new(path.clone()).file;
        file.change(|choice| choice.allowed = Some(true)).unwrap();
        let claim = file.change(|choice| choice.claim("2027-01")).unwrap();
        assert!(claim.is_some());
        let mut stored = Statistics::new(path.clone()).file.read();
        assert!(stored.claim("2027-01").is_none());
        assert_eq!(stored.claim("2027-02").unwrap().kind, "active");
        std::fs::write(&path, "{\"allowed\": tr").unwrap();
        assert!(file.read().claim("2027-02").is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }
}

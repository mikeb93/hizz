//! Settings that are remembered between two starts.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::{fs, io};

use engine::analysis;
use engine::colormap::Colormap;
use engine::render::FrequencyScale;
use engine::stft::Window;
use serde::{Deserialize, Serialize};

/// Limits of the level range in dBFS.
const LEVEL_LIMITS: (f32, f32) = (-160.0, 0.0);

/// Unknown or damaged entries in the file fall back to their defaults one by one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub fft_size: usize,
    pub window: WindowName,
    pub channel: ChannelMode,
    pub scale: ScaleName,
    pub colormap: ColormapName,
    pub level: (f32, f32),
    pub theme: ThemeName,
    pub language: LanguageName,
    pub sidebar: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowName {
    Hann,
    Hamming,
    BlackmanHarris,
}

/// A single channel is not remembered, because the next file may not have it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChannelMode {
    All,
    Average,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScaleName {
    Linear,
    Logarithmic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ColormapName {
    Inferno,
    Magma,
    Viridis,
    Greyscale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThemeName {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LanguageName {
    #[serde(rename = "system")]
    System,
    #[serde(rename = "en")]
    English,
    #[serde(rename = "de")]
    German,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            fft_size: 4096,
            window: WindowName::Hann,
            channel: ChannelMode::All,
            scale: ScaleName::Linear,
            colormap: ColormapName::Inferno,
            level: (-110.0, 0.0),
            theme: ThemeName::System,
            language: LanguageName::System,
            sidebar: true,
        }
    }
}

impl From<ScaleName> for FrequencyScale {
    fn from(name: ScaleName) -> Self {
        match name {
            ScaleName::Linear => Self::Linear,
            ScaleName::Logarithmic => Self::Logarithmic,
        }
    }
}

impl From<ColormapName> for Colormap {
    fn from(name: ColormapName) -> Self {
        match name {
            ColormapName::Inferno => Self::Inferno,
            ColormapName::Magma => Self::Magma,
            ColormapName::Viridis => Self::Viridis,
            ColormapName::Greyscale => Self::Greyscale,
        }
    }
}

impl Settings {
    /// Returns `None` if the FFT size is not supported.
    pub fn analysis(&self) -> Option<analysis::Settings> {
        let window = match self.window {
            WindowName::Hann => Window::Hann,
            WindowName::Hamming => Window::Hamming,
            WindowName::BlackmanHarris => Window::BlackmanHarris,
        };
        analysis::Settings::new(self.fft_size, window)
    }

    pub fn is_valid(&self) -> bool {
        let (low, high) = self.level;
        // Comparisons with NaN are false.
        self.analysis().is_some() && low >= LEVEL_LIMITS.0 && high <= LEVEL_LIMITS.1 && low < high
    }

    fn from_json(text: &[u8]) -> Self {
        let mut settings = Self::default();
        let Ok(serde_json::Value::Object(entries)) = serde_json::from_slice(text) else {
            return settings;
        };
        for (key, value) in entries {
            let Ok(serde_json::Value::Object(mut merged)) = serde_json::to_value(&settings) else {
                break;
            };
            merged.insert(key, value);
            if let Ok(changed) = serde_json::from_value::<Self>(merged.into())
                && changed.is_valid()
            {
                settings = changed;
            }
        }
        settings
    }
}

/// The current settings and the file they are stored in.
pub struct Store {
    path: PathBuf,
    current: Mutex<Settings>,
}

impl Store {
    pub fn load(path: PathBuf) -> Self {
        // The file does not exist at the first start.
        let current =
            fs::read(&path).map_or_else(|_| Settings::default(), |text| Settings::from_json(&text));
        Self {
            path,
            current: Mutex::new(current),
        }
    }

    pub fn get(&self) -> Settings {
        let current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        current.clone()
    }

    pub fn set(&self, settings: Settings) -> io::Result<()> {
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        if *current == settings {
            return Ok(());
        }
        *current = settings;
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        // Replacing the file in one step never leaves a half-written one behind.
        let draft = self.path.with_extension("tmp");
        fs::write(&draft, serde_json::to_vec_pretty(&*current)?)?;
        fs::rename(draft, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_restart() {
        let folder = std::env::temp_dir().join(format!("settings-test-{}", std::process::id()));
        let path = folder.join("nested/settings.json");
        let changed = Settings {
            fft_size: 512,
            colormap: ColormapName::Viridis,
            level: (-90.0, -10.5),
            language: LanguageName::German,
            ..Settings::default()
        };
        let store = Store::load(path.clone());
        assert_eq!(store.get(), Settings::default());
        store.set(changed.clone()).unwrap();
        assert_eq!(Store::load(path).get(), changed);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn damaged_entries_do_not_affect_the_others() {
        let text = br#"{"fftSize": 1000, "window": "hamming", "level": [0, -10],
            "theme": 3, "language": "de", "unknown": true}"#;
        let expected = Settings {
            window: WindowName::Hamming,
            language: LanguageName::German,
            ..Settings::default()
        };
        assert_eq!(Settings::from_json(text), expected);
        assert_eq!(Settings::from_json(b"{\"fftSi"), Settings::default());
        assert_eq!(Settings::from_json(b"[]"), Settings::default());
    }
}

//! Writes small files in the folder of the app.

use std::path::Path;
#[cfg(variant = "direct")]
use std::path::PathBuf;
#[cfg(variant = "direct")]
use std::sync::{Mutex, PoisonError};
use std::{fs, io};

use serde::Serialize;

pub fn write_json(path: &Path, content: &impl Serialize) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // Replacing the file in one step never leaves a half-written one behind.
    let draft = path.with_extension("tmp");
    fs::write(&draft, serde_json::to_vec_pretty(content)?)?;
    fs::rename(draft, path)
}

/// A file that is read again every time, because another window can be a process of its own.
/// If it is missing or damaged, its content is the default.
#[cfg(variant = "direct")]
pub struct SharedFile<T> {
    path: PathBuf,
    /// Taken while the file is changed.
    lock: Mutex<()>,
    content: std::marker::PhantomData<fn() -> T>,
}

#[cfg(variant = "direct")]
impl<T: Default + Serialize + serde::de::DeserializeOwned> SharedFile<T> {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            lock: Mutex::default(),
            content: std::marker::PhantomData,
        }
    }

    pub fn read(&self) -> T {
        fs::read(&self.path)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    pub fn change<R>(&self, change: impl FnOnce(&mut T) -> R) -> io::Result<R> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut content = self.read();
        let result = change(&mut content);
        write_json(&self.path, &content)?;
        Ok(result)
    }
}

//! Writes small files in the folder of the app.

use std::path::Path;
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

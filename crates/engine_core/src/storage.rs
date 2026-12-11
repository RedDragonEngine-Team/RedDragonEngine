//! Shared paths and atomic file publication for engine-generated data.

use anyhow::{Context, Result};
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

/// Default root for regenerable data. Callers with explicit project-local caches
/// can still supply their own paths.
pub fn derived_data_cache_dir() -> PathBuf {
    std::env::var_os("RDE_DDC_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("Saved").join("DDC"))
}

/// Publishes a completed file by renaming a unique sibling temporary file.
pub fn write_atomic(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> Result<()>,
) -> Result<()> {
    let directory = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    path.file_name().context("Output path has no file name")?;
    fs::create_dir_all(directory)?;
    let temporary = directory.join(format!(".rde-{}.tmp", uuid::Uuid::new_v4()));
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let result = (|| {
        let mut writer = BufWriter::new(file);
        write(&mut writer)?;
        writer.flush()?;
        drop(writer);
        fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_preserves_existing_data_if_producer_fails() -> Result<()> {
        let directory = std::env::temp_dir().join(format!("rde-storage-{}", uuid::Uuid::new_v4()));
        let path = directory.join("cache.bin");
        write_atomic(&path, |writer| Ok(writer.write_all(b"old")?))?;

        let interrupted = write_atomic(&path, |writer| {
            writer.write_all(b"incomplete")?;
            anyhow::bail!("producer failed")
        });
        assert!(interrupted.is_err());
        assert_eq!(fs::read(&path)?, b"old");
        assert_eq!(fs::read_dir(&directory)?.count(), 1);

        write_atomic(&path, |writer| Ok(writer.write_all(b"new")?))?;
        assert_eq!(fs::read(&path)?, b"new");
        fs::remove_dir_all(directory)?;
        Ok(())
    }
}

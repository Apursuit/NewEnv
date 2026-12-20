use crate::error::Result;
use std::{fs, path::Path};

#[derive(Debug, Default, Clone, Copy)]
pub struct CacheCleanup {
    pub bytes: u64,
    pub files: u64,
    pub failed: u64,
}

pub fn cache_size(install_root: &Path) -> Result<u64> {
    let mut total = 0;
    for directory in cache_dirs(install_root) {
        total += directory_size(&directory)?;
    }
    Ok(total)
}

pub fn clear_cache(install_root: &Path) -> Result<CacheCleanup> {
    let mut cleanup = CacheCleanup::default();
    for directory in cache_dirs(install_root) {
        clear_directory(&directory, &mut cleanup)?;
    }
    Ok(cleanup)
}

fn cache_dirs(install_root: &Path) -> [std::path::PathBuf; 2] {
    [
        install_root.join("cache").join("downloads"),
        install_root.join("cache").join("tmp"),
    ]
}

fn directory_size(path: &Path) -> Result<u64> {
    if !path.is_dir() {
        return Ok(0);
    }

    let mut total = 0;
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let metadata = entry.metadata()?;
        if metadata.is_dir() {
            total += directory_size(&entry.path())?;
        } else {
            total += metadata.len();
        }
    }
    Ok(total)
}

fn clear_directory(path: &Path, cleanup: &mut CacheCleanup) -> Result<()> {
    if !path.is_dir() {
        return Ok(());
    }

    for entry in fs::read_dir(path)? {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                cleanup.failed += 1;
                continue;
            }
        };
        let entry_path = entry.path();
        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(_) => {
                cleanup.failed += 1;
                continue;
            }
        };

        if metadata.is_dir() {
            clear_directory(&entry_path, cleanup)?;
            if fs::remove_dir(&entry_path).is_err() {
                cleanup.failed += 1;
            }
        } else {
            match fs::remove_file(&entry_path) {
                Ok(()) => {
                    cleanup.bytes += metadata.len();
                    cleanup.files += 1;
                }
                Err(_) => cleanup.failed += 1,
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clears_downloads_and_temporary_files() {
        let root = std::env::temp_dir().join(format!("newenv-cache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let downloads = root.join("cache").join("downloads");
        let temporary = root.join("cache").join("tmp");
        fs::create_dir_all(&downloads).unwrap();
        fs::create_dir_all(&temporary).unwrap();
        fs::write(downloads.join("archive.zip"), b"12345").unwrap();
        fs::write(temporary.join("part.bin"), b"123").unwrap();

        assert_eq!(cache_size(&root).unwrap(), 8);
        let cleanup = clear_cache(&root).unwrap();
        assert_eq!(cleanup.files, 2);
        assert_eq!(cleanup.bytes, 8);
        assert_eq!(cleanup.failed, 0);
        assert_eq!(cache_size(&root).unwrap(), 0);

        fs::remove_dir_all(&root).unwrap();
    }
}

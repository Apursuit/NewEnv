use crate::error::Result;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};
use time::OffsetDateTime;

const NORMAL_LOG: &str = "app.log";
const ERROR_LOG: &str = "error.log";
/// Rotate a log once it grows past this size so the files cannot grow forever.
const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;
/// Only read the tail of a log; keeps memory bounded regardless of file size.
const MAX_TAIL_BYTES: u64 = 256 * 1024;

#[derive(Debug, Default, Clone)]
pub struct Logs {
    pub normal: String,
    pub errors: String,
}

pub fn log_info(install_root: &Path, message: &str) -> Result<()> {
    write_log(install_root, NORMAL_LOG, "INFO", message)
}

pub fn log_error(install_root: &Path, message: &str) -> Result<()> {
    write_log(install_root, ERROR_LOG, "ERROR", message)
}

fn write_log(install_root: &Path, file_name: &str, level: &str, message: &str) -> Result<()> {
    let directory = install_root.join("logs");
    fs::create_dir_all(&directory)?;

    let timestamp = {
        let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            now.year(),
            u8::from(now.month()),
            now.day(),
            now.hour(),
            now.minute(),
            now.second()
        )
    };
    let message = message.replace('\r', " ").replace('\n', " ");
    let line = format!("[{timestamp}] {level} {message}\n");

    rotate_if_needed(&directory, file_name);

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(directory.join(file_name))?;
    file.write_all(line.as_bytes())?;
    Ok(())
}

pub fn read_logs(install_root: &Path, max_lines: usize) -> Result<Logs> {
    migrate_legacy_logs(install_root);
    let directory = install_root.join("logs");
    Ok(Logs {
        normal: read_tail(&directory.join(NORMAL_LOG), max_lines)?,
        errors: read_tail(&directory.join(ERROR_LOG), max_lines)?,
    })
}

pub fn clear_logs(install_root: &Path) -> Result<()> {
    clear_log(install_root, false)?;
    clear_log(install_root, true)?;
    Ok(())
}

pub fn clear_log(install_root: &Path, errors: bool) -> Result<()> {
    migrate_legacy_logs(install_root);
    let directory = install_root.join("logs");
    let file_name = if errors { ERROR_LOG } else { NORMAL_LOG };
    let path = directory.join(file_name);
    if path.is_file() {
        // Truncate instead of deleting so the log files stay in place with
        // fixed names whether or not new entries are written afterwards.
        fs::write(&path, b"")?;
    }
    Ok(())
}

/// Older builds wrote `devhub.log` / `devhub-error.log`. Rename them in place
/// so the log page keeps showing previous history after the file names change.
fn migrate_legacy_logs(install_root: &Path) {
    let directory = install_root.join("logs");
    for (legacy, current) in [("devhub.log", NORMAL_LOG), ("devhub-error.log", ERROR_LOG)] {
        let legacy_path = directory.join(legacy);
        let current_path = directory.join(current);
        if legacy_path.is_file() && !current_path.exists() {
            let _ = fs::rename(&legacy_path, &current_path);
        }
    }
}

/// Rename `<file>` to `<file>.1` when it exceeds `MAX_LOG_BYTES`, keeping the
/// previous generation and starting a fresh file.
fn rotate_if_needed(directory: &Path, file_name: &str) {
    let path = directory.join(file_name);
    let Ok(meta) = fs::metadata(&path) else {
        return;
    };
    if meta.len() <= MAX_LOG_BYTES {
        return;
    }
    let rotated = directory.join(format!("{file_name}.1"));
    let _ = fs::remove_file(&rotated);
    let _ = fs::rename(&path, &rotated);
}

fn read_tail(path: &Path, max_lines: usize) -> Result<String> {
    let meta = match fs::metadata(path) {
        Ok(meta) if meta.is_file() => meta,
        _ => return Ok(String::new()),
    };
    let len = meta.len();
    let start = len.saturating_sub(MAX_TAIL_BYTES);

    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(start))?;
    let mut buffer = Vec::with_capacity((len - start) as usize);
    file.read_to_end(&mut buffer)?;

    let content = String::from_utf8_lossy(&buffer);
    let mut lines = content.lines().collect::<Vec<_>>();
    // A tail cut can start mid-line; drop that partial first line.
    if start > 0 && !lines.is_empty() {
        lines.remove(0);
    }
    let begin = lines.len().saturating_sub(max_lines);
    Ok(lines[begin..].join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_info_and_error_logs() {
        let root = std::env::temp_dir().join(format!("devhub-logs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        log_info(&root, "normal line").unwrap();
        log_error(&root, "error line").unwrap();

        let logs = read_logs(&root, 100).unwrap();
        assert!(logs.normal.contains("normal line"));
        assert!(!logs.normal.contains("error line"));
        assert!(logs.errors.contains("error line"));
        assert!(!logs.errors.contains("normal line"));

        clear_log(&root, false).unwrap();
        let logs = read_logs(&root, 100).unwrap();
        assert!(logs.normal.is_empty());
        assert!(logs.errors.contains("error line"));

        clear_log(&root, true).unwrap();
        let logs = read_logs(&root, 100).unwrap();
        assert!(logs.normal.is_empty());
        assert!(logs.errors.is_empty());

        fs::remove_dir_all(&root).unwrap();
    }
}

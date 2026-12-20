use crate::error::{NewEnvError, Result};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs::{self, File, TryLockError},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
use time::{OffsetDateTime, UtcOffset};

thread_local! {
    static HELD: RefCell<HashMap<PathBuf, Weak<File>>> = RefCell::new(HashMap::new());
}

// Never unlink the sidecar: another process may already have opened it.
// Nested saves on this thread share the outer read-modify-write lock.
pub(crate) fn lock(path: &Path) -> Result<Rc<File>> {
    let sidecar = path.with_added_extension("lock");
    if let Some(file) = HELD.with(|held| held.borrow().get(&sidecar).and_then(Weak::upgrade)) {
        return Ok(file);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = Rc::new(File::options().read(true).write(true).create(true)
        .truncate(false).open(&sidecar)?);
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(TryLockError::Error(err)) => return Err(err.into()),
            Err(TryLockError::WouldBlock) if start.elapsed() < Duration::from_secs(3) =>
                std::thread::sleep(Duration::from_millis(30)),
            Err(_) => return Err(NewEnvError::Blocked(format!("文件正在使用，请稍后重试：{}", path.display()))),
        }
    }
    HELD.with(|held| {
        let mut map = held.borrow_mut();
        map.retain(|_, weak| weak.strong_count() > 0);
        map.insert(sidecar, Rc::downgrade(&file));
    });
    Ok(file)
}

pub(crate) fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let (tmp, mut file) = loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_added_extension(format!("{}.{id}.tmp", std::process::id()));
        match File::create_new(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    };
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if let Err(err) = result.and_then(|_| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(tmp);
        return Err(err.into());
    }
    Ok(())
}

pub(crate) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

pub(crate) fn optional<T>(value: Result<T>) -> Result<Option<T>> {
    match value {
        Err(NewEnvError::Io(e)) if e.kind() == ErrorKind::NotFound => Ok(None),
        other => other.map(Some),
    }
}

fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    let mut data = serde_json::to_vec_pretty(value)?;
    data.push(b'\n');
    Ok(data)
}

pub(crate) fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let _guard = lock(path)?;
    replace(path, &encode(value)?)
}

// Check the on-disk version before deserialization can migrate or discard it.
fn decode<T: DeserializeOwned>(path: &Path, bytes: &[u8], max: u32) -> Result<T> {
    let raw: serde_json::Value = serde_json::from_slice(bytes)?;
    if let Some(version) = raw.get("schemaVersion") {
        if !matches!(version.as_u64(), Some(v) if (1..=u64::from(max)).contains(&v)) {
            return Err(NewEnvError::Unsupported(format!("{} schemaVersion: {version}", path.display())));
        }
    }
    // StateWire has defaults for legacy keys. An unrelated object must
    // not deserialize as an empty installation and replace the backup.
    if path.file_name().is_some_and(|name| name == "state.json" || name == "state.json.bak")
        && !["installed", "active", "javaHome", "envOwnership"].iter().any(|key| raw.get(key).is_some())
    {
        return Err(NewEnvError::Json(serde::de::Error::custom("缺少安装状态字段")));
    }
    Ok(serde_json::from_slice(bytes)?)
}

fn checked<T: DeserializeOwned>(path: &Path, max: u32) -> Result<(T, Vec<u8>)> {
    let bytes = fs::read(path)?;
    Ok((decode(path, &bytes, max)?, bytes))
}

pub(crate) fn read_protected<T: DeserializeOwned>(path: &Path, max: u32) -> Result<T> {
    let backup = path.with_added_extension("bak");
    match checked(path, max) {
        Ok((value, _)) => return Ok(value),
        Err(NewEnvError::Json(_)) => (),
        Err(NewEnvError::Io(e)) if e.kind() == ErrorKind::NotFound && backup.try_exists()? => (),
        Err(e) => return Err(e),
    }
    let _guard = lock(path)?;
    match optional(checked(path, max)) {
        Ok(Some((value, _))) => return Ok(value),
        Ok(None) | Err(NewEnvError::Json(_)) => (),
        Err(e) => return Err(e),
    }
    let (value, bytes) = checked(&backup, max).map_err(|e|
        NewEnvError::Blocked(format!("{} 无法读取，备份不可用：{e}", path.display())))?;
    replace(path, &bytes).map_err(|e|
        NewEnvError::Blocked(format!("恢复 {} 失败：{e}", path.display())))?;
    Ok(value)
}

pub(crate) fn write_protected<T: Serialize + DeserializeOwned>(path: &Path, value: &T, max: u32) -> Result<()> {
    let _guard = lock(path)?;
    let bytes = encode(value)?;
    decode::<T>(path, &bytes, max)?;
    let backup = path.with_added_extension("bak");
    if let Some((_, previous)) = optional(checked::<T>(path, max))? {
        if previous == bytes && checked::<T>(&backup, max).is_ok() {
            return Ok(());
        }
        replace(&backup, &previous)?;
    } else if backup.try_exists()? {
        return Err(NewEnvError::Blocked(format!("请重新加载配置：{}", path.display())));
    } else {
        replace(path, &bytes)?;
        return replace(&backup, &bytes);
    }
    replace(path, &bytes)
}

/// 1024 进制，符号用 GB/MB/KB 对齐任务管理器。
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    let bytes = bytes as f64;
    if bytes >= GB {
        format!("{:.1} GB", bytes / GB)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes / MB)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes / KB)
    } else {
        format!("{bytes:.0} B")
    }
}

pub fn unix_now_seconds() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}

pub fn format_unix_local(unix_seconds: i64) -> String {
    let offset = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
    match OffsetDateTime::from_unix_timestamp(unix_seconds) {
        Ok(value) => {
            let value = value.to_offset(offset);
            format!(
                "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                value.year(),
                u8::from(value.month()),
                value.day(),
                value.hour(),
                value.minute(),
                value.second()
            )
        }
        Err(_) => "—".to_string(),
    }
}

pub fn format_duration_ms(ms: u64) -> String {
    if ms < 60_000 {
        format!("{:.1} 秒", ms as f64 / 1000.0)
    } else if ms < 3_600_000 {
        format!("{} 分 {:02} 秒", ms / 60_000, (ms % 60_000) / 1000)
    } else {
        format!(
            "{} 小时 {:02} 分",
            ms / 3_600_000,
            (ms % 3_600_000) / 60_000
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{format_bytes, format_duration_ms};

    #[test]
    fn formats_1024_based_units() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1024 * 1024 - 1), "1024.0 KB");
        assert_eq!(format_bytes(1024 * 1024), "1.0 MB");
        assert_eq!(format_bytes(1024 * 1024 * 1024), "1.0 GB");
        assert_eq!(format_bytes(758_421_073), "723.3 MB");
    }

    #[test]
    fn formats_elapsed_durations() {
        assert_eq!(format_duration_ms(1500), "1.5 秒");
        assert_eq!(format_duration_ms(65_000), "1 分 05 秒");
        assert_eq!(format_duration_ms(3_665_000), "1 小时 01 分");
    }
}

use crate::error::Result;
use serde::{Serialize, de::DeserializeOwned};
use std::{fs, path::Path};
use time::{OffsetDateTime, UtcOffset};

pub(crate) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let data = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&data)?)
}

pub(crate) fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let data = serde_json::to_string_pretty(value)? + "\n";
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;

    if path.exists() {
        fs::remove_file(path)?;
    }
    fs::rename(tmp, path)?;
    Ok(())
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

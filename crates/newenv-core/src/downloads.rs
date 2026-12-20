//! Persisted snapshot of in-flight downloads.
//!
//! The authoritative state is the set of `.part` files in
//! `cache/downloads`: a file exists exactly while a download is incomplete.
//! This module reads that directory and writes a snapshot to
//! `config/downloads.json` so the download page can show what is resumable
//! after a restart, including which runtime/version each partial belongs to.
//!
//! The snapshot is a derived view. It is rewritten on every scan and never
//! treated as the source of truth, so a stale or missing JSON file cannot
//! make the UI claim a download that the disk does not have.

use crate::{
    error::Result,
    manifest,
    util,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

/// Current snapshot schema. Bumped when the meaning or type of a field
/// changes; an older derived snapshot is discarded and rebuilt on refresh.
pub const SNAPSHOT_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRecord {
    pub file_name: String,
    pub partial_path: PathBuf,
    pub downloaded: u64,
    /// Total size declared by the manifest, when the partial maps to a known
    /// artifact. `None` means the file is no longer in any manifest.
    pub total: Option<u64>,
    pub runtime: Option<String>,
    pub version: Option<String>,
    pub variant: Option<String>,
    /// Last write time of the `.part` file as RFC 3339 UTC. `None` when the
    /// filesystem does not expose a modification time.
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSnapshot {
    pub schema_version: u32,
    #[serde(default)]
    pub records: Vec<DownloadRecord>,
}

/// Persisted download-manager job history schema. Unlike `downloads.json`
/// (a derived snapshot of `*.part` files), this file stores the user-visible
/// job records including finished/failed rows and their peak speed.
pub const HISTORY_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadHistoryJob {
    pub id: u64,
    pub runtime: String,
    pub version: String,
    pub variant: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub peak_speed: u64,
    pub phase: String,
    pub source: String,
    pub source_url: String,
    /// `running`, `paused`, `finished`, or `failed`.
    pub status: String,
    /// Unix epoch seconds when the job started.
    #[serde(default)]
    pub started_at: Option<i64>,
    /// Unix epoch seconds when the job finished or failed.
    #[serde(default)]
    pub finished_at: Option<i64>,
    /// Active downloading duration in milliseconds (pause time excluded).
    #[serde(default)]
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadHistory {
    pub schema_version: u32,
    #[serde(default)]
    pub jobs: Vec<DownloadHistoryJob>,
}

impl Default for DownloadHistory {
    fn default() -> Self {
        Self {
            schema_version: HISTORY_SCHEMA_VERSION,
            jobs: Vec::new(),
        }
    }
}

pub fn history_path(install_root: &Path) -> PathBuf {
    install_root.join("config").join("download-history.json")
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryHeader {
    schema_version: u32,
}

pub fn read_history(install_root: &Path) -> Result<DownloadHistory> {
    let path = history_path(install_root);
    if !path.exists() {
        return Ok(DownloadHistory::default());
    }
    let header: HistoryHeader = util::read_json(&path)?;
    if header.schema_version != HISTORY_SCHEMA_VERSION {
        return Ok(DownloadHistory::default());
    }
    let history: DownloadHistory = util::read_json(&path)?;
    Ok(history)
}

pub fn write_history(install_root: &Path, jobs: Vec<DownloadHistoryJob>) -> Result<()> {
    let history = DownloadHistory {
        schema_version: HISTORY_SCHEMA_VERSION,
        jobs,
    };
    util::write_json_atomic(&history_path(install_root), &history)
}

pub fn snapshot_path(install_root: &Path) -> PathBuf {
    install_root.join("config").join("downloads.json")
}

pub fn downloads_dir(install_root: &Path) -> PathBuf {
    install_root.join("cache").join("downloads")
}

/// Every `.part` file currently in the cache, with the artifact it belongs to
/// resolved from the manifest when possible.
pub fn scan_partials(install_root: &Path) -> Vec<DownloadRecord> {
    let dir = downloads_dir(install_root);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };

    let mut records = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(partial_name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        // Partials are written with `Path::with_extension("part")`, which
        // *replaces* the extension: `archive.zip` becomes `archive.part`.
        // Drop `.part` to recover the original stem, then match on the stem
        // rather than the full name.
        let Some(stem) = partial_name.strip_suffix(".part") else {
            continue;
        };
        let file_name = stem.to_string();
        let downloaded = fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
        let updated_at = fs::metadata(&path)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(format_system_time);
        let owner = manifest::artifact_owner_by_stem(stem);
        records.push(DownloadRecord {
            file_name,
            partial_path: path.clone(),
            downloaded,
            total: owner.as_ref().map(|entry| entry.size),
            runtime: owner.as_ref().map(|entry| entry.runtime.clone()),
            version: owner.as_ref().map(|entry| entry.version.clone()),
            variant: owner.as_ref().map(|entry| entry.variant.clone()),
            updated_at,
        });
    }

    records.sort_by(|left, right| left.file_name.cmp(&right.file_name));
    records
}

fn format_system_time(time: std::time::SystemTime) -> Option<String> {
    OffsetDateTime::from(time).format(&Rfc3339).ok()
}

/// Rewrite `config/downloads.json` from the current `.part` files.
/// Returns the snapshot that was written.
pub fn refresh_snapshot(install_root: &Path) -> Result<DownloadSnapshot> {
    let _guard = util::lock(&snapshot_path(install_root))?;
    let snapshot = DownloadSnapshot {
        schema_version: SNAPSHOT_SCHEMA_VERSION,
        records: scan_partials(install_root),
    };
    util::write_json_atomic(&snapshot_path(install_root), &snapshot)?;
    Ok(snapshot)
}

/// Read the last snapshot. Callers that need live data should use
/// [`refresh_snapshot`]; this only exists to show a fast first paint.
///
/// A snapshot written with an older schema is derived data from a previous
/// build, so it is treated as empty rather than mixed with current records.
pub fn read_snapshot(install_root: &Path) -> Result<DownloadSnapshot> {
    let snapshot: DownloadSnapshot = util::read_json(&snapshot_path(install_root))?;
    if snapshot.schema_version != SNAPSHOT_SCHEMA_VERSION {
        return Ok(DownloadSnapshot {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            records: Vec::new(),
        });
    }
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("newenv-downloads-{tag}-{}", std::process::id()))
    }

    #[test]
    fn scans_only_part_files_and_reports_sizes() {
        let root = temp_root("scan");
        let dir = downloads_dir(&root);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("archive.part"), b"0123456789").unwrap();
        fs::write(dir.join("archive.zip"), b"done").unwrap();
        fs::write(dir.join("notes.txt"), b"ignore").unwrap();

        let records = scan_partials(&root);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].file_name, "archive");
        assert_eq!(records[0].downloaded, 10);
        let updated_at = records[0]
            .updated_at
            .as_deref()
            .expect("partial should expose its modification time");
        OffsetDateTime::parse(updated_at, &Rfc3339).expect("updatedAt must be RFC 3339");

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn refresh_writes_a_then_empty_snapshot_after_cleanup() {
        let root = temp_root("refresh");
        let dir = downloads_dir(&root);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("partial.part"), b"abc").unwrap();

        let snapshot = refresh_snapshot(&root).unwrap();
        assert_eq!(snapshot.records.len(), 1);
        assert!(snapshot_path(&root).is_file());

        fs::remove_file(dir.join("partial.part")).unwrap();
        let snapshot = refresh_snapshot(&root).unwrap();
        assert!(snapshot.records.is_empty(), "stale records must disappear");

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn unknown_partials_keep_the_file_name_but_no_metadata() {
        let root = temp_root("unknown");
        let dir = downloads_dir(&root);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&dir).unwrap();
        // Real layout: `mystery.bin` downloads to `mystery.part`.
        fs::write(dir.join("mystery.part"), b"xy").unwrap();

        let records = scan_partials(&root);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].file_name, "mystery");
        assert!(records[0].total.is_none());
        assert!(records[0].runtime.is_none());

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn partial_names_use_the_replaced_extension_form() {
        // `Path::with_extension("part")` replaces the extension, so a download
        // of `llvm-mingw-20261202-ucrt-x86_64.zip` leaves
        // `llvm-mingw-20261202-ucrt-x86_64.part`. Scanning must still resolve
        // the owning artifact by stem, otherwise the row shows 未知来源.
        let root = temp_root("stem");
        let dir = downloads_dir(&root);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("llvm-mingw-20261202-ucrt-x86_64.part"),
            b"partial",
        )
        .unwrap();

        let records = scan_partials(&root);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].runtime.as_deref(), Some("llvm-mingw"));
        assert_eq!(records[0].version.as_deref(), Some("20261202"));
        assert_eq!(records[0].total, Some(190692164));

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn history_round_trips_and_handles_missing_or_old_schema() {
        let root = temp_root("history");
        let _ = fs::remove_dir_all(&root);
        assert!(read_history(&root).unwrap().jobs.is_empty());

        let jobs = vec![DownloadHistoryJob {
            id: 7,
            runtime: "go".into(),
            version: "1.27.5".into(),
            variant: "amd64".into(),
            downloaded: 0,
            total: None,
            peak_speed: 4_000_000,
            phase: "已完成".into(),
            source: "official".into(),
            source_url: "https://go.dev/dl/go1.27.5.windows-amd64.zip".into(),
            status: "finished".into(),
            started_at: Some(1_797_000_000),
            finished_at: Some(1_797_000_075),
            duration_ms: 75_000,
        }];
        write_history(&root, jobs.clone()).unwrap();
        let loaded = read_history(&root).unwrap();
        assert_eq!(loaded.jobs, jobs);

        fs::write(
            history_path(&root),
            r#"{"schemaVersion":999,"jobs":[{"id":1}]}"#,
        )
        .unwrap();
        assert!(read_history(&root).unwrap().jobs.is_empty());

        fs::remove_dir_all(&root).unwrap();
    }
}

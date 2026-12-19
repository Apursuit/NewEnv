use crate::{error::Result, util};
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub const STATE_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeKey {
    pub version: String,
    pub variant: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledRuntime {
    pub runtime: String,
    pub version: String,
    pub variant: String,
    pub path: PathBuf,
    pub source_url: String,
    pub sha256: String,
    pub installed_at: String,
    pub status: String,
    pub commands: BTreeMap<String, String>,
}

/// Legacy Java-specific backup record, kept only for reading old state files.
/// New states store managed variables in [`State::env_ownership`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaHomeBackup {
    #[serde(default)]
    pub taken_over: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_path: Option<PathBuf>,
}

impl JavaHomeBackup {
    fn has_data(&self) -> bool {
        self.taken_over || self.original.is_some() || self.managed_path.is_some()
    }
}

/// Ownership record for a user-level environment variable managed by DevHub.
/// Keyed by variable name in [`State::env_ownership`].
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EnvOwnership {
    #[serde(default)]
    pub runtime: String,
    #[serde(default)]
    pub taken_over: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_value: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub schema_version: u32,
    pub active: BTreeMap<String, RuntimeKey>,
    pub installed: Vec<InstalledRuntime>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env_ownership: BTreeMap<String, EnvOwnership>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StateWire {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    active: BTreeMap<String, RuntimeKey>,
    #[serde(default)]
    installed: Vec<InstalledRuntime>,
    #[serde(default)]
    env_ownership: BTreeMap<String, EnvOwnership>,
    #[serde(default)]
    java_home: Option<JavaHomeBackup>,
}

impl<'de> Deserialize<'de> for State {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let wire = StateWire::deserialize(deserializer)?;
        let _ = wire.schema_version;
        let mut env_ownership = wire.env_ownership;
        if let Some(backup) = wire.java_home.filter(JavaHomeBackup::has_data) {
            if !env_ownership.contains_key("JAVA_HOME") {
                env_ownership.insert(
                    "JAVA_HOME".to_string(),
                    EnvOwnership {
                        runtime: "java".to_string(),
                        taken_over: backup.taken_over,
                        original: backup.original,
                        managed_value: backup
                            .managed_path
                            .map(|path| path.to_string_lossy().into_owned()),
                    },
                );
            }
        }
        Ok(State {
            schema_version: STATE_SCHEMA_VERSION,
            active: wire.active,
            installed: wire.installed,
            env_ownership,
        })
    }
}

impl State {
    pub fn empty() -> Self {
        Self {
            schema_version: STATE_SCHEMA_VERSION,
            active: BTreeMap::new(),
            installed: Vec::new(),
            env_ownership: BTreeMap::new(),
        }
    }

    pub fn load(install_root: &Path) -> Result<Self> {
        util::read_protected(&state_path(install_root), STATE_SCHEMA_VERSION)
    }

    pub fn save(&self, install_root: &Path) -> Result<()> {
        util::write_protected(&state_path(install_root), self, STATE_SCHEMA_VERSION)
    }
}

pub fn state_path(install_root: &Path) -> PathBuf {
    install_root.join("config").join("state.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_java_home_backup() {
        let legacy = r#"{
            "schemaVersion": 1,
            "active": {},
            "installed": [],
            "javaHome": {
                "takenOver": true,
                "original": "C:\\Java\\jdk-17",
                "managedPath": "C:\\DevHub\\versions\\java\\21.0.13.1+2-temurin-x64"
            }
        }"#;
        let state: State = serde_json::from_str(legacy).unwrap();
        assert_eq!(state.schema_version, STATE_SCHEMA_VERSION);
        let ownership = state.env_ownership.get("JAVA_HOME").unwrap();
        assert_eq!(ownership.runtime, "java");
        assert!(ownership.taken_over);
        assert_eq!(ownership.original.as_deref(), Some("C:\\Java\\jdk-17"));
        assert_eq!(
            ownership.managed_value.as_deref(),
            Some("C:\\DevHub\\versions\\java\\21.0.13.1+2-temurin-x64")
        );

        let saved: serde_json::Value = serde_json::to_value(&state).unwrap();
        assert_eq!(saved["schemaVersion"], 2);
        assert!(saved.get("javaHome").is_none());
        assert_eq!(saved["envOwnership"]["JAVA_HOME"]["runtime"], "java");
    }

    #[test]
    fn empty_state_round_trips_without_legacy_fields() {
        let text = serde_json::to_string(&State::empty()).unwrap();
        let parsed: State = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed.schema_version, STATE_SCHEMA_VERSION);
        assert!(parsed.active.is_empty());
        assert!(parsed.installed.is_empty());
        assert!(parsed.env_ownership.is_empty());
    }
}

use crate::{error::Result, util};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn cache_enabled_default() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default = "cache_enabled_default")]
    pub cache_enabled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cache_enabled: true,
        }
    }
}

impl Settings {
    pub fn load(install_root: &Path) -> Result<Self> {
        let path = settings_path(install_root);
        if !path.is_file() {
            return Ok(Self::default());
        }
        util::read_json(&path)
    }

    pub fn save(&self, install_root: &Path) -> Result<()> {
        let path = settings_path(install_root);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        util::write_json_atomic(&path, self)
    }
}

pub fn settings_path(install_root: &Path) -> PathBuf {
    install_root.join("config").join("settings.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_enabled_and_roundtrips() {
        let root = std::env::temp_dir().join(format!("devhub-settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let settings = Settings::load(&root).unwrap();
        assert!(settings.cache_enabled);

        let settings = Settings {
            cache_enabled: false,
        };
        settings.save(&root).unwrap();
        assert!(!Settings::load(&root).unwrap().cache_enabled);

        fs::remove_dir_all(&root).unwrap();
    }
}

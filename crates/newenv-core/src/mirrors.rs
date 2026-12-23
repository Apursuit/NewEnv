use crate::{error::Result, util};
use serde::{Deserialize, Serialize};
use std::{fs, io::ErrorKind, path::{Path, PathBuf}};

pub const MIRRORS_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy)]
pub struct MirrorPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub url: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct MirrorManager {
    pub id: &'static str,
    pub label: &'static str,
    pub presets: &'static [MirrorPreset],
}

const PIP_PRESETS: &[MirrorPreset] = &[
    MirrorPreset {
        id: "tsinghua",
        label: "清华 TUNA",
        url: "https://pypi.tuna.tsinghua.edu.cn/simple",
    },
    MirrorPreset {
        id: "ustc",
        label: "中科大 USTC",
        url: "https://pypi.mirrors.ustc.edu.cn/simple",
    },
    MirrorPreset {
        id: "aliyun",
        label: "阿里云",
        url: "https://mirrors.aliyun.com/pypi/simple/",
    },
    MirrorPreset {
        id: "tencent",
        label: "腾讯云",
        url: "https://mirrors.cloud.tencent.com/pypi/simple",
    },
    MirrorPreset {
        id: "huaweicloud",
        label: "华为云",
        url: "https://repo.huaweicloud.com/repository/pypi/simple",
    },
    MirrorPreset {
        id: "bfsu",
        label: "北外 BFSU",
        url: "https://mirrors.bfsu.edu.cn/pypi/web/simple",
    },
    MirrorPreset {
        id: "nju",
        label: "南京大学",
        url: "https://mirror.nju.edu.cn/pypi/web/simple",
    },
];

const NPM_PRESETS: &[MirrorPreset] = &[
    MirrorPreset {
        id: "npmmirror",
        label: "npmmirror",
        url: "https://registry.npmmirror.com",
    },
    MirrorPreset {
        id: "tencent",
        label: "腾讯云",
        url: "https://mirrors.cloud.tencent.com/npm/",
    },
    MirrorPreset {
        id: "huaweicloud",
        label: "华为云",
        url: "https://repo.huaweicloud.com/repository/npm/",
    },
];

const MAVEN_PRESETS: &[MirrorPreset] = &[
    MirrorPreset {
        id: "aliyun",
        label: "阿里云",
        url: "https://maven.aliyun.com/repository/public",
    },
    MirrorPreset {
        id: "tencent",
        label: "腾讯云",
        url: "https://mirrors.cloud.tencent.com/nexus/repository/maven-public/",
    },
    MirrorPreset {
        id: "huaweicloud",
        label: "华为云",
        url: "https://repo.huaweicloud.com/repository/maven/",
    },
];

const COMPOSER_PRESETS: &[MirrorPreset] = &[
    MirrorPreset {
        id: "aliyun",
        label: "阿里云",
        url: "https://mirrors.aliyun.com/composer/",
    },
    MirrorPreset {
        id: "tencent",
        label: "腾讯云",
        url: "https://mirrors.cloud.tencent.com/composer/",
    },
    MirrorPreset {
        id: "huaweicloud",
        label: "华为云",
        url: "https://repo.huaweicloud.com/repository/php/",
    },
];

pub const MIRROR_MANAGERS: &[MirrorManager] = &[
    MirrorManager {
        id: "pip",
        label: "pip",
        presets: PIP_PRESETS,
    },
    MirrorManager {
        id: "npm",
        label: "npm",
        presets: NPM_PRESETS,
    },
    MirrorManager {
        id: "maven",
        label: "Maven",
        presets: MAVEN_PRESETS,
    },
    MirrorManager {
        id: "composer",
        label: "Composer",
        presets: COMPOSER_PRESETS,
    },
];

pub fn mirror_manager(id: &str) -> Option<&'static MirrorManager> {
    MIRROR_MANAGERS.iter().find(|manager| manager.id == id)
}

pub fn mirror_preset(manager_id: &str, preset_id: &str) -> Option<&'static MirrorPreset> {
    mirror_manager(manager_id)?
        .presets
        .iter()
        .find(|preset| preset.id == preset_id)
}

fn default_schema_version() -> u32 {
    MIRRORS_SCHEMA_VERSION
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MirrorSettings {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub npm: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maven: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composer: Option<String>,
}

impl Default for MirrorSettings {
    fn default() -> Self {
        Self {
            schema_version: MIRRORS_SCHEMA_VERSION,
            pip: None,
            npm: None,
            maven: None,
            composer: None,
        }
    }
}

impl MirrorSettings {
    pub fn load(install_root: &Path) -> Result<Self> {
        let path = mirrors_settings_path(install_root);
        Ok(util::optional(util::read_protected::<Self>(
            &path,
            MIRRORS_SCHEMA_VERSION,
        ))?
        .unwrap_or_default())
    }

    pub fn save(&self, install_root: &Path) -> Result<()> {
        util::write_protected(
            &mirrors_settings_path(install_root),
            self,
            MIRRORS_SCHEMA_VERSION,
        )
    }

    pub fn selection(&self, manager_id: &str) -> Option<&str> {
        match manager_id {
            "pip" => self.pip.as_deref(),
            "npm" => self.npm.as_deref(),
            "maven" => self.maven.as_deref(),
            "composer" => self.composer.as_deref(),
            _ => None,
        }
    }

    pub fn active_preset(&self, manager_id: &str) -> Option<&'static MirrorPreset> {
        self.selection(manager_id)
            .and_then(|preset_id| mirror_preset(manager_id, preset_id))
    }

    pub fn set_selection(&mut self, manager_id: &str, preset_id: Option<&str>) -> Result<()> {
        if mirror_manager(manager_id).is_none() {
            return Err(crate::error::NewEnvError::Unsupported(format!(
                "unknown package manager: {manager_id}"
            )));
        }
        if let Some(id) = preset_id {
            if mirror_preset(manager_id, id).is_none() {
                return Err(crate::error::NewEnvError::Unsupported(format!(
                    "unknown mirror preset {id} for {manager_id}"
                )));
            }
        }
        let value = preset_id.map(str::to_string);
        match manager_id {
            "pip" => self.pip = value,
            "npm" => self.npm = value,
            "maven" => self.maven = value,
            "composer" => self.composer = value,
            _ => unreachable!(),
        }
        Ok(())
    }

    pub fn update_selection(
        install_root: &Path,
        manager_id: &str,
        preset_id: Option<&str>,
    ) -> Result<Self> {
        let mut settings = Self::load(install_root)?;
        settings.set_selection(manager_id, preset_id)?;
        settings.save(install_root)?;
        settings.sync_files(install_root)?;
        Ok(settings)
    }

    pub fn active_preset_for(
        install_root: &Path,
        manager_id: &str,
    ) -> Result<Option<&'static MirrorPreset>> {
        Ok(Self::load(install_root)?.active_preset(manager_id))
    }

    /// Regenerate the format-specific config files under `config/mirrors/`.
    /// Disabled managers remove the generated file so stale mirrors cannot be
    /// picked up by a later run.
    pub fn sync_files(&self, install_root: &Path) -> Result<()> {
        let dir = mirrors_dir(install_root);
        fs::create_dir_all(&dir)?;

        sync_text_file(
            &pip_config_path(install_root),
            self.active_preset("pip")
                .map(|preset| format!("[global]\nindex-url = {}\n", preset.url)),
        )?;
        sync_text_file(
            &npm_config_path(install_root),
            self.active_preset("npm")
                .map(|preset| format!("registry={}\n", preset.url)),
        )?;
        sync_text_file(
            &maven_settings_path(install_root),
            self.active_preset("maven")
                .map(|preset| maven_settings_xml(preset.url)),
        )?;

        let composer_dir = composer_home_path(install_root);
        let composer_config = composer_dir.join("config.json");
        if let Some(preset) = self.active_preset("composer") {
            fs::create_dir_all(&composer_dir)?;
            let body = serde_json::json!({
                "repositories": {
                    "packagist": {
                        "type": "composer",
                        "url": preset.url
                    }
                }
            });
            let mut text = serde_json::to_string_pretty(&body)?;
            text.push('\n');
            sync_text_file(&composer_config, Some(text))?;
        } else {
            sync_text_file(&composer_config, None)?;
        }
        Ok(())
    }
}

fn sync_text_file(path: &Path, content: Option<String>) -> Result<()> {
    match content {
        Some(text) => util::replace(path, text.as_bytes()),
        None => match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err.into()),
        },
    }
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn maven_settings_xml(url: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<settings xmlns="http://maven.apache.org/SETTINGS/1.0.0"
          xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
          xsi:schemaLocation="http://maven.apache.org/SETTINGS/1.0.0 https://maven.apache.org/xsd/settings-1.0.0.xsd">
  <mirrors>
    <mirror>
      <id>newenv-mirror</id>
      <mirrorOf>central</mirrorOf>
      <name>NewEnv Maven Mirror</name>
      <url>{}</url>
    </mirror>
  </mirrors>
</settings>
"#,
        xml_escape(url)
    )
}

pub fn mirrors_settings_path(install_root: &Path) -> PathBuf {
    install_root.join("config").join("mirrors.json")
}

pub fn mirrors_dir(install_root: &Path) -> PathBuf {
    install_root.join("config").join("mirrors")
}

pub fn pip_config_path(install_root: &Path) -> PathBuf {
    mirrors_dir(install_root).join("pip.ini")
}

pub fn npm_config_path(install_root: &Path) -> PathBuf {
    mirrors_dir(install_root).join("npmrc")
}

pub fn maven_settings_path(install_root: &Path) -> PathBuf {
    mirrors_dir(install_root).join("maven-settings.xml")
}

pub fn composer_home_path(install_root: &Path) -> PathBuf {
    mirrors_dir(install_root).join("composer")
}

pub fn composer_config_path(install_root: &Path) -> PathBuf {
    composer_home_path(install_root).join("config.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_ids_are_unique_per_manager() {
        for manager in MIRROR_MANAGERS {
            assert!(!manager.presets.is_empty(), "{} has no presets", manager.id);
            for (index, preset) in manager.presets.iter().enumerate() {
                assert!(
                    manager.presets[index + 1..]
                        .iter()
                        .all(|other| other.id != preset.id),
                    "{} has duplicate preset {}",
                    manager.id,
                    preset.id
                );
            }
        }
    }

    #[test]
    fn selections_roundtrip_and_generate_files() {
        let root = std::env::temp_dir().join(format!("newenv-mirrors-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let mut settings = MirrorSettings::load(&root).unwrap();
        assert!(settings.active_preset("pip").is_none());
        settings.set_selection("pip", Some("tsinghua")).unwrap();
        settings.set_selection("npm", Some("npmmirror")).unwrap();
        settings.set_selection("maven", Some("aliyun")).unwrap();
        settings.set_selection("composer", Some("tencent")).unwrap();
        settings.save(&root).unwrap();
        settings.sync_files(&root).unwrap();

        let loaded = MirrorSettings::load(&root).unwrap();
        assert_eq!(loaded.active_preset("pip").unwrap().url, "https://pypi.tuna.tsinghua.edu.cn/simple");
        assert!(fs::read_to_string(pip_config_path(&root)).unwrap().contains("index-url ="));
        assert!(fs::read_to_string(npm_config_path(&root)).unwrap().contains("registry=https://registry.npmmirror.com"));
        assert!(fs::read_to_string(maven_settings_path(&root)).unwrap().contains("https://maven.aliyun.com/repository/public"));
        assert!(fs::read_to_string(composer_config_path(&root)).unwrap().contains("https://mirrors.cloud.tencent.com/composer/"));

        let mut cleared = loaded.clone();
        cleared.set_selection("pip", None).unwrap();
        cleared.set_selection("npm", None).unwrap();
        cleared.set_selection("maven", None).unwrap();
        cleared.set_selection("composer", None).unwrap();
        cleared.save(&root).unwrap();
        cleared.sync_files(&root).unwrap();
        assert!(!pip_config_path(&root).exists());
        assert!(!npm_config_path(&root).exists());
        assert!(!maven_settings_path(&root).exists());
        assert!(!composer_config_path(&root).exists());

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn unknown_manager_or_preset_is_rejected() {
        let mut settings = MirrorSettings::default();
        assert!(settings.set_selection("unknown", Some("aliyun")).is_err());
        assert!(settings.set_selection("pip", Some("does-not-exist")).is_err());
        assert!(settings.set_selection("pip", Some("aliyun")).is_ok());
    }
}

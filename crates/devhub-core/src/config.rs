use crate::{
    error::{DevHubError, Result},
    state::{State, state_path},
    util,
};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[cfg(target_os = "windows")]
use std::os::windows::ffi::OsStrExt;

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetDriveTypeW(root_path_name: *const u16) -> u32;
}

const DRIVE_FIXED: u32 = 3;

const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub schema_version: u32,
    pub install_root: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathMode {
    Add,
    Skip,
}

#[derive(Debug, Clone)]
pub struct InitOptions {
    pub install_root: Option<PathBuf>,
    pub path_mode: PathMode,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub bootstrap_path: PathBuf,
    pub install_root: PathBuf,
}

impl Config {
    pub fn bin_dir(&self) -> PathBuf {
        self.install_root.join("bin")
    }

    pub fn state_path(&self) -> PathBuf {
        state_path(&self.install_root)
    }

    pub fn state(&self) -> Result<State> {
        State::load(&self.install_root)
    }

    pub fn path_entry(&self) -> String {
        self.bin_dir().display().to_string()
    }

    pub fn path_contains_bin(&self) -> bool {
        crate::env::user_path_contains_bin(&self.bin_dir()).unwrap_or(false)
    }
}

pub fn default_bootstrap_path() -> Result<PathBuf> {
    let local_app_data = env::var_os("LOCALAPPDATA").ok_or_else(|| {
        DevHubError::InvalidRoot("LOCALAPPDATA is not set; cannot locate bootstrap.json".into())
    })?;
    Ok(PathBuf::from(local_app_data)
        .join("DevHub")
        .join("bootstrap.json"))
}

pub fn default_install_root() -> Result<PathBuf> {
    let bootstrap = default_bootstrap_path()?;
    bootstrap
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| DevHubError::InvalidRoot("invalid bootstrap path".into()))
}

pub fn init(options: InitOptions) -> Result<Config> {
    let install_root = match options.install_root {
        Some(path) => path,
        None => default_install_root()?,
    };

    validate_root(&install_root)?;
    fs::create_dir_all(&install_root)?;
    ensure_layout(&install_root)?;

    if state_path(&install_root).exists() {
        State::load(&install_root)?;
    } else {
        State::empty().save(&install_root)?;
    }

    let bootstrap_path = default_bootstrap_path()?;
    util::write_json_atomic(
        &bootstrap_path,
        &Bootstrap {
            schema_version: SCHEMA_VERSION,
            install_root: install_root.clone(),
        },
    )?;

    if options.path_mode == PathMode::Add {
        crate::env::add_path_entry(&install_root.join("bin"))?;
    }

    Ok(Config {
        bootstrap_path,
        install_root,
    })
}

impl Config {
    pub fn load() -> Result<Self> {
        let bootstrap_path = default_bootstrap_path()?;
        let bootstrap: Bootstrap = match util::read_json(&bootstrap_path) {
            Ok(value) => value,
            Err(DevHubError::Io(err)) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(DevHubError::NotInitialized(format!(
                    "{} not found; run `devhub init` first",
                    bootstrap_path.display()
                )));
            }
            Err(err) => return Err(err),
        };

        if bootstrap.schema_version != SCHEMA_VERSION {
            return Err(DevHubError::Unsupported(format!(
                "unsupported bootstrap schemaVersion: {}",
                bootstrap.schema_version
            )));
        }

        Ok(Self {
            bootstrap_path,
            install_root: bootstrap.install_root,
        })
    }
}

fn ensure_layout(install_root: &Path) -> Result<()> {
    for directory in [
        "bin",
        "versions",
        "cache",
        "cache/downloads",
        "cache/tmp",
        "config",
        "logs",
    ] {
        fs::create_dir_all(install_root.join(directory))?;
    }
    Ok(())
}

fn validate_root(install_root: &Path) -> Result<()> {
    if !install_root.is_absolute() {
        return Err(DevHubError::InvalidRoot("必须使用带盘符的绝对路径".into()));
    }

    let raw = install_root.to_string_lossy();
    let lower = raw.to_ascii_lowercase();

    if raw.starts_with(r"\\") {
        return Err(DevHubError::InvalidRoot(
            "不支持 UNC、网络盘或设备路径".into(),
        ));
    }

    if !is_fixed_drive(install_root) {
        return Err(DevHubError::InvalidRoot(format!(
            "{} 不是本地固定磁盘；请选择本地固定磁盘上的普通目录",
            install_root.display()
        )));
    }

    if install_root.components().count() <= 2 {
        return Err(DevHubError::InvalidRoot(
            "不能直接使用盘符根目录，请选择其下的普通目录".into(),
        ));
    }

    for forbidden in [r"\windows", r"\program files", r"\system32"] {
        if lower.contains(forbidden) {
            return Err(DevHubError::InvalidRoot(format!(
                "不能使用受保护目录：{}",
                install_root.display()
            )));
        }
    }

    if install_root.exists() {
        if !install_root.is_dir() {
            return Err(DevHubError::InvalidRoot(format!(
                "{} 已存在但不是目录",
                install_root.display()
            )));
        }

        let mut entries = fs::read_dir(install_root)?;
        let has_entries = entries.next().transpose()?.is_some();
        let has_state = state_path(install_root).exists();
        if has_entries && !has_state {
            return Err(DevHubError::NonEmptyDirectory(format!(
                "{} 非空且没有 DevHub 状态；请选择空目录",
                install_root.display()
            )));
        }
    }

    Ok(())
}

#[cfg(target_os = "windows")]
fn is_fixed_drive(path: &Path) -> bool {
    let Some(drive_root) = path.ancestors().last() else {
        return false;
    };

    let mut wide: Vec<u16> = drive_root.as_os_str().encode_wide().collect();
    if wide.is_empty() {
        return false;
    }
    wide.push(0);

    unsafe { GetDriveTypeW(wide.as_ptr()) == DRIVE_FIXED }
}

#[cfg(not(target_os = "windows"))]
fn is_fixed_drive(_path: &Path) -> bool {
    true
}

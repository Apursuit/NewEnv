use crate::{
    error::{NewEnvError, Result},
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

pub const INSTALLER_INIT_MARKER: &str = "installer-init.ini";

/// The installed layout keeps the application binaries, bootstrap.json and
/// the development environment in one directory. `bin\newenv.exe` is the CLI
/// copy placed on PATH, so its root is the parent of `bin`.
pub fn executable_root() -> Result<PathBuf> {
    let exe = env::current_exe()?;
    let dir = exe
        .parent()
        .ok_or_else(|| NewEnvError::InvalidRoot("cannot locate executable directory".into()))?;
    let exe_name = exe
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let dir_name = dir
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if exe_name == "newenv.exe" && dir_name == "bin" {
        if let Some(parent) = dir.parent() {
            if parent.join("newenv-app.exe").is_file()
                || parent.join("newenv.exe").is_file()
                || parent.join("bootstrap.json").is_file()
            {
                return Ok(parent.to_path_buf());
            }
        }
    }
    Ok(dir.to_path_buf())
}

pub fn default_bootstrap_path() -> Result<PathBuf> {
    Ok(executable_root()?.join("bootstrap.json"))
}

pub fn default_install_root() -> Result<PathBuf> {
    executable_root()
}

/// The installer records the user's PATH choice in a small marker file. The
/// first GUI start consumes it while auto-initializing the install directory.
pub fn installer_path_mode(install_root: &Path) -> PathMode {
    let Ok(text) = fs::read_to_string(install_root.join(INSTALLER_INIT_MARKER)) else {
        return PathMode::Skip;
    };
    for line in text.lines() {
        if let Some((key, value)) = line.split_once('=') {
            if key.trim().eq_ignore_ascii_case("path")
                && value.trim().eq_ignore_ascii_case("add")
            {
                return PathMode::Add;
            }
        }
    }
    PathMode::Skip
}

pub fn clear_installer_marker(install_root: &Path) {
    let _ = fs::remove_file(install_root.join(INSTALLER_INIT_MARKER));
}

/// Remove the environment changes owned by NewEnv before its installation
/// directory is deleted. User-modified variables are left untouched.
pub fn cleanup_environment_for_uninstall(install_root: &Path) -> Result<()> {
    let state = crate::util::optional(State::load(install_root))?;
    let mut first_error = None;
    if let Err(err) = crate::env::remove_path_entry(&install_root.join("bin")) {
        first_error = Some(err);
    }
    if let Some(state) = state {
        for (var, record) in &state.env_ownership {
            let Some(managed) = record.managed_value.as_deref() else {
                continue;
            };
            let Some(current) = crate::env::read_env_var(var)? else { continue; };
            let still_managed = crate::env::path_matches(&current, Path::new(managed))
                || current.eq_ignore_ascii_case(managed);
            if !still_managed {
                continue;
            }
            let previous = if record.taken_over {
                record.original.as_deref()
            } else {
                None
            };
            if let Err(err) = crate::env::restore_env_var(var, previous) {
                if first_error.is_none() {
                    first_error = Some(err);
                }
            }
        }
    }
    match first_error {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

pub fn init(options: InitOptions) -> Result<Config> {
    let install_root = match options.install_root {
        Some(path) => path,
        None => default_install_root()?,
    };

    let bootstrap_path = install_root.join("bootstrap.json");
    let _bootstrap = util::lock(&bootstrap_path)?;
    let _ = util::optional(util::read_protected::<Bootstrap>(&bootstrap_path, SCHEMA_VERSION))?;
    validate_root(&install_root)?;
    fs::create_dir_all(&install_root)?;
    ensure_layout(&install_root)?;

    let _state = util::lock(&state_path(&install_root))?;
    if util::optional(State::load(&install_root))?.is_none() {
        State::empty().save(&install_root)?;
    }

    util::write_protected(
        &bootstrap_path,
        &Bootstrap {
            schema_version: SCHEMA_VERSION,
            install_root: install_root.clone(),
        },
        SCHEMA_VERSION,
    )?;

    if options.path_mode == PathMode::Add {
        crate::env::add_path_entry(&install_root.join("bin"))?;
    }

    let mirror_settings = crate::mirrors::MirrorSettings::load(&install_root)?;
    mirror_settings.sync_files(&install_root)?;

    Ok(Config {
        bootstrap_path,
        install_root,
    })
}

impl Config {
    pub fn load() -> Result<Self> {
        let bootstrap_path = default_bootstrap_path()?;
        let bootstrap: Bootstrap = match util::read_protected(&bootstrap_path, SCHEMA_VERSION) {
            Ok(value) => value,
            Err(NewEnvError::Io(err)) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(NewEnvError::NotInitialized(format!(
                    "{} not found; run `newenv init` first",
                    bootstrap_path.display()
                )));
            }
            Err(err) => return Err(err),
        };

        if bootstrap.schema_version != SCHEMA_VERSION {
            return Err(NewEnvError::Unsupported(format!(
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
        "config/mirrors",
        "logs",
    ] {
        fs::create_dir_all(install_root.join(directory))?;
    }
    Ok(())
}

fn validate_root(install_root: &Path) -> Result<()> {
    if !install_root.is_absolute() {
        return Err(NewEnvError::InvalidRoot("必须使用带盘符的绝对路径".into()));
    }

    let raw = install_root.to_string_lossy();
    let lower = raw.to_ascii_lowercase();

    if raw.starts_with(r"\\") {
        return Err(NewEnvError::InvalidRoot(
            "不支持 UNC、网络盘或设备路径".into(),
        ));
    }

    if !is_fixed_drive(install_root) {
        return Err(NewEnvError::InvalidRoot(format!(
            "{} 不是本地固定磁盘；请选择本地固定磁盘上的普通目录",
            install_root.display()
        )));
    }

    if install_root.components().count() <= 2 {
        return Err(NewEnvError::InvalidRoot(
            "不能直接使用盘符根目录，请选择其下的普通目录".into(),
        ));
    }

    for forbidden in [r"\windows", r"\program files", r"\system32"] {
        if lower.contains(forbidden) {
            return Err(NewEnvError::InvalidRoot(format!(
                "不能使用受保护目录：{}",
                install_root.display()
            )));
        }
    }

    if install_root.exists() {
        if !install_root.is_dir() {
            return Err(NewEnvError::InvalidRoot(format!(
                "{} 已存在但不是目录",
                install_root.display()
            )));
        }

        let mut entries = fs::read_dir(install_root)?.filter(|entry| {
            !matches!(entry, Ok(e) if e.file_name() == "bootstrap.json.lock" && e.path().is_file())
        });
        let has_entries = entries.next().transpose()?.is_some();
        let has_state = state_path(install_root).try_exists()? || state_path(install_root).with_added_extension("bak").try_exists()?;
        let has_program = install_root.join("newenv-app.exe").is_file()
            || install_root.join("newenv.exe").is_file();
        let has_managed_layout = ["bin", "versions", "cache", "config", "logs"]
            .iter()
            .any(|name| install_root.join(name).exists());
        // The installer puts the two executables into the chosen directory
        // before the first GUI start auto-initializes the environment.
        let installer_layout = has_program && !has_managed_layout;
        if has_entries && !has_state && !installer_layout {
            return Err(NewEnvError::NonEmptyDirectory(format!(
                "{} 非空且没有 NewEnv 状态；请选择空目录",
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

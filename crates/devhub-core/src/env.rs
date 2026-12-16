use crate::error::{DevHubError, Result};
use std::{ffi::c_void, io::ErrorKind, path::Path};
use winreg::{
    RegKey, RegValue,
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_EXPAND_SZ, REG_SZ, RegType},
};

const ENVIRONMENT_KEY: &str = "Environment";
const PATH_VALUE: &str = "Path";
const JAVA_HOME_VALUE: &str = "JAVA_HOME";

#[cfg(target_os = "windows")]
#[link(name = "user32")]
unsafe extern "system" {
    fn SendMessageTimeoutW(
        hwnd: *mut c_void,
        msg: u32,
        wparam: usize,
        lparam: isize,
        flags: u32,
        timeout: u32,
        result: *mut usize,
    ) -> isize;
}

pub fn user_path_contains_bin(bin_dir: &Path) -> Result<bool> {
    let current = read_user_path()?;
    let target = normalize(&bin_dir.to_string_lossy());
    Ok(split_entries(&current).any(|entry| normalize(entry) == target))
}

pub fn add_path_entry(bin_dir: &Path) -> Result<bool> {
    let current = read_user_path()?;
    let target = normalize(&bin_dir.to_string_lossy());
    if split_entries(&current).any(|entry| normalize(entry) == target) {
        return Ok(false);
    }

    let bin = bin_dir.to_string_lossy();
    let new_path = if current.trim().is_empty() {
        bin.to_string()
    } else {
        format!("{bin};{}", current.trim_end_matches(';'))
    };
    write_user_path(&new_path)?;
    broadcast_environment_change();
    Ok(true)
}

pub fn remove_path_entry(bin_dir: &Path) -> Result<bool> {
    let current = read_user_path()?;
    let target = normalize(&bin_dir.to_string_lossy());
    let entries: Vec<&str> = split_entries(&current).collect();
    let kept: Vec<&str> = entries
        .iter()
        .copied()
        .filter(|entry| normalize(entry) != target)
        .collect();

    if kept.len() == entries.len() {
        return Ok(false);
    }

    let new_path = kept.join(";");
    write_user_path(&new_path)?;
    broadcast_environment_change();
    Ok(true)
}

/// Generic user-level environment variable access. Java's `JAVA_HOME` was the
/// first managed variable; these helpers keep new bindings from needing a
/// dedicated registry implementation.
pub fn read_env_var(name: &str) -> Result<Option<String>> {
    read_user_env(name)
}

pub fn set_env_var(name: &str, value: &str) -> Result<()> {
    write_user_env(name, value, REG_SZ)?;
    broadcast_environment_change();
    Ok(())
}

pub fn delete_env_var(name: &str) -> Result<()> {
    delete_user_env(name)?;
    broadcast_environment_change();
    Ok(())
}

pub fn restore_env_var(name: &str, previous: Option<&str>) -> Result<()> {
    match previous {
        Some(value) => set_env_var(name, value),
        None => delete_env_var(name),
    }
}

pub fn read_java_home() -> Result<Option<String>> {
    read_env_var(JAVA_HOME_VALUE)
}

pub fn set_java_home(path: &Path) -> Result<()> {
    set_env_var(JAVA_HOME_VALUE, &path.display().to_string())
}

pub fn clear_java_home() -> Result<()> {
    delete_env_var(JAVA_HOME_VALUE)
}

pub fn restore_java_home(previous: Option<&str>) -> Result<()> {
    restore_env_var(JAVA_HOME_VALUE, previous)
}

pub fn path_matches(value: &str, path: &Path) -> bool {
    normalize(value) == normalize(&path.to_string_lossy())
}

pub(crate) fn normalize_path(value: &str) -> String {
    normalize(value)
}

fn read_user_env(name: &str) -> Result<Option<String>> {
    let current_user = RegKey::predef(HKEY_CURRENT_USER);
    let environment = current_user
        .open_subkey_with_flags(ENVIRONMENT_KEY, KEY_READ)
        .map_err(|err| DevHubError::Io(err))?;

    match environment.get_value::<String, _>(name) {
        Ok(value) => Ok(Some(value)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(DevHubError::Io(err)),
    }
}

fn write_user_env(name: &str, value: &str, default_type: RegType) -> Result<()> {
    let current_user = RegKey::predef(HKEY_CURRENT_USER);
    let environment = current_user
        .open_subkey_with_flags(ENVIRONMENT_KEY, KEY_READ | KEY_WRITE)
        .map_err(|err| DevHubError::Io(err))?;

    let existing = environment.get_raw_value(name).ok();
    let value_type = existing
        .as_ref()
        .map(|value| value.vtype.clone())
        .unwrap_or(default_type);

    let mut bytes = Vec::with_capacity(value.len() * 2 + 2);
    for code_unit in value.encode_utf16() {
        bytes.extend_from_slice(&code_unit.to_le_bytes());
    }
    bytes.extend_from_slice(&0_u16.to_le_bytes());

    environment
        .set_raw_value(
            name,
            &RegValue {
                bytes,
                vtype: value_type,
            },
        )
        .map_err(|err| DevHubError::Io(err))?;
    Ok(())
}

fn delete_user_env(name: &str) -> Result<()> {
    let current_user = RegKey::predef(HKEY_CURRENT_USER);
    let environment = current_user
        .open_subkey_with_flags(ENVIRONMENT_KEY, KEY_READ | KEY_WRITE)
        .map_err(|err| DevHubError::Io(err))?;

    match environment.delete_value(name) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(DevHubError::Io(err)),
    }
}

fn read_user_path() -> Result<String> {
    Ok(read_user_env(PATH_VALUE)?.unwrap_or_default())
}

fn write_user_path(value: &str) -> Result<()> {
    write_user_env(PATH_VALUE, value, REG_EXPAND_SZ)
}

fn split_entries(value: &str) -> impl Iterator<Item = &str> {
    value
        .split(';')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
}

fn normalize(value: &str) -> String {
    value
        .trim()
        .trim_matches('"')
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

#[cfg(target_os = "windows")]
fn broadcast_environment_change() {
    use std::os::windows::ffi::OsStrExt;

    let mut name: Vec<u16> = std::ffi::OsStr::new("Environment").encode_wide().collect();
    name.push(0);

    unsafe {
        SendMessageTimeoutW(
            0xffff_usize as *mut c_void,
            0x001A,
            0,
            name.as_ptr() as isize,
            0x0002,
            5000,
            std::ptr::null_mut(),
        );
    }
}

#[cfg(not(target_os = "windows"))]
fn broadcast_environment_change() {}

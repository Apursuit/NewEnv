//! Per-site PHP configuration for Nginx and Caddy sites.
//!
//! PHP versions share `<php_root>\php.ini` for the CLI. Each PHP-enabled site
//! can opt into an independent generated `php.ini` stored under
//! `<install_root>\config\php\<site-id>\php.ini`, which is passed to that
//! site's dedicated `php-cgi.exe` through `PHPRC`.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const DEFAULT_MEMORY_LIMIT: &str = "128M";
const DEFAULT_UPLOAD_MAX_FILESIZE: &str = "2M";
const DEFAULT_POST_MAX_SIZE: &str = "8M";
const DEFAULT_MAX_EXECUTION_TIME: u32 = 30;
const DEFAULT_MAX_INPUT_VARS: u32 = 1000;

const COMMON_EXTENSIONS: &[&str] = &[
    "mysqli",
    "pdo_mysql",
    "pdo_sqlite",
    "sqlite3",
    "gd",
    "mbstring",
    "curl",
    "openssl",
    "zip",
    "intl",
    "fileinfo",
    "exif",
    "sodium",
    "opcache",
];

const MANAGED_INI_KEYS: &[&str] = &[
    "extension",
    "zend_extension",
    "extension_dir",
    "memory_limit",
    "upload_max_filesize",
    "post_max_size",
    "max_execution_time",
    "max_input_vars",
    "display_errors",
    "date.timezone",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SitePhpConfig {
    /// False for older sites that still inherit the version-level `php.ini`.
    #[serde(default)]
    pub managed: bool,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub memory_limit: Option<String>,
    #[serde(default)]
    pub upload_max_filesize: Option<String>,
    #[serde(default)]
    pub post_max_size: Option<String>,
    #[serde(default)]
    pub max_execution_time: Option<u32>,
    #[serde(default)]
    pub max_input_vars: Option<u32>,
    #[serde(default)]
    pub display_errors: Option<bool>,
    #[serde(default)]
    pub date_timezone: Option<String>,
}

impl SitePhpConfig {
    pub fn normalize(&mut self) {
        self.extensions = normalize_extensions(&self.extensions);
        self.memory_limit = normalize_option_string(self.memory_limit.take());
        self.upload_max_filesize = normalize_option_string(self.upload_max_filesize.take());
        self.post_max_size = normalize_option_string(self.post_max_size.take());
        self.date_timezone = normalize_option_string(self.date_timezone.take());
    }

    /// Resolve missing common settings from the version's `php.ini`.
    pub fn effective(&self, php_root: &Path) -> SitePhpConfig {
        let defaults = parse_php_ini_defaults(php_root);
        let mut normalized = self.clone();
        normalized.normalize();
        SitePhpConfig {
            managed: true,
            extensions: normalized.extensions,
            memory_limit: Some(
                normalized
                    .memory_limit
                    .or(defaults.memory_limit)
                    .unwrap_or_else(|| DEFAULT_MEMORY_LIMIT.to_string()),
            ),
            upload_max_filesize: Some(
                normalized
                    .upload_max_filesize
                    .or(defaults.upload_max_filesize)
                    .unwrap_or_else(|| DEFAULT_UPLOAD_MAX_FILESIZE.to_string()),
            ),
            post_max_size: Some(
                normalized
                    .post_max_size
                    .or(defaults.post_max_size)
                    .unwrap_or_else(|| DEFAULT_POST_MAX_SIZE.to_string()),
            ),
            max_execution_time: Some(
                normalized
                    .max_execution_time
                    .or(defaults.max_execution_time)
                    .unwrap_or(DEFAULT_MAX_EXECUTION_TIME),
            ),
            max_input_vars: Some(
                normalized
                    .max_input_vars
                    .or(defaults.max_input_vars)
                    .unwrap_or(DEFAULT_MAX_INPUT_VARS),
            ),
            display_errors: Some(
                normalized
                    .display_errors
                    .or(defaults.display_errors)
                    .unwrap_or(true),
            ),
            // An explicitly cleared timezone must stay cleared; None means the
            // PHP default instead of re-reading the version configuration.
            date_timezone: normalized
                .date_timezone
                .filter(|value| !value.trim().is_empty()),
        }
    }
}

fn normalize_option_string(value: Option<String>) -> Option<String> {
    value.and_then(|text| {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

pub fn normalize_extensions(extensions: &[String]) -> Vec<String> {
    let mut normalized = extensions
        .iter()
        .filter_map(|extension| normalize_extension_name(extension))
        .collect::<Vec<_>>();
    normalized.sort();
    normalized.dedup();
    normalized
}

fn normalize_extension_name(value: &str) -> Option<String> {
    let mut text = value.trim().trim_matches('"').trim_matches('\'').trim();
    if text.is_empty() {
        return None;
    }
    if let Some((_, file)) = text.rsplit_once(['/', '\\']) {
        text = file;
    }
    let lower = text.to_ascii_lowercase();
    let lower = lower.strip_suffix(".dll").unwrap_or(&lower);
    let lower = lower.strip_prefix("php_").unwrap_or(lower);
    if lower.is_empty()
        || !lower
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }
    Some(lower.to_string())
}

fn is_zend_extension(name: &str) -> bool {
    matches!(name, "opcache" | "xdebug")
}

/// Discover bundled extensions from `<php_root>\ext\php_*.dll`.
pub fn available_extensions(php_root: &Path) -> Vec<String> {
    let mut names = BTreeSet::new();
    let ext_dir = php_root.join("ext");
    if let Ok(entries) = fs::read_dir(ext_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if let Some(name) = normalize_extension_name(file_name) {
                names.insert(name);
            }
        }
    }
    let mut result = names.into_iter().collect::<Vec<_>>();
    result.sort_by_key(|name| (extension_priority(name), name.clone()));
    result
}

fn extension_priority(name: &str) -> usize {
    COMMON_EXTENSIONS
        .iter()
        .position(|common| *common == name)
        .unwrap_or(COMMON_EXTENSIONS.len())
}

fn base_php_ini_text(php_root: &Path) -> Option<String> {
    for name in ["php.ini", "php.ini-development"] {
        let path = php_root.join(name);
        if let Ok(text) = fs::read_to_string(path) {
            return Some(text);
        }
    }
    None
}

fn parse_ini_entry(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty()
        || trimmed.starts_with(';')
        || trimmed.starts_with('#')
        || trimmed.starts_with('[')
    {
        return None;
    }
    let (key, value) = trimmed.split_once('=')?;
    let key = key.trim().to_ascii_lowercase();
    if key.is_empty()
        || !key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
    {
        return None;
    }
    Some((key, value.trim().to_string()))
}

fn unquote_ini_value(value: &str) -> String {
    let value = value.split(';').next().unwrap_or(value).trim();
    if value.len() >= 2 {
        let bytes = value.as_bytes();
        if (bytes[0] == b'"' && bytes[value.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[value.len() - 1] == b'\'')
        {
            return value[1..value.len() - 1].to_string();
        }
    }
    value.to_string()
}

fn parse_bool_ini(value: &str) -> bool {
    matches!(
        unquote_ini_value(value).to_ascii_lowercase().as_str(),
        "1" | "on" | "true" | "yes"
    )
}

/// Read the current effective values and enabled extensions from the version's
/// `php.ini` (falling back to `php.ini-development`), for form defaults.
pub fn default_php_config(php_root: Option<&Path>) -> SitePhpConfig {
    let Some(php_root) = php_root else {
        return fallback_php_config();
    };
    if !php_root.as_os_str().is_empty() {
        let mut config = parse_php_ini_defaults(php_root);
        config.managed = true;
        return config;
    }
    fallback_php_config()
}

fn fallback_php_config() -> SitePhpConfig {
    SitePhpConfig {
        managed: true,
        extensions: Vec::new(),
        memory_limit: Some(DEFAULT_MEMORY_LIMIT.to_string()),
        upload_max_filesize: Some(DEFAULT_UPLOAD_MAX_FILESIZE.to_string()),
        post_max_size: Some(DEFAULT_POST_MAX_SIZE.to_string()),
        max_execution_time: Some(DEFAULT_MAX_EXECUTION_TIME),
        max_input_vars: Some(DEFAULT_MAX_INPUT_VARS),
        display_errors: Some(true),
        date_timezone: None,
    }
}

pub fn parse_php_ini_defaults(php_root: &Path) -> SitePhpConfig {
    let mut config = fallback_php_config();
    let Some(text) = base_php_ini_text(php_root) else {
        return config;
    };
    let mut extensions = Vec::new();
    for line in text.lines() {
        let Some((key, raw_value)) = parse_ini_entry(line) else {
            continue;
        };
        match key.as_str() {
            "extension" | "zend_extension" => {
                if let Some(ext) = normalize_extension_name(&unquote_ini_value(&raw_value)) {
                    extensions.push(ext);
                }
            }
            "memory_limit" => {
                let value = unquote_ini_value(&raw_value);
                if !value.is_empty() {
                    config.memory_limit = Some(value);
                }
            }
            "upload_max_filesize" => {
                let value = unquote_ini_value(&raw_value);
                if !value.is_empty() {
                    config.upload_max_filesize = Some(value);
                }
            }
            "post_max_size" => {
                let value = unquote_ini_value(&raw_value);
                if !value.is_empty() {
                    config.post_max_size = Some(value);
                }
            }
            "max_execution_time" => {
                if let Ok(value) = unquote_ini_value(&raw_value).parse::<u32>() {
                    config.max_execution_time = Some(value);
                }
            }
            "max_input_vars" => {
                if let Ok(value) = unquote_ini_value(&raw_value).parse::<u32>() {
                    config.max_input_vars = Some(value);
                }
            }
            "display_errors" => {
                config.display_errors = Some(parse_bool_ini(&raw_value));
            }
            "date.timezone" => {
                let value = unquote_ini_value(&raw_value);
                if !value.is_empty() {
                    config.date_timezone = Some(value);
                }
            }
            _ => {}
        }
    }
    config.extensions = normalize_extensions(&extensions);
    config
}

fn parse_size_bytes(value: &str) -> Option<u128> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let digits_len = value
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .map(char::len_utf8)
        .sum::<usize>();
    if digits_len == 0 {
        return None;
    }
    let (digits, suffix) = value.split_at(digits_len);
    let number = digits.parse::<u128>().ok()?;
    let multiplier = match suffix.trim().to_ascii_uppercase().as_str() {
        "" => 1u128,
        "K" => 1024,
        "M" => 1024 * 1024,
        "G" => 1024 * 1024 * 1024,
        _ => return None,
    };
    number.checked_mul(multiplier)
}

fn validate_size_value(value: &str, allow_unlimited: bool) -> bool {
    if allow_unlimited && value.trim() == "-1" {
        return true;
    }
    parse_size_bytes(value).is_some()
}

fn valid_timezone(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '-' | '/'))
}

/// Validate the managed PHP configuration fields and selected extensions.
/// `php_root` is used to check whether each selected extension DLL exists.
pub fn validate_php_config(php_root: Option<&Path>, config: &SitePhpConfig) -> Vec<String> {
    if !config.managed {
        return Vec::new();
    }
    let mut normalized = config.clone();
    normalized.normalize();
    let mut errors = Vec::new();
    if let Some(value) = normalized.memory_limit.as_deref() {
        if !validate_size_value(value, true) {
            errors.push(format!(
                "memory_limit 格式不正确（示例：128M、512M、-1）：{value}"
            ));
        }
    }
    if let Some(value) = normalized.upload_max_filesize.as_deref() {
        if !validate_size_value(value, false) {
            errors.push(format!(
                "upload_max_filesize 格式不正确（示例：2M、64M）：{value}"
            ));
        }
    }
    if let Some(value) = normalized.post_max_size.as_deref() {
        if !validate_size_value(value, false) {
            errors.push(format!(
                "post_max_size 格式不正确（示例：8M、64M）：{value}"
            ));
        }
    }
    if let (Some(upload), Some(post)) = (
        normalized.upload_max_filesize.as_deref(),
        normalized.post_max_size.as_deref(),
    ) {
        if let (Some(upload_bytes), Some(post_bytes)) = (
            parse_size_bytes(upload),
            parse_size_bytes(post),
        ) {
            if post_bytes < upload_bytes {
                errors.push("post_max_size 不能小于 upload_max_filesize".to_string());
            }
        }
    }
    if let Some(value) = normalized.max_input_vars {
        if value == 0 {
            errors.push("max_input_vars 必须大于 0".to_string());
        }
    }
    if let Some(value) = normalized.date_timezone.as_deref() {
        if !valid_timezone(value) {
            errors.push(format!("date.timezone 格式不正确：{value}"));
        }
    }
    if let Some(php_root) = php_root {
        let available = available_extensions(php_root)
            .into_iter()
            .collect::<BTreeSet<_>>();
        for extension in &normalized.extensions {
            if !available.contains(extension) {
                errors.push(format!(
                    "PHP 扩展 {extension} 在当前 PHP 版本的 ext 目录中不存在"
                ));
            }
        }
    }
    errors
}

fn managed_ini_key(key: &str) -> bool {
    MANAGED_INI_KEYS.contains(&key)
}

fn forward_slashes(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .replace('"', "\\\"")
}

/// Render a complete per-site `php.ini` based on the version's base file.
pub fn generate_php_ini(
    php_root: &Path,
    site_id: &str,
    config: &SitePhpConfig,
) -> Result<String, String> {
    let effective = config.effective(php_root);
    let base = base_php_ini_text(php_root).unwrap_or_default();
    let ext_dir = forward_slashes(&php_root.join("ext"));
    let mut out = String::new();
    out.push_str(&format!(
        "; Generated by DevHub for site {site_id}. Do not edit this file directly.\n"
    ));
    for line in base.lines() {
        if let Some((key, _)) = parse_ini_entry(line) {
            if managed_ini_key(&key) {
                out.push_str("; ");
                out.push_str(line.trim());
            } else {
                out.push_str(line);
            }
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out.push_str("\n; --- DevHub site overrides ---\n");
    out.push_str(&format!("extension_dir = \"{ext_dir}\"\n"));
    if let Some(value) = effective.memory_limit.as_deref() {
        out.push_str(&format!("memory_limit = {value}\n"));
    }
    if let Some(value) = effective.upload_max_filesize.as_deref() {
        out.push_str(&format!("upload_max_filesize = {value}\n"));
    }
    if let Some(value) = effective.post_max_size.as_deref() {
        out.push_str(&format!("post_max_size = {value}\n"));
    }
    if let Some(value) = effective.max_execution_time {
        out.push_str(&format!("max_execution_time = {value}\n"));
    }
    if let Some(value) = effective.max_input_vars {
        out.push_str(&format!("max_input_vars = {value}\n"));
    }
    if let Some(value) = effective.display_errors {
        out.push_str(&format!(
            "display_errors = {}\n",
            if value { "On" } else { "Off" }
        ));
    }
    if let Some(value) = effective.date_timezone.as_deref() {
        out.push_str(&format!("date.timezone = {value}\n"));
    }
    for extension in &effective.extensions {
        if is_zend_extension(extension) {
            let dll = forward_slashes(&php_root.join("ext").join(format!("php_{extension}.dll")));
            out.push_str(&format!("zend_extension = \"{dll}\"\n"));
        } else {
            out.push_str(&format!("extension = {extension}\n"));
        }
    }
    Ok(out)
}

pub fn php_site_config_dir(install_root: &Path, site_id: &str) -> PathBuf {
    install_root.join("config").join("php").join(site_id)
}

pub fn php_site_config_path(install_root: &Path, site_id: &str) -> PathBuf {
    php_site_config_dir(install_root, site_id).join("php.ini")
}

/// Stable identity for comparing a site's PHP configuration across runs.
pub fn config_fingerprint(config: &SitePhpConfig) -> String {
    let mut normalized = config.clone();
    normalized.normalize();
    serde_json::to_string(&normalized).unwrap_or_default()
}

/// Ensure the site's generated `php.ini` exists and return the value for
/// `PHPRC` when starting php-cgi. Unmanaged sites keep using the PHP root.
pub fn prepare_php_cgi_env(
    install_root: &Path,
    php_root: &Path,
    site_id: &str,
    config: &SitePhpConfig,
) -> Result<PathBuf, String> {
    if !config.managed {
        return Ok(php_root.to_path_buf());
    }
    let content = generate_php_ini(php_root, site_id, config)?;
    let path = php_site_config_path(install_root, site_id);
    let unchanged = fs::read_to_string(&path)
        .map(|existing| existing == content)
        .unwrap_or(false);
    if !unchanged {
        crate::util::replace(&path, content.as_bytes())
            .map_err(|err| format!("写入站点 PHP 配置失败（{}）：{err}", path.display()))?;
    }
    Ok(php_site_config_dir(install_root, site_id))
}

/// Validate the generated config with the matching PHP CLI binary. Startup
/// warnings and missing selected extensions are treated as failures so a bad
/// config never replaces a running site's php-cgi.
pub fn validate_php_ini_with_binary(
    php_root: &Path,
    config_dir: &Path,
    config: &SitePhpConfig,
) -> Result<(), String> {
    let exe = php_root.join("php.exe");
    if !exe.is_file() {
        return Err(format!("未找到 PHP 可执行文件：{}", exe.display()));
    }
    let mut normalized = config.clone();
    normalized.normalize();
    let extensions = normalized
        .extensions
        .iter()
        .map(|extension| format!("'{extension}'"))
        .collect::<Vec<_>>()
        .join(",");
    let script = format!(
        "$missing=[];foreach([{extensions}] as $ext){{$loaded=extension_loaded($ext);if(!$loaded&&$ext==='opcache'){{$loaded=extension_loaded('Zend OPcache');}}if(!$loaded){{$missing[]=$ext;}}}}if($missing){{fwrite(STDERR,'missing extensions: '.implode(', ',$missing));exit(2);}}echo 'DEVHUB_PHP_CONFIG_OK';"
    );
    let mut command = Command::new(&exe);
    command
        .current_dir(php_root)
        .env("PHPRC", config_dir)
        .args(["-d", "display_startup_errors=1", "-r", &script])
        .stdin(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let output = command
        .output()
        .map_err(|err| format!("执行 PHP 配置校验失败：{err}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let combined = match (stdout.is_empty(), stderr.is_empty()) {
        (true, true) => String::new(),
        (false, true) => stdout,
        (true, false) => stderr,
        (false, false) => format!("{stdout}\n{stderr}"),
    };
    let lower = combined.to_ascii_lowercase();
    let bad_output = lower.contains("warning")
        || lower.contains("fatal error")
        || lower.contains("parse error")
        || lower.contains("unable to load")
        || lower.contains("php startup");
    if !output.status.success() || !combined.contains("DEVHUB_PHP_CONFIG_OK") || bad_output {
        return Err(if combined.is_empty() {
            format!("PHP 配置校验失败（退出码 {}）", output.status)
        } else {
            combined
        });
    }
    Ok(())
}

pub fn cleanup_php_config_dirs(dirs: &[PathBuf]) -> Vec<String> {
    let mut warnings = Vec::new();
    for dir in dirs {
        if !dir.exists() {
            continue;
        }
        let mut last_error = None;
        for attempt in 0..4 {
            match fs::remove_dir_all(dir) {
                Ok(()) => {
                    last_error = None;
                    break;
                }
                Err(err) => {
                    if err.kind() == std::io::ErrorKind::NotFound {
                        last_error = None;
                        break;
                    }
                    last_error = Some(err);
                    if attempt < 3 {
                        std::thread::sleep(std::time::Duration::from_millis(120));
                    }
                }
            }
        }
        if let Some(err) = last_error {
            warnings.push(format!(
                "站点 PHP 配置目录清理失败（{}）：{err}",
                dir.display()
            ));
        }
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_php_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "devhub-php-site-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ext")).unwrap();
        dir
    }

    #[test]
    fn parses_defaults_and_discovers_extensions() {
        let root = temp_php_root("parse");
        fs::write(
            root.join("ext").join("php_mysqli.dll"),
            b"",
        )
        .unwrap();
        fs::write(
            root.join("ext").join("php_opcache.dll"),
            b"",
        )
        .unwrap();
        fs::write(
            root.join("ext").join("php_gd.dll"),
            b"",
        )
        .unwrap();
        fs::write(
            root.join("php.ini-development"),
            ";extension=pdo_mysql\nmemory_limit = 256M\nupload_max_filesize = 4M\npost_max_size = 16M\nmax_execution_time = 60\nmax_input_vars = 2000\ndisplay_errors = Off\ndate.timezone = Asia/Shanghai\nextension=mysqli\n",
        )
        .unwrap();
        let config = parse_php_ini_defaults(&root);
        assert_eq!(config.memory_limit.as_deref(), Some("256M"));
        assert_eq!(config.upload_max_filesize.as_deref(), Some("4M"));
        assert_eq!(config.post_max_size.as_deref(), Some("16M"));
        assert_eq!(config.max_execution_time, Some(60));
        assert_eq!(config.max_input_vars, Some(2000));
        assert_eq!(config.display_errors, Some(false));
        assert_eq!(config.date_timezone.as_deref(), Some("Asia/Shanghai"));
        assert_eq!(config.extensions, vec!["mysqli".to_string()]);
        let available = available_extensions(&root);
        assert_eq!(
            available,
            vec![
                "mysqli".to_string(),
                "gd".to_string(),
                "opcache".to_string()
            ]
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn generates_site_ini_with_absolute_paths_and_selected_extensions() {
        let root = temp_php_root("gen");
        let install_root = temp_php_root("install");
        fs::write(
            root.join("ext").join("php_mysqli.dll"),
            b"",
        )
        .unwrap();
        fs::write(
            root.join("ext").join("php_opcache.dll"),
            b"",
        )
        .unwrap();
        fs::write(
            root.join("php.ini-development"),
            "memory_limit = 128M\nextension_dir = \"ext\"\nextension=mysqli\ncustom_setting = keep\n",
        )
        .unwrap();
        let config = SitePhpConfig {
            managed: true,
            extensions: vec!["opcache".into(), "mysqli".into()],
            memory_limit: Some("512M".into()),
            upload_max_filesize: Some("64M".into()),
            post_max_size: Some("64M".into()),
            max_execution_time: Some(120),
            max_input_vars: Some(3000),
            display_errors: Some(true),
            date_timezone: Some("Asia/Shanghai".into()),
        };
        let text = generate_php_ini(&root, "site-demo", &config).unwrap();
        assert!(text.contains("; Generated by DevHub for site site-demo"));
        assert!(text.contains("; extension=mysqli"));
        assert!(text.contains("; extension_dir = \"ext\""));
        assert!(text.contains("custom_setting = keep"));
        assert!(text.contains("extension_dir = \""));
        assert!(text.contains("/ext\""));
        assert!(text.contains("memory_limit = 512M"));
        assert!(text.contains("extension = mysqli"));
        assert!(text.contains("zend_extension = \""));
        assert!(text.contains("php_opcache.dll\""));
        fs::remove_dir_all(&root).unwrap();
        fs::remove_dir_all(&install_root).unwrap();
    }

    #[test]
    fn validates_sizes_timezone_and_available_extensions() {
        let root = temp_php_root("validate");
        fs::write(root.join("ext").join("php_mysqli.dll"), b"").unwrap();
        let config = SitePhpConfig {
            managed: true,
            extensions: vec!["mysqli".into(), "missing_ext".into()],
            memory_limit: Some("abc".into()),
            upload_max_filesize: Some("64M".into()),
            post_max_size: Some("8M".into()),
            max_execution_time: Some(30),
            max_input_vars: Some(0),
            display_errors: Some(true),
            date_timezone: Some("Bad Timezone".into()),
        };
        let errors = validate_php_config(Some(&root), &config);
        assert!(errors.iter().any(|error| error.contains("memory_limit")));
        assert!(errors.iter().any(|error| error.contains("post_max_size")));
        assert!(errors.iter().any(|error| error.contains("max_input_vars")));
        assert!(errors.iter().any(|error| error.contains("date.timezone")));
        assert!(errors.iter().any(|error| error.contains("missing_ext")));

        let valid = SitePhpConfig {
            managed: true,
            extensions: vec!["mysqli".into()],
            memory_limit: Some("256M".into()),
            upload_max_filesize: Some("16M".into()),
            post_max_size: Some("16M".into()),
            max_execution_time: Some(30),
            max_input_vars: Some(1000),
            display_errors: Some(false),
            date_timezone: Some("Asia/Shanghai".into()),
        };
        assert!(validate_php_config(Some(&root), &valid).is_empty());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn unmanaged_config_is_not_validated_or_rewritten() {
        let config = SitePhpConfig {
            managed: false,
            memory_limit: Some("invalid".into()),
            ..Default::default()
        };
        assert!(validate_php_config(None, &config).is_empty());
    }
}

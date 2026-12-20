//! Static-site configuration for the Caddy runtime.
//!
//! Caddy is deliberately modelled independently from Nginx: a Caddyfile is a
//! single file holding one site block per site, while Nginx uses one `.conf`
//! per site plus an enabled list. Keeping the two models separate leaves the
//! VM-verified Nginx path untouched.

use crate::{
    error::Result,
    php_site::{self, SitePhpConfig},
    site_runtime::{ManagedProcess, spawn_managed},
    state::State,
    util,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Run a short-lived Caddy command without flashing a console window.
/// Every `caddy validate/reload/stop` invocation goes through here.
fn caddy_output(exe: &Path, args: &[&str]) -> std::io::Result<std::process::Output> {
    let mut command = Command::new(exe);
    command.args(args).stdin(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    command.output()
}

pub const CADDY_SITES_SCHEMA_VERSION: u32 = 2;
const CADDY_SITES_SCHEMA_VERSION_MIN: u32 = 1;
const CADDYFILE_NAME: &str = "Caddyfile";
const CADDY_LOG_NAME: &str = "newenv.log";
const ADMIN_PORT: u16 = 2019;
pub const CADDY_FASTCGI_PORT_START: u16 = 9101;
pub const CADDY_FASTCGI_PORT_END: u16 = 9300;

type SiteResult<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CaddySiteStore {
    pub schema_version: u32,
    #[serde(default)]
    pub sites: Vec<CaddySite>,
}

impl CaddySiteStore {
    pub fn empty() -> Self {
        Self {
            schema_version: CADDY_SITES_SCHEMA_VERSION,
            sites: Vec::new(),
        }
    }

    pub fn site(&self, id: &str) -> Option<&CaddySite> {
        self.sites.iter().find(|site| site.id == id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CaddySite {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub address: String,
    pub port: u16,
    pub domains: Vec<String>,
    pub root: String,
    pub index: Vec<String>,
    #[serde(default)]
    pub php: CaddySitePhp,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CaddySitePhp {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub fastcgi_address: String,
    #[serde(default)]
    pub fastcgi_port: Option<u16>,
    #[serde(default)]
    pub config: SitePhpConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessState {
    Stopped,
    Running,
    Error,
}

#[derive(Debug, Clone)]
pub struct CaddyStatus {
    pub state: ProcessState,
    pub last_error: Option<String>,
}

pub fn caddy_sites_path(install_root: &Path) -> PathBuf {
    install_root.join("config").join("caddy-sites.json")
}

pub fn caddy_config_dir(install_root: &Path) -> PathBuf {
    install_root.join("config").join("caddy")
}

pub fn caddyfile_path(install_root: &Path) -> PathBuf {
    caddy_config_dir(install_root).join(CADDYFILE_NAME)
}

pub fn caddy_log_path(install_root: &Path) -> PathBuf {
    caddy_config_dir(install_root).join(CADDY_LOG_NAME)
}

/// PID file written by `caddy run --pidfile`. Used by the CLI, where each
/// invocation is a new process and cannot hold an in-memory handle.
pub fn caddy_pidfile_path(install_root: &Path) -> PathBuf {
    caddy_config_dir(install_root).join("caddy.pid")
}

/// PIDs of php-cgi processes spawned for Caddy sites, keyed by site id.
/// Used to stop php-cgi processes across CLI invocations (and by the GUI).
fn caddy_php_pids_path(install_root: &Path) -> PathBuf {
    caddy_config_dir(install_root).join("php-cgi.json")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
enum PhpPidEntry {
    Record {
        pid: u32,
        #[serde(default)]
        version: String,
        #[serde(default)]
        port: u16,
        #[serde(default)]
        config_fingerprint: String,
    },
    Legacy(u32),
}

impl PhpPidEntry {
    fn pid(&self) -> u32 {
        match self {
            PhpPidEntry::Record { pid, .. } => *pid,
            PhpPidEntry::Legacy(pid) => *pid,
        }
    }
}

fn read_php_pids(install_root: &Path) -> std::collections::BTreeMap<String, PhpPidEntry> {
    let path = caddy_php_pids_path(install_root);
    fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn write_php_pids(install_root: &Path, pids: &std::collections::BTreeMap<String, PhpPidEntry>) {
    let path = caddy_php_pids_path(install_root);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if pids.is_empty() {
        let _ = fs::remove_file(&path);
    } else {
        let _ = util::write_json_atomic(&path, pids);
    }
}

fn record_php_pid(
    install_root: &Path,
    site_id: &str,
    pid: u32,
    version: &str,
    port: u16,
    config_fingerprint: &str,
) {
    let Ok(_guard) = util::lock(&caddy_php_pids_path(install_root)) else { return };
    let mut pids = read_php_pids(install_root);
    pids.insert(
        site_id.to_string(),
        PhpPidEntry::Record {
            pid,
            version: version.to_string(),
            port,
            config_fingerprint: config_fingerprint.to_string(),
        },
    );
    write_php_pids(install_root, &pids);
}

fn kill_pid_tree(pid: u32) {
    let mut command = Command::new("taskkill");
    command
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let _ = command.status();
}

/// Spawn php-cgi for every enabled PHP site, recording PIDs so they can be
/// stopped later (CLI path). Returns the number started.
pub fn cli_start_php(install_root: &Path, state: &State) -> Result<()> {
    let store = load_sites(install_root).map_err(crate::error::NewEnvError::Blocked)?;
    let _guard = util::lock(&caddy_php_pids_path(install_root))?;
    let mut pids = read_php_pids(install_root);
    let wanted: std::collections::BTreeSet<String> = store
        .sites
        .iter()
        .filter(|site| site.enabled && site.php.enabled)
        .map(|site| site.id.clone())
        .collect();
    // Remove pids that are no longer wanted.
    let stale: Vec<String> = pids
        .keys()
        .filter(|id| !wanted.contains(*id))
        .cloned()
        .collect();
    for id in stale {
        if let Some(entry) = pids.remove(&id) {
            let pid = entry.pid();
            if pid_alive(pid) {
                kill_pid_tree(pid);
            }
        }
    }
    for site in &store.sites {
        if !site.enabled || !site.php.enabled {
            continue;
        }
        let wanted_version = site.php.version.as_deref().unwrap_or("");
        let wanted_port = site.php.fastcgi_port.unwrap_or(0);
        let wanted_fingerprint = php_site::config_fingerprint(&site.php.config);
        if let Some(entry) = pids.get(&site.id) {
            let same_config = match entry {
                PhpPidEntry::Record {
                    version,
                    port,
                    config_fingerprint,
                    ..
                } => {
                    version == wanted_version
                        && *port == wanted_port
                        && config_fingerprint == &wanted_fingerprint
                }
                PhpPidEntry::Legacy(_) => false,
            };
            if same_config && pid_alive(entry.pid()) {
                continue;
            }
            // Config changed (version/port/php.ini): stop the old process and respawn.
            let old_pid = entry.pid();
            if pid_alive(old_pid) {
                kill_pid_tree(old_pid);
            }
            pids.remove(&site.id);
        }
        match spawn_php_detached(install_root, state, site) {
            Ok(pid) => {
                pids.insert(
                    site.id.clone(),
                    PhpPidEntry::Record {
                        pid,
                        version: wanted_version.to_string(),
                        port: wanted_port,
                        config_fingerprint: wanted_fingerprint.clone(),
                    },
                );
            }
            Err(err) => {
                write_php_pids(install_root, &pids);
                return Err(crate::error::NewEnvError::Unsupported(err));
            }
        }
    }
    write_php_pids(install_root, &pids);
    Ok(())
}

pub fn cli_stop_php(install_root: &Path) {
    let Ok(_guard) = util::lock(&caddy_php_pids_path(install_root)) else { return };
    let pids = read_php_pids(install_root);
    for entry in pids.values() {
        let pid = entry.pid();
        if pid_alive(pid) {
            kill_pid_tree(pid);
        }
    }
    let _ = fs::remove_file(caddy_php_pids_path(install_root));
}

fn spawn_php_detached(
    install_root: &Path,
    state: &State,
    site: &CaddySite,
) -> std::result::Result<u32, String> {
    let version = site
        .php
        .version
        .as_deref()
        .ok_or_else(|| format!("站点「{}」启用了 PHP 但未指定 PHP 版本", site.name))?;
    let port = site
        .php
        .fastcgi_port
        .ok_or_else(|| format!("站点「{}」启用了 PHP 但未分配 FastCGI 端口", site.name))?;
    let php_root = state
        .installed
        .iter()
        .find(|entry| entry.runtime == "php" && entry.version == version)
        .map(|entry| entry.path.clone())
        .ok_or_else(|| format!("PHP 版本 {version} 尚未安装"))?;
    let exe = php_root.join("php-cgi.exe");
    if !exe.is_file() {
        return Err(format!("未找到 php-cgi.exe：{}", exe.display()));
    }
    crate::site_runtime::check_port_free(port)
        .map_err(|err| format!("FastCGI 端口 127.0.0.1:{port} 不可用：{err}"))?;
    let log_path = crate::site_runtime::php_cgi_log_path(install_root, port);
    if let Some(parent) = log_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|err| format!("打开 php-cgi 日志失败：{err}"))?;
    let log_err = log
        .try_clone()
        .map_err(|err| format!("复制 php-cgi 日志句柄失败：{err}"))?;
    let php_config_dir = php_site::prepare_php_cgi_env(
        install_root,
        &php_root,
        &site.id,
        &site.php.config,
    )?;
    let mut command = Command::new(&exe);
    command
        .args(["-b", &format!("127.0.0.1:{port}")])
        .current_dir(&php_root)
        .env("PHPRC", php_config_dir.to_string_lossy().to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err));
    #[cfg(windows)]
    {
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x00000200;
        command.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    let child = command
        .spawn()
        .map_err(|err| format!("启动 php-cgi 失败：{err}"))?;
    Ok(child.id())
}

fn read_pidfile(install_root: &Path) -> Option<u32> {
    let text = fs::read_to_string(caddy_pidfile_path(install_root)).ok()?;
    text.trim().parse::<u32>().ok()
}

fn pid_alive(pid: u32) -> bool {
    let mut command = Command::new("tasklist");
    command.args(["/FI", &format!("PID eq {pid}"), "/NH"]).stdin(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let output = command.output();
    match output {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            text.contains(&format!(" {pid} ")) || text.contains(&pid.to_string())
        }
        _ => false,
    }
}

/// Status for CLI use: derived from the pidfile rather than an in-memory
/// process handle, so it survives across CLI invocations.
pub fn cli_status(install_root: &Path) -> CaddyStatus {
    let alive = read_pidfile(install_root).map(pid_alive).unwrap_or(false);
    CaddyStatus {
        state: if alive { ProcessState::Running } else { ProcessState::Stopped },
        last_error: None,
    }
}

/// Start Caddy for CLI use as a detached background process.
///
/// A previous version ran `caddy start` and captured its output with
/// `Command::output()`. That deadlocks: `caddy start` hands its stdout/stderr
/// pipe to the `caddy run` child, which never closes it, so `output()` waits
/// for EOF forever.
///
/// Instead, spawn `caddy run` directly, redirect its output to the log file
/// (a file handle, not a pipe), and do not wait for it. `--pidfile` lets later
/// CLI invocations find the instance, and the admin API provides stop/reload.
pub fn cli_start(install_root: &Path, state: &State) -> Result<()> {
    let version = active_caddy_version(state)
        .ok_or_else(|| crate::error::NewEnvError::NotFound("Caddy 未启用".into()))?;
    let root = installed_caddy_root(state, &version)
        .ok_or_else(|| crate::error::NewEnvError::NotFound(format!("Caddy {version} 未安装")))?;
    let exe = root.join("caddy.exe");
    let config = caddyfile_path(install_root);
    if !config.is_file() {
        let store = load_sites(install_root).map_err(crate::error::NewEnvError::Blocked)?;
        write_caddyfile(install_root, &generate_caddyfile(install_root, &store))
            .map_err(crate::error::NewEnvError::Unsupported)?;
    }
    validate_caddyfile(&root, &config).map_err(crate::error::NewEnvError::Unsupported)?;
    let store = load_sites(install_root).map_err(crate::error::NewEnvError::Blocked)?;
    ensure_caddy_log_dirs(install_root, &store);
    if !port_available("127.0.0.1", ADMIN_PORT) {
        return Err(crate::error::NewEnvError::Unsupported(format!(
            "Caddy admin 端口 {ADMIN_PORT} 已被占用，无法启动（可能已有其他 Caddy 实例运行，请先执行 newenv caddy-site stop）"
        )));
    }
    if cli_status(install_root).state == ProcessState::Running {
        return Err(crate::error::NewEnvError::Unsupported("Caddy 已在运行".into()));
    }
    cli_start_php(install_root, state)?;

    let log_path = caddy_log_path(install_root);
    if let Some(parent) = log_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| crate::error::NewEnvError::Unsupported(format!("创建日志目录失败：{err}")))?;
    }
    let log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|err| crate::error::NewEnvError::Unsupported(format!("打开日志文件失败：{err}")))?;
    let log_err = log
        .try_clone()
        .map_err(|err| crate::error::NewEnvError::Unsupported(format!("复制日志句柄失败：{err}")))?;

    let pidfile = caddy_pidfile_path(install_root);
    let config_arg = config.to_string_lossy().to_string();
    let pidfile_arg = pidfile.to_string_lossy().to_string();

    let mut command = Command::new(&exe);
    command
        .args(["run", "--config", &config_arg, "--pidfile", &pidfile_arg])
        .current_dir(&root)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err));
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW: no console flash. CREATE_NEW_PROCESS_GROUP plus
        // detaching from our console lets the child outlive this CLI call.
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x00000200;
        command.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    command
        .spawn()
        .map_err(|err| crate::error::NewEnvError::Unsupported(format!("Caddy 启动失败：{err}")))?;
    // The child writes the pidfile itself; give it a brief moment to come up.
    let mut ready = false;
    for _ in 0..30 {
        if pidfile.is_file() {
            ready = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if !ready {
        // If the process failed immediately (bad config, port busy), surface
        // the log tail instead of reporting a false success.
        let tail = crate::site_runtime::read_log_tail(&log_path, 2048);
        let detail = tail.trim();
        return Err(crate::error::NewEnvError::Unsupported(if detail.is_empty() {
            "Caddy 启动超时，未生成 pidfile".to_string()
        } else {
            format!("Caddy 启动失败：\n{detail}")
        }));
    }
    Ok(())
}

/// Stop via the admin API. Works across CLI invocations because it targets
/// the running instance, not a local process handle.
pub fn cli_stop(install_root: &Path, state: &State) -> Result<()> {
    let version = active_caddy_version(state)
        .ok_or_else(|| crate::error::NewEnvError::NotFound("Caddy 未启用".into()))?;
    let root = installed_caddy_root(state, &version)
        .ok_or_else(|| crate::error::NewEnvError::NotFound(format!("Caddy {version} 未安装")))?;
    if cli_status(install_root).state != ProcessState::Running {
        // Nothing to stop. Treat as idempotent: the user asked for "stopped"
        // and that is already true.
        let _ = fs::remove_file(caddy_pidfile_path(install_root));
        cli_stop_php(install_root);
        return Ok(());
    }
    let exe = root.join("caddy.exe");
    let output = caddy_output(&exe, &["stop"])
        .map_err(|err| crate::error::NewEnvError::Unsupported(format!("Caddy stop 失败：{err}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(crate::error::NewEnvError::Unsupported(format!(
            "Caddy stop 失败：{}",
            stderr.trim()
        )));
    }
    let _ = fs::remove_file(caddy_pidfile_path(install_root));
    cli_stop_php(install_root);
    Ok(())
}

/// Reload via the admin API. Cross-process safe, like `cli_stop`.
pub fn cli_reload(install_root: &Path, state: &State) -> Result<()> {
    let version = active_caddy_version(state)
        .ok_or_else(|| crate::error::NewEnvError::NotFound("Caddy 未启用".into()))?;
    let root = installed_caddy_root(state, &version)
        .ok_or_else(|| crate::error::NewEnvError::NotFound(format!("Caddy {version} 未安装")))?;
    let exe = root.join("caddy.exe");
    if cli_status(install_root).state != ProcessState::Running {
        return Err(crate::error::NewEnvError::Unsupported(
            "Caddy 未运行，无法重载；请先点击启动".into(),
        ));
    }
    let config = caddyfile_path(install_root);
    validate_caddyfile(&root, &config).map_err(crate::error::NewEnvError::Unsupported)?;
    let config_arg = config.to_string_lossy().to_string();
    let output = caddy_output(&exe, &["reload", "--config", &config_arg])
        .map_err(|err| crate::error::NewEnvError::Unsupported(format!("Caddy reload 失败：{err}")))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(crate::error::NewEnvError::Unsupported(format!(
            "Caddy reload 失败：{}",
            stderr.trim()
        )))
    }
}

pub fn load_sites(install_root: &Path) -> SiteResult<CaddySiteStore> {
    let path = caddy_sites_path(install_root);
    let Some(mut store) = crate::util::optional(crate::util::read_protected::<CaddySiteStore>(&path, CADDY_SITES_SCHEMA_VERSION))
        .map_err(|e| format!("读取 {} 失败：{e}", path.display()))? else {
        return Ok(CaddySiteStore::empty());
    };
    if !(CADDY_SITES_SCHEMA_VERSION_MIN..=CADDY_SITES_SCHEMA_VERSION)
        .contains(&store.schema_version)
    {
        return Err(format!(
            "不支持的 Caddy 站点配置版本 {}（期望 {}）",
            store.schema_version, CADDY_SITES_SCHEMA_VERSION
        ));
    }
    store.schema_version = CADDY_SITES_SCHEMA_VERSION;
    for site in &mut store.sites {
        normalize_site(site);
    }
    Ok(store)
}

pub fn save_sites(install_root: &Path, store: &CaddySiteStore) -> SiteResult<()> {
    let path = caddy_sites_path(install_root);
    crate::util::write_protected(&path, store, CADDY_SITES_SCHEMA_VERSION)
        .map_err(|e| format!("保存 {} 失败：{e}", path.display()))
}

fn normalize_site(site: &mut CaddySite) {
    site.name = site.name.trim().to_string();
    site.address = site.address.trim().to_string();
    site.root = site.root.trim().to_string();
    for domain in &mut site.domains {
        *domain = domain.trim().to_lowercase();
    }
    if site.php.fastcgi_address.trim().is_empty() {
        site.php.fastcgi_address = "127.0.0.1".to_string();
    }
    site.php.config.normalize();
}

/// Allocate a FastCGI port for a Caddy site, from the Caddy-only range
/// (9101–9300, kept separate from Nginx's 9000–9100 php-cgi pool).
pub fn allocate_fastcgi_port(store: &CaddySiteStore) -> SiteResult<u16> {
    let reserved: BTreeSet<u16> = store
        .sites
        .iter()
        .filter(|site| site.php.enabled)
        .filter_map(|site| site.php.fastcgi_port)
        .collect();
    for port in CADDY_FASTCGI_PORT_START..=CADDY_FASTCGI_PORT_END {
        if reserved.contains(&port) {
            continue;
        }
        if TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return Ok(port);
        }
    }
    Err(format!(
        "Caddy FastCGI 端口 {CADDY_FASTCGI_PORT_START}–{CADDY_FASTCGI_PORT_END} 已全部被占用"
    ))
}

fn is_valid_site_id(id: &str) -> bool {
    let chars = id.chars();
    let Some(prefix) = chars.as_str().strip_prefix("caddy-site-") else {
        return false;
    };
    !prefix.is_empty() && chars.count() > 0 && prefix.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Generate a fresh id that does not collide with any existing site.
///
/// Mirrors the Nginx generator: a time-based value mixed with a process-local
/// counter, so ids are not reused after deletion and stay unique across runs.
pub fn generate_site_id(store: &CaddySiteStore) -> String {
    use std::sync::atomic::AtomicU64;
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    loop {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos() as u64)
            .unwrap_or(0);
        let counter = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mixed = nanos ^ counter.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let id = format!("caddy-site-{:08x}", (mixed ^ (mixed >> 32)) as u32);
        if store.site(&id).is_none() {
            return id;
        }
    }
}

/// Validate a site before it is persisted.
///
/// Stage 1 is static sites only: no PHP, no HTTPS. Every address is forced to
/// carry an explicit `http://` scheme so Caddy never attempts automatic HTTPS.
pub fn validate_site(store: &CaddySiteStore, candidate: &CaddySite, state: &State) -> Vec<String> {
    let mut errors = Vec::new();

    if !is_valid_site_id(&candidate.id) {
        errors.push("站点 id 格式不正确（应为 caddy-site-<小写字母数字->）".to_string());
    }
    if candidate.name.trim().is_empty() {
        errors.push("站点名称不能为空".to_string());
    } else if candidate.name.chars().count() > 120 {
        errors.push("站点名称不能超过 120 个字符".to_string());
    }
    if candidate.address != "127.0.0.1" && candidate.address != "0.0.0.0" {
        errors.push("监听地址只能是 127.0.0.1 或 0.0.0.0".to_string());
    }
    if candidate.port == 0 {
        errors.push("监听端口必须在 1–65535 之间".to_string());
    }
    if candidate.port == ADMIN_PORT {
        errors.push(format!("端口 {ADMIN_PORT} 被 Caddy admin 接口占用，请换一个端口"));
    }

    // Reject ports already bound by another process. Skipped when:
    // - the candidate already exists (editing it: the running Caddy may hold
    //   the port under this very site), or
    // - another site in the store already claims the port (reported below).
    let exists = store.site(&candidate.id).is_some();
    let claimed = store.sites.iter().any(|other| {
        other.id != candidate.id && other.address == candidate.address && other.port == candidate.port
    });
    if candidate.port != 0
        && candidate.port != ADMIN_PORT
        && !exists
        && !claimed
        && (candidate.address == "127.0.0.1" || candidate.address == "0.0.0.0")
        && !port_available(&candidate.address, candidate.port)
    {
        errors.push(format!(
            "端口 {}:{} 已被其他进程占用",
            candidate.address, candidate.port
        ));
    }

    if candidate.root.is_empty() {
        errors.push("站点根目录不能为空".to_string());
    } else if candidate.root.contains('"')
        || candidate.root.chars().any(|c| c == '\r' || c == '\n')
    {
        errors.push("站点根目录不能包含引号或换行符".to_string());
    } else {
        let root = Path::new(&candidate.root);
        if !root.is_absolute() {
            errors.push("站点根目录必须是绝对路径".to_string());
        } else if !root.is_dir() {
            errors.push(format!("站点根目录不存在或不是目录：{}", candidate.root));
        }
    }

    if candidate.index.is_empty() {
        errors.push("入口文件至少需要选择一个".to_string());
    }
    let mut seen = BTreeSet::new();
    for entry in &candidate.index {
        if entry.is_empty()
            || entry == "."
            || entry == ".."
            || entry.contains('/')
            || entry.contains('\\')
            || entry.contains('"')
            || entry.chars().any(|c| c == '\r' || c == '\n')
        {
            errors.push(format!("入口文件名不合法：{entry}"));
            continue;
        }
        if !seen.insert(entry.as_str()) {
            errors.push(format!("入口文件重复：{entry}"));
        }
    }

    for domain in &candidate.domains {
        if let Some(message) = validate_domain(domain) {
            errors.push(message);
        }
    }

    if candidate.php.enabled {
        if candidate.php.fastcgi_address != "127.0.0.1" {
            errors.push("FastCGI 地址目前仅支持 127.0.0.1".to_string());
        }
        let mut php_root = None;
        match candidate.php.version.as_deref() {
            Some(version) if !version.trim().is_empty() => {
                let installed = state
                    .installed
                    .iter()
                    .any(|entry| entry.runtime == "php" && entry.version == version);
                if !installed {
                    errors.push(format!("PHP 版本 {version} 尚未安装"));
                } else {
                    php_root = crate::sites::installed_runtime_root(state, "php", version);
                }
            }
            _ => errors.push("启用 PHP 时必须选择 PHP 版本".to_string()),
        }
        if candidate.php.config.managed {
            if let Some(root) = php_root.as_deref() {
                errors.extend(php_site::validate_php_config(
                    Some(root),
                    &candidate.php.config,
                ));
            }
        }
        match candidate.php.fastcgi_port {
            Some(port) if (CADDY_FASTCGI_PORT_START..=CADDY_FASTCGI_PORT_END).contains(&port) => {
                for other in &store.sites {
                    if other.id != candidate.id
                        && other.php.enabled
                        && other.php.fastcgi_port == Some(port)
                    {
                        errors.push(format!(
                            "FastCGI 端口 {port} 已被站点「{}」使用",
                            other.name
                        ));
                    }
                }
            }
            Some(_) => errors.push(format!(
                "Caddy FastCGI 端口必须在 {CADDY_FASTCGI_PORT_START}–{CADDY_FASTCGI_PORT_END} 之间"
            )),
            None => errors.push("启用 PHP 时尚未分配 FastCGI 端口".to_string()),
        }
    }

    // Address collisions: same listen address + port, or same domain.
    // Mirrors the Nginx rules: a site without domains takes the address:port
    // exclusively; sites with domains may share a port only when domains differ.
    for other in &store.sites {
        if other.id == candidate.id {
            continue;
        }
        if other.address == candidate.address && other.port == candidate.port {
            if candidate.domains.is_empty() {
                errors.push(format!(
                    "无域名站点要求独占 {}:{}，该端口已被站点「{}」使用",
                    candidate.address, candidate.port, other.name
                ));
            } else if other.domains.is_empty() {
                errors.push(format!(
                    "{}:{} 已被无域名站点「{}」独占，不能再添加其他站点",
                    candidate.address, candidate.port, other.name
                ));
            }
        }
        for domain in &candidate.domains {
            if other.domains.iter().any(|value| value == domain) {
                errors.push(format!("域名 {domain} 已被站点「{}」使用", other.name));
            }
        }
    }

    if active_caddy_version(state).is_none() {
        errors.push("请先在「环境 → Caddy」启用一个已安装的 Caddy 版本，再保存站点".to_string());
    }

    errors
}

fn validate_domain(domain: &str) -> Option<String> {
    if domain.is_empty() || domain.len() > 253 {
        return Some(format!("域名不合法：{domain}"));
    }
    if domain.contains(char::is_whitespace) || domain.contains('"') {
        return Some(format!("域名不合法：{domain}"));
    }
    let permitted = domain
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '*');
    if !permitted {
        return Some(format!("域名不合法：{domain}"));
    }
    None
}

/// Caddy sites that reference a given runtime version. Mirrors the Nginx
/// `sites_referencing_version`: for "php" it lists every Caddy site whose PHP
/// is enabled on that version; for "caddy" it lists every Caddy site at all
/// (any site depends on a Caddy install to serve).
pub fn sites_referencing_version(
    install_root: &Path,
    runtime: &str,
    version: &str,
) -> SiteResult<Vec<String>> {
    let store = load_sites(install_root)?;
    let mut referenced = Vec::new();
    for site in &store.sites {
        let hit = match runtime {
            "php" => {
                site.php.enabled && site.php.version.as_deref() == Some(version)
            }
            "caddy" => true,
            _ => false,
        };
        if hit {
            referenced.push(format!("{} ({})", site.name, site.id));
        }
    }
    Ok(referenced)
}

pub fn active_caddy_version(state: &State) -> Option<String> {
    let version = state.active.get("caddy")?.version.clone();
    state.installed.iter().any(|entry| {
        entry.runtime == "caddy" && entry.version == version
    }).then_some(version)
}

pub fn installed_caddy_root(state: &State, version: &str) -> Option<PathBuf> {
    state.installed.iter().find(|entry| {
        entry.runtime == "caddy" && entry.version == version
    }).map(|entry| entry.path.clone())
}

/// Check whether the given address:port can be bound right now.
pub fn port_available(address: &str, port: u16) -> bool {
    TcpListener::bind((address, port)).is_ok()
}

fn caddy_escaped_path(path: &str) -> String {
    path.replace('\\', "/").replace('"', "\\\"")
}

pub fn caddy_site_log_dir(install_root: &Path, site_id: &str) -> PathBuf {
    install_root.join("logs").join("caddy").join(site_id)
}

fn ensure_caddy_log_dirs(install_root: &Path, store: &CaddySiteStore) {
    for site in &store.sites {
        if !site.enabled {
            continue;
        }
        let dir = caddy_site_log_dir(install_root, &site.id);
        let _ = fs::create_dir_all(dir);
    }
}

fn site_addresses(site: &CaddySite) -> Vec<String> {
    if site.domains.is_empty() {
        vec![format!("http://{}:{}", site.address, site.port)]
    } else {
        site.domains
            .iter()
            .map(|domain| format!("http://{domain}:{}", site.port))
            .collect()
    }
}

/// Render the entire Caddyfile from the site store.
///
/// `auto_https off` is mandatory for local development: without it Caddy tries
/// to obtain certificates for any hostname or IP present in an address.
///
/// Only enabled sites are emitted. Disabled sites are listed as a comment so
/// the file stays readable, but they must not produce a live site block —
/// otherwise Caddy would serve them regardless of the `enabled` flag.
pub fn generate_caddyfile(install_root: &Path, store: &CaddySiteStore) -> String {
    let mut lines = vec![
        "{".to_string(),
        "\tauto_https off".to_string(),
        "}".to_string(),
        String::new(),
    ];

    for site in &store.sites {
        let header = format!("# {} ({})", site.name, site.id);
        if !site.enabled {
            lines.push(format!("{header} — disabled"));
            continue;
        }
        lines.push(header);
        let log_dir = caddy_site_log_dir(install_root, &site.id);
        let access_log = caddy_escaped_path(&log_dir.join("access.log").to_string_lossy());
        let error_log = caddy_escaped_path(&log_dir.join("error.log").to_string_lossy());
        // Multiple domains share one site block via space-separated addresses.
        for address in site_addresses(site) {
            lines.push(format!("{address} {{"));
            lines.push(format!("\troot * \"{}\"", caddy_escaped_path(&site.root)));
            if site.php.enabled {
                let port = site.php.fastcgi_port.unwrap_or(CADDY_FASTCGI_PORT_START);
                lines.push(format!(
                    "\tphp_fastcgi {}:{} {{",
                    site.php.fastcgi_address, port
                ));
                // Same `try_files` shape as the Nginx side (`$uri =404`):
                // a missing path must 404 rather than being rewritten to
                // index.php.
                lines.push("\t\ttry_files {path} {path}/index.php =404".to_string());
                lines.push("\t}".to_string());
            }
            if site.index.is_empty() {
                lines.push("\tfile_server".to_string());
            } else {
                lines.push("\tfile_server {".to_string());
                lines.push(format!("\t\tindex {}", site.index.join(" ")));
                lines.push("\t}".to_string());
            }
            lines.push("\tlog {".to_string());
            lines.push(format!("\t\toutput file \"{access_log}\" {{"));
            lines.push("\t\t\troll_size 10mb".to_string());
            lines.push("\t\t\troll_keep 3".to_string());
            lines.push("\t\t}".to_string());
            lines.push("\t\tformat console".to_string());
            lines.push("\t}".to_string());
            lines.push("\tlog errors {".to_string());
            lines.push(format!("\t\toutput file \"{error_log}\" {{"));
            lines.push("\t\t\troll_size 10mb".to_string());
            lines.push("\t\t\troll_keep 3".to_string());
            lines.push("\t\t}".to_string());
            lines.push("\t\tformat console".to_string());
            lines.push("\t\tlevel ERROR".to_string());
            lines.push("\t}".to_string());
            lines.push("}".to_string());
            lines.push(String::new());
        }
    }

    lines.join("\n")
}

/// Validate a Caddyfile with `caddy validate --config`.
pub fn validate_caddyfile(root: &Path, path: &Path) -> SiteResult<()> {
    let exe = root.join("caddy.exe");
    if !exe.is_file() {
        return Err(format!("未找到 Caddy 可执行文件：{}", exe.display()));
    }
    let output = caddy_output(
        &exe,
        &["validate", "--config", &path.to_string_lossy()],
    )
    .map_err(|err| format!("无法执行 Caddy 校验：{err}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = if stderr.trim().is_empty() { &stdout } else { &stderr };
        Err(format!("Caddy 配置校验失败：\n{}", detail.trim()))
    }
}

/// Write the generated Caddyfile with a one-generation backup.
pub fn write_caddyfile(install_root: &Path, content: &str) -> SiteResult<()> {
    let dir = caddy_config_dir(install_root);
    fs::create_dir_all(&dir)
        .map_err(|err| format!("创建 Caddy 配置目录失败：{err}"))?;
    let path = caddyfile_path(install_root);
    if path.is_file() {
        let backup = dir.join("Caddyfile.bak");
        let _ = fs::copy(&path, &backup);
    }
    fs::write(&path, content).map_err(|err| format!("写入 Caddyfile 失败：{err}"))
}

struct CaddyManagedPhp {
    process: ManagedProcess,
    version: String,
    port: u16,
    config_fingerprint: String,
}

struct RuntimeInner {
    managed: Option<ManagedProcess>,
    last_error: Option<String>,
    php: std::collections::HashMap<String, CaddyManagedPhp>,
    php_errors: std::collections::HashMap<String, String>,
}

/// Single-instance Caddy process manager.
///
/// The process lifecycle uses `site_runtime::spawn_managed`, which already
/// implements Windows Job Object (KILL_ON_JOB_CLOSE), stdout/stderr capture
/// and process-tree termination.
pub struct CaddyRuntime {
    inner: Mutex<RuntimeInner>,
}

impl Default for CaddyRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl CaddyRuntime {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(RuntimeInner {
                managed: None,
                last_error: None,
                php: std::collections::HashMap::new(),
                php_errors: std::collections::HashMap::new(),
            }),
        }
    }

    pub fn status(&self, install_root: &Path) -> CaddyStatus {
        let mut inner = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        // Poll the managed child first to notice an unexpected exit and record
        // the error. Whether Caddy is running is decided solely by the pidfile
        // (shared by the GUI and CLI startup paths).
        if let Some(process) = inner.managed.as_mut() {
            match process.poll() {
                Ok(None) => {}
                Ok(Some(status)) => {
                    inner.managed = None;
                    if !status.success() {
                        inner.last_error = Some(format!("Caddy 意外退出（{status}）"));
                    }
                }
                Err(err) => {
                    inner.managed = None;
                    inner.last_error = Some(format!("检查 Caddy 进程失败：{err}"));
                }
            }
        }
        let running = cli_status(install_root).state == ProcessState::Running;
        if running {
            return CaddyStatus {
                state: ProcessState::Running,
                last_error: None,
            };
        }
        CaddyStatus {
            state: if inner.last_error.is_some() {
                ProcessState::Error
            } else {
                ProcessState::Stopped
            },
            last_error: inner.last_error.clone(),
        }
    }

    pub fn start(&self, install_root: &Path, state: &State) -> Result<()> {
        let version = active_caddy_version(state)
            .ok_or_else(|| crate::error::NewEnvError::NotFound("Caddy 未启用".into()))?;
        let root = installed_caddy_root(state, &version)
            .ok_or_else(|| crate::error::NewEnvError::NotFound(format!("Caddy {version} 未安装")))?;
        let exe = root.join("caddy.exe");
        let config = caddyfile_path(install_root);
        if !config.is_file() {
            let content = generate_caddyfile(install_root, &load_sites(install_root).map_err(crate::error::NewEnvError::Blocked)?);
            write_caddyfile(install_root, &content)
                .map_err(crate::error::NewEnvError::Unsupported)?;
        }
        validate_caddyfile(&root, &config)
            .map_err(crate::error::NewEnvError::Unsupported)?;
        ensure_caddy_log_dirs(install_root, &load_sites(install_root).map_err(crate::error::NewEnvError::Blocked)?);
        if !port_available("127.0.0.1", ADMIN_PORT) {
            let detail = if cli_status(install_root).state == ProcessState::Running {
                format!(
                    "Caddy 已由命令行启动（admin 端口 {ADMIN_PORT} 被占用）；请先执行 `newenv caddy-site stop`，或直接使用命令行管理"
                )
            } else {
                format!("Caddy admin 端口 {ADMIN_PORT} 已被占用，无法启动")
            };
            return Err(crate::error::NewEnvError::Unsupported(detail));
        }

        // Start php-cgi for enabled PHP sites before Caddy, so the FastCGI
        // upstreams are listening when the Caddyfile is loaded.
        let store = load_sites(install_root).map_err(crate::error::NewEnvError::Blocked)?;
        self.start_php_sites(install_root, state, &store)
            .map_err(crate::error::NewEnvError::Unsupported)?;

        let mut inner = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(process) = inner.managed.as_mut() {
            if matches!(process.poll(), Ok(None)) {
                return Err(crate::error::NewEnvError::Unsupported("Caddy 已在运行".into()));
            }
        }
        let pidfile = caddy_pidfile_path(install_root);
        let args = vec![
            "run".to_string(),
            "--config".to_string(),
            config.to_string_lossy().to_string(),
            "--pidfile".to_string(),
            pidfile.to_string_lossy().to_string(),
        ];
        let log = caddy_log_path(install_root);
        let process = spawn_managed(&exe, &args, &root, &log, &[])
            .map_err(|err| crate::error::NewEnvError::Unsupported(err))?;
        inner.managed = Some(process);
        inner.last_error = None;
        Ok(())
    }

    fn start_php_sites(
        &self,
        install_root: &Path,
        state: &State,
        store: &CaddySiteStore,
    ) -> std::result::Result<(), String> {
        for site in &store.sites {
            if !site.enabled || !site.php.enabled {
                continue;
            }
            self.start_php(install_root, state, site)?;
        }
        Ok(())
    }

    fn start_php(&self, install_root: &Path, state: &State, site: &CaddySite) -> std::result::Result<(), String> {
        let version = site
            .php
            .version
            .as_deref()
            .ok_or_else(|| format!("站点「{}」启用了 PHP 但未指定 PHP 版本", site.name))?;
        let port = site
            .php
            .fastcgi_port
            .ok_or_else(|| format!("站点「{}」启用了 PHP 但未分配 FastCGI 端口", site.name))?;
        let php_root = state
            .installed
            .iter()
            .find(|entry| entry.runtime == "php" && entry.version == version)
            .map(|entry| entry.path.clone())
            .ok_or_else(|| format!("PHP 版本 {version} 尚未安装"))?;
        let exe = php_root.join("php-cgi.exe");
        if !exe.is_file() {
            return Err(format!("未找到 php-cgi.exe：{}", exe.display()));
        }
        let fingerprint = php_site::config_fingerprint(&site.php.config);
        let mut inner = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(existing) = inner.php.get(&site.id) {
            if existing.version == version
                && existing.port == port
                && existing.config_fingerprint == fingerprint
            {
                return Ok(());
            }
            // The site's PHP version, FastCGI port or php.ini changed:
            // restart its php-cgi so the change takes effect.
            if let Some(mut managed) = inner.php.remove(&site.id) {
                let _ = managed.process.terminate();
            }
        }
        crate::site_runtime::check_port_free(port).map_err(|err| {
            format!("FastCGI 端口 127.0.0.1:{port} 不可用：{err}")
        })?;
        let log_path = crate::site_runtime::php_cgi_log_path(install_root, port);
        if let Some(parent) = log_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let php_config_dir = php_site::prepare_php_cgi_env(
            install_root,
            &php_root,
            &site.id,
            &site.php.config,
        )?;
        let php_config_text = php_config_dir.to_string_lossy().to_string();
        let args = vec!["-b".to_string(), format!("127.0.0.1:{port}")];
        let mut process = spawn_managed(
            &exe,
            &args,
            &php_root,
            &log_path,
            &[("PHPRC", php_config_text)],
        )?;
        if let Err(err) = crate::site_runtime::wait_php_ready(&mut process, port, &log_path) {
            let _ = process.terminate();
            return Err(format!("启动站点「{}」的 php-cgi 失败：{err}", site.name));
        }
        let pid = process.pid();
        inner.php.insert(
            site.id.clone(),
            CaddyManagedPhp {
                process,
                version: version.to_string(),
                port,
                config_fingerprint: fingerprint.clone(),
            },
        );
        inner.php_errors.remove(&site.id);
        drop(inner);
        // Record the pid so the CLI / a later invocation can stop it too.
        record_php_pid(
            install_root,
            &site.id,
            pid,
            version,
            port,
            &fingerprint,
        );
        Ok(())
    }

    fn stop_all_php(&self, install_root: &Path) {
        let mut inner = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        let ids = inner.php.keys().cloned().collect::<Vec<_>>();
        for id in ids {
            if let Some(mut managed) = inner.php.remove(&id) {
                let _ = managed.process.terminate();
            }
        }
        drop(inner);
        let Ok(_guard) = util::lock(&caddy_php_pids_path(install_root)) else { return };
        let _ = fs::remove_file(caddy_php_pids_path(install_root));
    }

    pub fn reload(&self, install_root: &Path, state: &State) -> Result<()> {
        cli_reload(install_root, state)
    }

    /// Stop the running instance. Prefers the admin API so a GUI-started and
    /// a CLI-started instance are both stoppable from either side; falls back
    /// to terminating the in-memory child when the admin endpoint is gone.
    pub fn stop(&self, install_root: &Path, state: &State) -> Result<()> {
        let admin = if cli_status(install_root).state == ProcessState::Running {
            cli_stop(install_root, state)
        } else {
            Ok(())
        };
        let mut inner = self.inner.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(process) = inner.managed.as_mut() {
            if matches!(process.poll(), Ok(None)) {
                let _ = process.terminate();
            }
            inner.managed = None;
        }
        drop(inner);
        self.stop_all_php(install_root);
        admin
    }

    /// Reconcile the php-cgi pool with the store: start php for enabled PHP
    /// sites, stop php processes whose site was disabled or removed.
    pub fn reconcile_php(
        &self,
        install_root: &Path,
        state: &State,
        store: &CaddySiteStore,
    ) -> Result<()> {
        let wanted: Vec<&CaddySite> = store
            .sites
            .iter()
            .filter(|site| site.enabled && site.php.enabled)
            .collect();
        {
            let mut inner = self.inner.lock().unwrap_or_else(|err| err.into_inner());
            let wanted_ids: Vec<String> = wanted.iter().map(|site| site.id.clone()).collect();
            let stale: Vec<String> = inner
                .php
                .keys()
                .filter(|id| !wanted_ids.contains(id))
                .cloned()
                .collect();
            for id in stale {
                if let Some(mut managed) = inner.php.remove(&id) {
                    let _ = managed.process.terminate();
                }
            }
        }
        let wanted_ids: std::collections::BTreeSet<String> =
            wanted.iter().map(|site| site.id.clone()).collect();
        for site in &wanted {
            self.start_php(install_root, state, site)
                .map_err(crate::error::NewEnvError::Unsupported)?;
        }
        // Drop pid records for sites that are no longer wanted (disabled,
        // removed, or PHP turned off) so php-cgi.json tracks only live sites.
        let _guard = util::lock(&caddy_php_pids_path(install_root))?;
        let mut pids = read_php_pids(install_root);
        let stale_pids: Vec<String> = pids
            .keys()
            .filter(|id| !wanted_ids.contains(*id))
            .cloned()
            .collect();
        for id in &stale_pids {
            if let Some(entry) = pids.remove(id) {
                let pid = entry.pid();
                if pid_alive(pid) {
                    kill_pid_tree(pid);
                }
            }
        }
        if !stale_pids.is_empty() {
            write_php_pids(install_root, &pids);
        }
        Ok(())
    }

    /// Stop php-cgi processes for sites that are disabled or removed, and
    /// prune their pid records. Only meaningful while the runtime is running
    /// (the caller must gate on status == Running).
    pub fn stop_stale_php(&self, install_root: &Path, store: &CaddySiteStore) {
        let wanted: std::collections::BTreeSet<String> = store
            .sites
            .iter()
            .filter(|site| site.enabled && site.php.enabled)
            .map(|site| site.id.clone())
            .collect();
        {
            let mut inner = self.inner.lock().unwrap_or_else(|err| err.into_inner());
            let stale: Vec<String> = inner
                .php
                .keys()
                .filter(|id| !wanted.contains(*id))
                .cloned()
                .collect();
            for id in stale {
                if let Some(mut managed) = inner.php.remove(&id) {
                    let _ = managed.process.terminate();
                }
            }
        }
        let Ok(_guard) = util::lock(&caddy_php_pids_path(install_root)) else { return };
        let mut pids = read_php_pids(install_root);
        let stale: Vec<String> = pids
            .keys()
            .filter(|id| !wanted.contains(*id))
            .cloned()
            .collect();
        for id in &stale {
            if let Some(entry) = pids.remove(id) {
                let pid = entry.pid();
                if pid_alive(pid) {
                    kill_pid_tree(pid);
                }
            }
        }
        if !stale.is_empty() {
            write_php_pids(install_root, &pids);
        }
    }
}

/// Apply a site-store change: persist data, regenerate and validate the
/// Caddyfile, and reload the running process. Any failure restores the previous
/// store and Caddyfile.
pub fn apply_site_change(
    install_root: &Path,
    state: &State,
    runtime: &CaddyRuntime,
    store_after: &CaddySiteStore,
) -> Result<()> {
    let _guard = util::lock(&caddy_sites_path(install_root))?;
    let previous = load_sites(install_root).map_err(crate::error::NewEnvError::Blocked)?;
    let path = caddy_sites_path(install_root);
    let previous_bytes = util::optional(fs::read(&path).map_err(Into::into))?;
    let previous_config = util::optional(fs::read_to_string(caddyfile_path(install_root)).map_err(Into::into))?
        .unwrap_or_default();

    let mut php_writes: Vec<(PathBuf, String)> = Vec::new();
    let mut php_remove: Vec<PathBuf> = Vec::new();
    let mut php_dirs_remove: Vec<PathBuf> = Vec::new();
    let mut php_validate: Vec<String> = Vec::new();
    for site in &store_after.sites {
        let ini_path = php_site::php_site_config_path(install_root, &site.id);
        let config_dir = php_site::php_site_config_dir(install_root, &site.id);
        if site.php.enabled && site.php.config.managed {
            let version = site.php.version.as_deref().ok_or_else(|| {
                crate::error::NewEnvError::Unsupported(format!(
                    "站点「{}」启用了 PHP 但未指定 PHP 版本",
                    site.name
                ))
            })?;
            let php_root = crate::sites::installed_runtime_root(state, "php", version)
                .ok_or_else(|| {
                    crate::error::NewEnvError::Unsupported(format!("PHP 版本 {version} 尚未安装"))
                })?;
            let content = php_site::generate_php_ini(&php_root, &site.id, &site.php.config)
                .map_err(crate::error::NewEnvError::Unsupported)?;
            let existing = fs::read_to_string(&ini_path).ok();
            if existing.as_deref() != Some(content.as_str()) {
                php_writes.push((ini_path, content));
            }
            php_validate.push(site.id.clone());
        } else if ini_path.exists() || config_dir.exists() {
            if ini_path.exists() {
                php_remove.push(ini_path);
            }
            if config_dir.exists() {
                php_dirs_remove.push(config_dir);
            }
        }
    }
    for old in &previous.sites {
        if store_after.site(&old.id).is_none() {
            let ini_path = php_site::php_site_config_path(install_root, &old.id);
            let config_dir = php_site::php_site_config_dir(install_root, &old.id);
            if ini_path.exists() && !php_remove.contains(&ini_path) {
                php_remove.push(ini_path);
            }
            if config_dir.exists() && !php_dirs_remove.contains(&config_dir) {
                php_dirs_remove.push(config_dir);
            }
        }
    }
    let mut php_snapshots: Vec<(PathBuf, Option<Vec<u8>>)> = Vec::new();
    for snapshot_path in php_writes
        .iter()
        .map(|(item, _)| item.clone())
        .chain(php_remove.iter().cloned())
    {
        if php_snapshots
            .iter()
            .any(|(existing, _)| existing == &snapshot_path)
        {
            continue;
        }
        let bytes = match fs::read(&snapshot_path) {
            Ok(bytes) => Some(bytes),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => {
                return Err(crate::error::NewEnvError::Unsupported(format!(
                    "备份 PHP 配置失败（{}）：{err}",
                    snapshot_path.display()
                )));
            }
        };
        php_snapshots.push((snapshot_path, bytes));
    }

    save_sites(install_root, store_after).map_err(crate::error::NewEnvError::Unsupported)?;
    let result = (|| -> Result<()> {
        for (php_path, content) in &php_writes {
            util::replace(php_path, content.as_bytes())?;
        }
        for php_path in &php_remove {
            if php_path.exists() {
                fs::remove_file(php_path).map_err(|err| {
                    crate::error::NewEnvError::Unsupported(format!(
                        "删除站点 PHP 配置失败（{}）：{err}",
                        php_path.display()
                    ))
                })?;
            }
        }
        for site_id in &php_validate {
            let site = store_after
                .site(site_id)
                .ok_or_else(|| crate::error::NewEnvError::Unsupported(format!("站点 {site_id} 不存在")))?;
            let version = site.php.version.as_deref().ok_or_else(|| {
                crate::error::NewEnvError::Unsupported(format!(
                    "站点「{}」启用了 PHP 但未指定 PHP 版本",
                    site.name
                ))
            })?;
            let php_root = crate::sites::installed_runtime_root(state, "php", version)
                .ok_or_else(|| {
                    crate::error::NewEnvError::Unsupported(format!("PHP 版本 {version} 尚未安装"))
                })?;
            let config_dir = php_site::php_site_config_dir(install_root, site_id);
            php_site::validate_php_ini_with_binary(&php_root, &config_dir, &site.php.config)
                .map_err(|err| {
                    crate::error::NewEnvError::Unsupported(format!(
                        "站点「{}」PHP 配置校验失败：\n{err}",
                        site.name
                    ))
                })?;
        }
        let content = generate_caddyfile(install_root, store_after);
        write_caddyfile(install_root, &content)
            .map_err(crate::error::NewEnvError::Unsupported)?;
        ensure_caddy_log_dirs(install_root, store_after);
        let version = active_caddy_version(state);
        if let Some(version) = version {
            if let Some(root) = installed_caddy_root(state, &version) {
                validate_caddyfile(&root, &caddyfile_path(install_root))
                    .map_err(crate::error::NewEnvError::Unsupported)?;
                if runtime.status(install_root).state == ProcessState::Running {
                    runtime.reconcile_php(install_root, state, store_after)?;
                    runtime.reload(install_root, state)?;
                } else {
                    // Even with Caddy stopped, prune php-cgi pid records for
                    // sites that were disabled/removed so php-cgi.json stays
                    // consistent.
                    runtime.stop_stale_php(install_root, store_after);
                }
            }
        }
        let removed: Vec<&CaddySite> = previous
            .sites
            .iter()
            .filter(|site| store_after.site(&site.id).is_none())
            .collect();
        for site in removed {
            let dir = caddy_site_log_dir(install_root, &site.id);
            if dir.exists() {
                if let Err(err) = fs::remove_dir_all(&dir) {
                    if err.kind() != std::io::ErrorKind::NotFound {
                        eprintln!(
                            "清除 Caddy 站点日志目录失败（{}）：{err}",
                            dir.display()
                        );
                    }
                }
            }
        }
        for warning in php_site::cleanup_php_config_dirs(&php_dirs_remove) {
            eprintln!("{warning}");
        }
        Ok(())
    })();

    if result.is_err() {
        let _ = write_caddyfile(install_root, &previous_config);
        for (snapshot_path, previous_file) in &php_snapshots {
            match previous_file {
                Some(bytes) => {
                    let _ = util::replace(snapshot_path, bytes);
                }
                None => {
                    let _ = fs::remove_file(snapshot_path);
                }
            }
        }
        if let Some(bytes) = previous_bytes {
            util::replace(&path, &bytes)?;
        } else {
            // A failed first save must not be resurrected by recovery.
            fs::remove_file(path.with_added_extension("bak"))?;
            fs::remove_file(path)?;
        }
    }
    result
}

/// Add or update a single site after validation.
///
/// Returns the validation errors as a list when the candidate is rejected,
/// so callers (CLI and GUI) can present them differently.
pub fn save_site(
    install_root: &Path,
    state: &State,
    runtime: &CaddyRuntime,
    candidate: &CaddySite,
) -> std::result::Result<(), Vec<String>> {
    let _guard = util::lock(&caddy_sites_path(install_root)).map_err(|e| vec![e.to_string()])?;
    let store = load_sites(install_root)
        .map_err(|err| vec![err])?;
    let errors = validate_site(&store, candidate, state);
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut store_after = store.clone();
    let is_new = store.site(&candidate.id).is_none();
    if is_new {
        store_after.sites.push(candidate.clone());
    } else if let Some(slot) = store_after.sites.iter_mut().find(|site| site.id == candidate.id) {
        *slot = candidate.clone();
    }
    apply_site_change(install_root, state, runtime, &store_after).map_err(|err| vec![err.to_string()])
}

/// Enable or disable a single site.
pub fn set_site_enabled(
    install_root: &Path,
    state: &State,
    runtime: &CaddyRuntime,
    site_id: &str,
    enabled: bool,
) -> std::result::Result<(), String> {
    let _guard = util::lock(&caddy_sites_path(install_root)).map_err(|e| e.to_string())?;
    let store = load_sites(install_root)?;
    if store.site(site_id).is_none() {
        return Err(format!("未找到站点 {site_id}"));
    }
    let mut store_after = store.clone();
    if let Some(slot) = store_after.sites.iter_mut().find(|site| site.id == site_id) {
        slot.enabled = enabled;
    }
    apply_site_change(install_root, state, runtime, &store_after).map_err(|err| err.to_string())
}

/// Remove a single site.
pub fn remove_site(
    install_root: &Path,
    state: &State,
    runtime: &CaddyRuntime,
    site_id: &str,
) -> std::result::Result<(), String> {
    let _guard = util::lock(&caddy_sites_path(install_root)).map_err(|e| e.to_string())?;
    let store = load_sites(install_root)?;
    if store.site(site_id).is_none() {
        return Err(format!("未找到站点 {site_id}"));
    }
    let mut store_after = store.clone();
    store_after.sites.retain(|site| site.id != site_id);
    apply_site_change(install_root, state, runtime, &store_after).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(id: &str, name: &str, port: u16, enabled: bool) -> CaddySite {
        CaddySite {
            id: id.to_string(),
            name: name.to_string(),
            enabled,
            address: "127.0.0.1".to_string(),
            port,
            domains: vec![],
            root: std::env::temp_dir().to_string_lossy().to_string(),
            index: vec!["index.html".to_string()],
            php: CaddySitePhp::default(),
        }
    }

    #[test]
    fn caddyfile_disables_https_and_skips_disabled_sites() {
        let store = CaddySiteStore {
            schema_version: 1,
            sites: vec![
                site("caddy-site-1", "one", 8081, true),
                site("caddy-site-2", "two", 8082, false),
            ],
        };
        let text = generate_caddyfile(Path::new("unused"), &store);
        assert!(text.contains("auto_https off"));
        assert!(text.contains("http://127.0.0.1:8081 {"));
        // A disabled site must not produce a live block: Caddy would serve it.
        assert!(!text.contains("http://127.0.0.1:8082 {"));
        assert!(text.contains("file_server"));
    }

    #[test]
    fn caddyfile_emits_index_and_multiple_domain_addresses() {
        let mut one = site("caddy-site-1", "one", 8081, true);
        one.domains = vec!["a.test".to_string(), "b.test".to_string()];
        one.index = vec!["index.html".to_string(), "default.html".to_string()];
        let store = CaddySiteStore {
            schema_version: 1,
            sites: vec![one],
        };
        let text = generate_caddyfile(Path::new("unused"), &store);
        assert!(text.contains("http://a.test:8081 {"));
        assert!(text.contains("http://b.test:8081 {"));
        assert!(text.contains("index index.html default.html"));
    }

    #[test]
    fn port_conflicts_consider_disabled_sites() {
        let mut store = CaddySiteStore::empty();
        store.sites.push(site("caddy-site-1", "one", 8081, false));
        let state = State::empty();

        let candidate = site("caddy-site-2", "two", 8081, true);
        let errors = validate_site(&store, &candidate, &state);
        assert!(
            errors.iter().any(|e| e.contains("已被站点")),
            "disabled sites still occupy their port"
        );
    }

    #[test]
    fn domains_may_share_a_port_but_not_a_domain() {
        let mut store = CaddySiteStore::empty();
        let mut first = site("caddy-site-1", "one", 8081, true);
        first.domains = vec!["a.test".to_string()];
        store.sites.push(first);
        let state = State::empty();

        let mut second = site("caddy-site-2", "two", 8081, true);
        second.domains = vec!["b.test".to_string()];
        let errors = validate_site(&store, &second, &state);
        assert!(
            !errors.iter().any(|e| e.contains("独占")),
            "domains may share a port when domains differ: {errors:?}"
        );

        let mut same = site("caddy-site-3", "three", 8081, true);
        same.domains = vec!["a.test".to_string()];
        let errors = validate_site(&store, &same, &state);
        assert!(errors.iter().any(|e| e.contains("域名 a.test")));
    }

    #[test]
    fn site_ids_are_validated() {
        assert!(is_valid_site_id("caddy-site-1"));
        assert!(is_valid_site_id("caddy-site-abc123"));
        assert!(!is_valid_site_id("site-1"));
        assert!(!is_valid_site_id("caddy-site-"));
        assert!(!is_valid_site_id("caddy-site-ABC"));
    }

    #[test]
    fn port_conflicts_and_admin_port_are_rejected() {
        let mut store = CaddySiteStore::empty();
        let first = site("caddy-site-1", "one", 8081, true);
        store.sites.push(first.clone());
        let state = State::empty();

        let duplicate = site("caddy-site-2", "two", 8081, true);
        let errors = validate_site(&store, &duplicate, &state);
        assert!(errors.iter().any(|e| e.contains("已被站点")));
        assert!(errors.iter().any(|e| e.contains("环境 → Caddy")));

        let admin = site("caddy-site-3", "admin", ADMIN_PORT, true);
        let errors = validate_site(&store, &admin, &state);
        assert!(errors.iter().any(|e| e.contains("2019")));
    }

    #[test]
    fn load_and_save_roundtrip() {
        let root = std::env::temp_dir().join(format!("newenv-caddy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let mut store = CaddySiteStore::empty();
        store.sites.push(site("caddy-site-1", " one ", 8081, true));
        save_sites(&root, &store).unwrap();
        let loaded = load_sites(&root).unwrap();
        assert_eq!(loaded.sites[0].name, "one");
        assert_eq!(loaded.sites[0].port, 8081);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn caddyfile_emits_php_fastcgi_for_php_sites() {
        let mut one = site("caddy-site-1", "one", 8081, true);
        one.php = CaddySitePhp {
            enabled: true,
            version: Some("8.4.28".into()),
            fastcgi_address: "127.0.0.1".into(),
            fastcgi_port: Some(9101),
            config: Default::default(),
        };
        let store = CaddySiteStore {
            schema_version: 1,
            sites: vec![one],
        };
        let text = generate_caddyfile(Path::new("unused"), &store);
        assert!(text.contains("php_fastcgi 127.0.0.1:9101"));
        assert!(text.contains("try_files {path} {path}/index.php =404"));
        assert!(text.contains("file_server"));
    }

    #[test]
    fn fastcgi_port_range_is_separate_from_nginx() {
        assert!(CADDY_FASTCGI_PORT_START > 9100);
        assert!(CADDY_FASTCGI_PORT_START <= CADDY_FASTCGI_PORT_END);
    }

    #[test]
    fn sites_referencing_version_covers_caddy_and_php() {
        let root = std::env::temp_dir().join(format!("newenv-caddy-ref-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let mut one = site("caddy-site-1", "one", 8081, true);
        one.php = CaddySitePhp {
            enabled: true,
            version: Some("8.4.28".into()),
            fastcgi_address: "127.0.0.1".into(),
            fastcgi_port: Some(9101),
            config: Default::default(),
        };
        let store = CaddySiteStore {
            schema_version: 1,
            sites: vec![one],
        };
        save_sites(&root, &store).unwrap();
        assert_eq!(sites_referencing_version(&root, "php", "8.4.28").unwrap().len(), 1);
        assert!(sites_referencing_version(&root, "php", "8.3.0").unwrap().is_empty());
        assert_eq!(sites_referencing_version(&root, "caddy", "2.11.7").unwrap().len(), 1);
        fs::remove_dir_all(&root).unwrap();
    }
}

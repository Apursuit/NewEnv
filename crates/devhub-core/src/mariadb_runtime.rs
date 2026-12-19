#[path = "postgresql_runtime.rs"]
pub mod postgresql_runtime;
use postgresql_runtime as pg;
use crate::site_runtime::{read_log_tail, spawn_managed, ManagedProcess};
use crate::state::{InstalledRuntime, State};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Default port for the DevHub-managed MariaDB instance.
pub const DEFAULT_PORT: u16 = 3306;
/// How long to wait for `mariadb-install-db.exe` to create the data dir.
const INIT_TIMEOUT: Duration = Duration::from_secs(180);
/// How long to wait for `mariadbd.exe` to accept TCP connections.
const START_TIMEOUT: Duration = Duration::from_secs(60);
/// Grace period for shutdown; preserve the server on timeout.
const STOP_TIMEOUT: Duration = Duration::from_secs(60);
const POLL_INTERVAL: Duration = Duration::from_millis(200);
const LOG_TAIL_BYTES: usize = 8 * 1024;

type MariaDbResult<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MariaDbState {
    Stopped,
    Initializing,
    Starting,
    Stopping,
    Running,
    Error,
}

impl MariaDbState {
    pub fn label(self) -> &'static str {
        match self {
            MariaDbState::Stopped => "已停止",
            MariaDbState::Initializing => "初始化中",
            MariaDbState::Starting => "启动中",
            MariaDbState::Stopping => "停止中",
            MariaDbState::Running => "运行中",
            MariaDbState::Error => "异常",
        }
    }
}

#[derive(Debug, Clone)]
pub struct MariaDbStatus {
    pub version: Option<String>,
    pub state: MariaDbState,
    pub port: u16,
    pub data_dir: PathBuf,
    pub config_path: PathBuf,
    pub initialized: bool,
    pub last_error: Option<String>,
    pub has_process: bool,
}

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

/// Snapshot the selected version for the entire operation, including worker threads.
#[derive(Clone)]
pub struct MariaDbPaths {
    mysql: bool,
    pub(crate) postgres: bool,
    root: PathBuf,
    pub(crate) version: String,
}

impl MariaDbPaths {
    pub fn new(root: &Path, state: &State) -> Self {
        Self::for_engine(root, state, false)
    }

    pub fn for_engine(root: &Path, state: &State, mysql: bool) -> Self {
        let mut paths = Self { root: root.to_owned(), version: String::new(), mysql, postgres: false };
        if let Some(entry) = paths.entry(state) {
            let v = &entry.version;
            if (3..=4).contains(&v.split('.').count())
                && v.split('.').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            {
                paths.version = v.clone();
            }
        }
        paths
    }

    pub fn is_postgres(&self) -> bool { self.postgres }

    pub fn postgres(root: &Path, state: &State) -> Self {
        let mut paths = Self { root: root.to_owned(), version: String::new(), mysql: false, postgres: true };
        if let Some(entry) = paths.entry(state) {
            let v = &entry.version;
            if v.split('.').count() == 2 && v.split('.').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
                paths.version = v.clone();
            }
        }
        paths
    }

    pub fn entry<'a>(&self, state: &'a State) -> Option<&'a InstalledRuntime> {
        let id = self.id();
        let key = state.active.get(id)?;
        state.installed.iter().find(|e| e.runtime == id && e.version == key.version && e.variant == key.variant)
    }

    fn id(&self) -> &'static str { if self.postgres { "postgresql" } else if self.mysql { "mysql" } else { "mariadb" } }
    fn server(&self) -> &'static str { if self.mysql { "mysqld.exe" } else { "mariadbd.exe" } }
    fn admin(&self) -> &'static str { if self.mysql { "mysqladmin.exe" } else { "mariadb-admin.exe" } }

    fn directory(&self, kind: &str) -> PathBuf {
        self.root.join(kind).join(self.id()).join(
            if self.version.is_empty() { "_unselected" } else { &self.version }
        )
    }

    fn check_data(&self) -> MariaDbResult<()> {
        let data = data_dir(self);
        if is_initialized(self) {
            return Ok(());
        }
        if data.try_exists().map_err(|e| e.to_string())?
            && fs::read_dir(&data).map_err(|e| e.to_string())?.next().is_some()
        {
            return Err(format!("数据目录非空但缺少系统表，请检查是否复制完整：{}", data.display()));
        }
        if !self.mysql && self.root.join("data/mariadb/mysql").is_dir() {
            let old = fs::read(self.root.join("config/mariadb/instance-version.json"))
                .ok().and_then(|bytes| serde_json::from_slice::<(String, String)>(&bytes).ok());
            if old.is_none_or(|(v, _)| v == self.version) {
                return Err(format!("检测到旧版数据。请停库后将原数据文件复制到 {}，并将原 mariadb.json 和用户密码文件复制到 {}。", data.display(), config_dir(self).display()));
            }
        }
        Ok(())
    }
}

/// Root directory of the DevHub-managed MariaDB data files.
pub fn data_dir(install_root: &MariaDbPaths) -> PathBuf {
    install_root.directory("data")
}

/// Root directory for MariaDB configuration.
pub fn config_dir(install_root: &MariaDbPaths) -> PathBuf {
    install_root.directory("config")
}

/// Generated `my.ini` path.
pub fn config_path(install_root: &MariaDbPaths) -> PathBuf {
    if install_root.postgres { return data_dir(install_root).join("postgresql.conf"); }
    config_dir(install_root).join("my.ini")
}

/// Where the generated root password is stored.
pub fn password_path(install_root: &MariaDbPaths) -> PathBuf {
    config_dir(install_root).join("root-password.txt")
}

/// Log directory for the DevHub-managed MariaDB instance.
pub fn log_dir(install_root: &MariaDbPaths) -> PathBuf {
    install_root.directory("logs")
}

pub fn error_log_path(install_root: &MariaDbPaths) -> PathBuf {
    log_dir(install_root).join("error.log")
}

pub fn console_log_path(install_root: &MariaDbPaths) -> PathBuf {
    error_log_path(install_root)
}

// ---------------------------------------------------------------------------
// Active entry helpers
// ---------------------------------------------------------------------------

pub fn active_mariadb_entry(state: &State) -> Option<&InstalledRuntime> {
    let key = state.active.get("mariadb")?;
    state.installed.iter().find(|entry| {
        entry.runtime == "mariadb" && entry.version == key.version && entry.variant == key.variant
    })
}

pub fn active_mariadb_root(state: &State) -> Option<PathBuf> {
    active_mariadb_entry(state).map(|entry| entry.path.clone())
}

// ---------------------------------------------------------------------------
// Initialization / password / config
// ---------------------------------------------------------------------------

/// Characters used for generated passwords: letters + digits, no confusing
/// glyphs (0/O, 1/l/I).
const PASSWORD_CHARSET: &[u8] =
    b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789";
const PASSWORD_LENGTH: usize = 32;

/// Fill `buf` with cryptographically secure random bytes.
#[cfg(windows)]
fn fill_random(buf: &mut [u8]) {
    // BCryptGenRandom from bcrypt.dll (Windows Vista+).
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(
            hAlgorithm: *mut core::ffi::c_void,
            pbBuffer: *mut u8,
            cbBuffer: u32,
            dwFlags: u32,
        ) -> i32;
    }
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        // Fall back to a time-seeded PRNG if the system RNG is unavailable.
        fallback_random(buf);
    }
}

#[cfg(not(windows))]
fn fill_random(buf: &mut [u8]) {
    // Read from the OS entropy source on non-Windows hosts.
    if let Ok(mut file) = fs::File::open("/dev/urandom") {
        use std::io::Read;
        if file.read_exact(buf).is_ok() {
            return;
        }
    }
    fallback_random(buf);
}

fn fallback_random(buf: &mut [u8]) {
    use std::time::{SystemTime, UNIX_EPOCH};
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        ^ COUNTER
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15);
    for byte in buf.iter_mut() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        *byte = (seed & 0xFF) as u8;
    }
}

/// Generate a strong random password (32 chars, letters + digits).
pub fn generate_password() -> String {
    let mut out = String::with_capacity(PASSWORD_LENGTH);
    let mut random = [0u8; PASSWORD_LENGTH];
    fill_random(&mut random);
    for byte in random {
        let idx = (byte as usize) % PASSWORD_CHARSET.len();
        out.push(PASSWORD_CHARSET[idx] as char);
    }
    out
}

/// Configuration for the DevHub-managed MariaDB instance, persisted at
/// `config/mariadb/mariadb.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MariaDbConfig {
    #[serde(default = "default_port_value")]
    pub port: u16,
    #[serde(default = "default_bind_address")]
    pub bind_address: String,
    #[serde(default)]
    pub root_password: String,
}

fn default_port_value() -> u16 {
    DEFAULT_PORT
}

fn default_bind_address() -> String {
    "127.0.0.1".to_string()
}

impl Default for MariaDbConfig {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            bind_address: default_bind_address(),
            root_password: String::new(),
        }
    }
}

/// Path of the structured MariaDB config (`config/mariadb/mariadb.json`).
pub fn settings_path(install_root: &MariaDbPaths) -> PathBuf {
    config_dir(install_root).join(format!("{}.json", install_root.id()))
}

/// Load `mariadb.json`. When missing or malformed, return defaults and, when
/// a legacy `root-password.txt` exists, migrate its password over.
pub fn load_settings(install_root: &MariaDbPaths) -> MariaDbResult<MariaDbConfig> {
    if install_root.postgres { return pg::settings(install_root); }
    let path = settings_path(install_root);
    let mut config: MariaDbConfig = crate::util::optional(crate::util::read_json(&path))
        .map_err(|e| format!("读取 {} 失败：{e}", path.display()))?
        .unwrap_or_default();
    if config.root_password.is_empty() {
        if let Some(legacy) = read_legacy_password(install_root) {
            config.root_password = legacy;
        }
    }
    if config.bind_address.is_empty() {
        config.bind_address = default_bind_address();
    }
    Ok(config)
}

/// Cached variant of [`load_settings`] keyed by (path, mtime, len). Used on
/// the UI render path so the page does not re-read/parse the file every frame.
pub fn load_settings_cached(install_root: &MariaDbPaths) -> MariaDbConfig {
    static CACHE: std::sync::Mutex<Option<(PathBuf, Option<std::time::SystemTime>, u64, MariaDbConfig)>> =
        std::sync::Mutex::new(None);
    let path = settings_path(install_root);
    let meta = fs::metadata(&path).ok();
    let mtime = meta.as_ref().and_then(|m| m.modified().ok());
    let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let mut guard = CACHE.lock().unwrap_or_else(|err| err.into_inner());
    if let Some((cached_path, cached_mtime, cached_len, cached)) = guard.as_ref() {
        if cached_path == &path && *cached_mtime == mtime && *cached_len == len {
            return cached.clone();
        }
    }
    let Ok(config) = load_settings(install_root) else { return MariaDbConfig::default() };
    *guard = Some((path, mtime, len, config.clone()));
    config
}

fn read_legacy_password(install_root: &MariaDbPaths) -> Option<String> {
    fs::read_to_string(password_path(install_root))
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Persist `mariadb.json`.
pub fn save_settings(install_root: &MariaDbPaths, config: &MariaDbConfig) -> MariaDbResult<()> {
    if install_root.postgres { return Err("PostgreSQL 不支持此操作".into()); }
    crate::util::write_json_atomic(&settings_path(install_root), config)
        .map_err(|err| format!("写入数据库配置失败：{err}"))
}

/// Ensure the root password exists in `mariadb.json` (generating a fresh one
/// when absent), returning the effective config.
fn ensure_root_password(install_root: &MariaDbPaths) -> MariaDbResult<MariaDbConfig> {
    let _guard = crate::util::lock(&settings_path(install_root)).map_err(|e| e.to_string())?;
    let mut config = load_settings(install_root)?;
    if config.root_password.trim().is_empty() {
        if is_initialized(install_root) {
            return Err(format!("已存在数据库，请恢复原配置文件 {}", settings_path(install_root).display()));
        }
        config.root_password = generate_password();
        save_settings(install_root, &config)?;
    }
    Ok(config)
}

/// True when the data directory contains an initialized system schema.
pub fn is_initialized(install_root: &MariaDbPaths) -> bool {
    if install_root.postgres { return data_dir(install_root).join("PG_VERSION").is_file(); }
    data_dir(install_root).join("mysql").is_dir()
}

fn render_my_ini(
    mariadb_root: &Path,
    data_dir: &Path,
    error_log: &Path,
    port: u16,
    bind_address: &str,
) -> String {
    let root = mariadb_root.to_string_lossy().replace('\\', "/");
    let data = data_dir.to_string_lossy().replace('\\', "/");
    let log = error_log.to_string_lossy().replace('\\', "/");
    format!(
        "# Generated by DevHub. Do not edit this file directly.\n\
         [mysqld]\n\
         basedir={root}\n\
         datadir={data}\n\
         port={port}\n\
         bind-address={bind_address}\n\
         character-set-server=utf8mb4\n\
         collation-server=utf8mb4_general_ci\n\
         log-error={log}\n\
         [client]\n\
         port={port}\n\
         default-character-set=utf8mb4\n"
    )
}

/// Write the generated `config/mariadb/my.ini`.
pub fn write_config(
    install_root: &MariaDbPaths,
    mariadb_root: &Path,
    config: &MariaDbConfig,
) -> MariaDbResult<()> {
    if install_root.postgres { return Err("PostgreSQL 不支持此操作".into()); }
    let path = config_path(install_root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("创建数据库配置目录失败：{err}"))?;
    }
    let mut content = render_my_ini(
        mariadb_root,
        &data_dir(install_root),
        &error_log_path(install_root),
        config.port,
        &config.bind_address,
    );
    if install_root.mysql && install_root.version.starts_with("8.") {
        content = content.replace("[mysqld]", "[mysqld]\nmysqlx=OFF");
    }
    fs::write(&path, content).map_err(|err| format!("写入数据库my.ini 失败：{err}"))
}

fn line_quote(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

// ---------------------------------------------------------------------------
// Port helpers
// ---------------------------------------------------------------------------

fn port_listening(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok()
}

/// True when the port can be bound on all interfaces (same check as Tomcat).
pub fn port_available(port: u16) -> bool {
    if port_listening(port) {
        return false;
    }
    let any = TcpListener::bind(("0.0.0.0", port)).is_ok();
    let local = TcpListener::bind(("127.0.0.1", port)).is_ok();
    any && local
}

// ---------------------------------------------------------------------------
// Runtime
// ---------------------------------------------------------------------------

#[derive(Default)]
struct MariaDbInner {
    process: Option<ManagedProcess>,
    version: Option<String>,
    state: MariaDbState,
    last_error: Option<String>,
    generation: u64,
    running_port: u16,
}

impl Default for MariaDbState {
    fn default() -> Self {
        MariaDbState::Stopped
    }
}

#[derive(Clone)]
pub struct MariaDbRuntime {
    inner: Arc<Mutex<MariaDbInner>>,
    dirty: Arc<AtomicBool>,
}

impl Default for MariaDbRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl MariaDbRuntime {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(MariaDbInner::default())),
            dirty: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn take_dirty(&self) -> bool {
        self.dirty.swap(false, Ordering::Relaxed)
    }

    pub fn has_active_process(&self) -> bool {
        let mut inner = self.lock();
        let alive = match inner.process.as_mut() {
            Some(process) => match process.poll() {
                Ok(None) => true,
                Ok(Some(status)) => {
                    inner.process = None;
                    if !status.success() {
                        inner.state = MariaDbState::Error;
                        inner.last_error = Some(format!("数据库进程意外退出（{status}）"));
                    }
                    false
                }
                Err(_) => {
                    inner.process = None;
                    false
                }
            },
            None => matches!(
                inner.state,
                MariaDbState::Stopping | MariaDbState::Initializing | MariaDbState::Starting | MariaDbState::Running
            ),
        };
        alive
    }

    pub fn status(&self, install_root: &MariaDbPaths, state: &State) -> MariaDbStatus {
        if install_root.postgres { return pg::status(self, install_root, state); }
        let active = install_root.entry(state);
        let version = active.map(|entry| entry.version.clone());
        let initialized = is_initialized(install_root);
        let mut changed = false;
        let (runtime_state, last_error, has_process) = {
            let mut inner = self.lock();
            if let Some(process) = inner.process.as_mut() {
                match process.poll() {
                    Ok(Some(status)) => {
                        let log = console_log_path(install_root);
                        let exit_note = if status.success() {
                            "数据库进程已退出".to_string()
                        } else {
                            format!("数据库进程已退出（{status}）{}", log_tail(&log))
                        };
                        inner.process = None;
                        if inner.state != MariaDbState::Error {
                            inner.state = MariaDbState::Error;
                            inner.last_error = Some(exit_note);
                        }
                        changed = true;
                    }
                    Ok(None) => {}
                    Err(err) => {
                        inner.process = None;
                        inner.state = MariaDbState::Error;
                        inner.last_error = Some(format!("检查数据库进程失败：{err}"));
                        changed = true;
                    }
                }
            }
            (
                inner.state,
                inner.last_error.clone(),
                inner.process.is_some(),
            )
        };
        if changed {
            self.mark_dirty();
        }
        let config = load_settings_cached(install_root);
        MariaDbStatus {
            version,
            state: runtime_state,
            port: config.port,
            data_dir: data_dir(install_root),
            config_path: config_path(install_root),
            initialized,
            last_error,
            has_process,
        }
    }

    /// Start the MariaDB server. If the data directory has not been
    /// initialized yet, the initialization runs in a background thread (state
    /// becomes `Initializing`), then the server is started once it completes.
    pub fn start(&self, install_root: &MariaDbPaths, state: &State) -> MariaDbResult<()> {
        if install_root.postgres { return pg::dispatch(self, install_root, state, pg::Action::Start); }
        let entry = install_root.entry(state)
            .ok_or_else(|| "请先启用数据库版本".to_string())?;
        if install_root.version != entry.version {
            return Err("数据库版本无效或已变化，请重新选择版本".into());
        }
        if install_root.mysql && !crate::mysql_runtime::supported(&entry.version) {
            return Err("不支持当前 MySQL 版本".into());
        }
        install_root.check_data()?;
        let version = entry.version.clone();
        let root = entry.path.clone();
        let bin = root.join("bin");
        let mariadbd = bin.join(install_root.server());
        if install_root.mysql && (!bin.join("mysql.exe").is_file() || !bin.join("mysqladmin.exe").is_file()) {
            return Err("MySQL 客户端文件不完整".into());
        }
        if !mariadbd.is_file() {
            return Err(format!(
                "未找到数据库服务端：{}",
                mariadbd.display()
            ));
        }
        {
            let mut inner = self.lock();
            if let Some(process) = inner.process.as_mut() {
                if matches!(process.poll(), Ok(None)) {
                    return Err("数据库已在运行".to_string());
                }
                inner.process = None;
            }
            if matches!(inner.state, MariaDbState::Initializing | MariaDbState::Starting | MariaDbState::Stopping) {
                return Err("请等待数据库操作完成".to_string());
            }
        }

        let config = ensure_root_password(install_root)?;
        if !port_available(config.port) {
            return Err(format!(
                "端口 {} 已被占用",
                config.port
            ));
        }

        if let Some(parent) = log_dir(install_root).parent() {
            fs::create_dir_all(parent).map_err(|err| format!("创建日志目录失败：{err}"))?;
        }
        fs::create_dir_all(log_dir(install_root))
            .map_err(|err| format!("创建数据库日志目录失败：{err}"))?;

        let password = config.root_password.clone();
        write_config(install_root, &root, &config)?;

        if !is_initialized(install_root) {
            // Initialize in the background so the UI never blocks.
            {
                let mut inner = self.lock();
                inner.generation = inner.generation.wrapping_add(1);
                inner.version = Some(version.clone());
                inner.state = MariaDbState::Initializing;
                inner.last_error = None;
            }
            self.mark_dirty();
            let runtime = self.clone();
            let install_root = install_root.clone();
            let state_clone = state.clone();
            let root_clone = root.clone();
            let port = config.port;
            thread::spawn(move || {
                runtime.run_initialization(&install_root, &state_clone, &root_clone, &password, port);
            });
            return Ok(());
        }

        self.spawn_server(install_root, &state, &root, &mariadbd, &version, config.port)
    }

    /// Spawn `mariadbd.exe --defaults-file=...` and start the readiness waiter.
    fn spawn_server(
        &self,
        install_root: &MariaDbPaths,
        _state: &State,
        root: &Path,
        mariadbd: &Path,
        version: &str,
        port: u16,
    ) -> MariaDbResult<()> {
        if !port_available(port) {
            return Err(format!("端口 {port} 已被占用"));
        }
        let config = config_path(install_root);
        let log = console_log_path(install_root);
        let args = vec![
            format!("--defaults-file={}", line_quote(&config)),
            "--skip-log-error".to_string(),
            "--console".to_string(),
        ];
        let mut inner = self.lock();
        inner.generation = inner.generation.wrapping_add(1);
        inner.running_port = port;
        let generation = inner.generation;
        let mut process = match spawn_managed(mariadbd, &args, root, &log, &[]) {
            Ok(process) => process,
            Err(err) => {
                inner.state = MariaDbState::Error;
                inner.version = Some(version.to_string());
                inner.last_error = Some(format!("启动数据库失败：{err}"));
                drop(inner);
                self.mark_dirty();
                return Err(err);
            }
        };
        let _ = process.poll();
        inner.process = Some(process);
        inner.version = Some(version.to_string());
        inner.state = MariaDbState::Starting;
        inner.last_error = None;
        drop(inner);
        self.mark_dirty();

        let runtime = self.clone();
        let install_root = install_root.clone();
        let server_root = root.to_owned();
        let log_path = log.clone();
        thread::spawn(move || {
            runtime.wait_started(generation, port, log_path, install_root, server_root);
        });
        Ok(())
    }

    fn run_initialization(
        &self,
        install_root: &MariaDbPaths,
        state: &State,
        root: &Path,
        password: &str,
        port: u16,
    ) {
        let bin = root.join("bin");
        let install_db = bin.join(if install_root.mysql { "mysqld.exe" } else { "mariadb-install-db.exe" });
        let data = data_dir(install_root);
        let result = (|| -> MariaDbResult<()> {
            if install_root.mysql && crate::mysql_runtime::legacy(&install_root.version) {
                return crate::mysql_runtime::prepare_legacy(install_root, root, password);
            }
            if !install_db.is_file() {
                return Err(format!(
                    "未找到数据库初始化程序：{}",
                    install_db.display()
                ));
            }
            if let Some(parent) = data.parent() {
                fs::create_dir_all(parent)
                    .map_err(|err| format!("创建数据目录失败：{err}"))?;
            }
            fs::create_dir_all(&data).map_err(|err| format!("创建数据目录失败：{err}"))?;
            let log = if install_root.mysql {
                crate::mysql_runtime::bootstrap_log(install_root)
            } else { console_log_path(install_root) };
            if let Some(parent) = log.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let log_file = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&log)
                .map_err(|err| format!("打开初始化日志失败：{err}"))?;
            let log_err = log_file
                .try_clone()
                .map_err(|err| format!("复制初始化日志句柄失败：{err}"))?;
            let mut command = Command::new(&install_db);
            command.current_dir(root);
            if install_root.mysql {
                command.args(["--no-defaults", "--initialize", "--console"])
                    .arg(format!("--basedir={}", root.display()))
                    .arg(format!("--datadir={}", data.display()));
            } else {
                command.arg(format!("--datadir={}", data.display()))
                    .arg(format!("--password={password}"));
            }
            command
                .stdin(Stdio::null())
                .stdout(Stdio::from(log_file))
                .stderr(Stdio::from(log_err));
            #[cfg(windows)]
            {
                command.creation_flags(0x0800_0000);
            }
            let mut child = command
                .spawn()
                .map_err(|err| format!("执行初始化程序失败：{err}"))?;
            let deadline = Instant::now() + INIT_TIMEOUT;
            let status = loop {
                match child.try_wait() {
                    Ok(Some(status)) => break Some(status),
                    Ok(None) => {
                        if Instant::now() >= deadline {
                            let _ = child.kill();
                            let _ = child.wait();
                            break None;
                        }
                        thread::sleep(Duration::from_millis(200));
                    }
                    Err(err) => {
                        let _ = child.kill();
                        return Err(format!("等待初始化程序失败：{err}"));
                    }
                }
            };
            let Some(status) = status else {
                return Err(format!(
                    "数据库初始化超时（{} 秒）{}",
                    INIT_TIMEOUT.as_secs(),
                    if install_root.mysql { String::new() } else { log_tail_for(&log) }
                ));
            };
            if !status.success() {
                return Err(format!(
                    "数据库初始化失败（{status}）：{}",
                    if install_root.mysql { String::new() } else { log_tail_for(&log) }
                ));
            }
            if !is_initialized(install_root) {
                return Err(format!(
                    "数据库初始化完成但未找到系统表目录{}",
                    if install_root.mysql { String::new() } else { log_tail_for(&log) }
                ));
            }
            Ok(())
        })();

        match result {
            Ok(()) => {
                // Initialization succeeded; now start the server.
                let mariadbd = root.join("bin").join(install_root.server());
                let version = {
                    let inner = self.lock();
                    inner.version.clone().unwrap_or_default()
                };
                match self.spawn_server(install_root, state, root, &mariadbd, &version, port) {
                    Ok(()) => {}
                    Err(err) => {
                        let mut inner = self.lock();
                        inner.state = MariaDbState::Error;
                        inner.last_error = Some(err);
                        drop(inner);
                        self.mark_dirty();
                    }
                }
            }
            Err(err) => {
                let mut inner = self.lock();
                inner.state = MariaDbState::Error;
                inner.last_error = Some(err);
                drop(inner);
                self.mark_dirty();
            }
        }
    }

    fn wait_started(
        &self,
        generation: u64,
        port: u16,
        log_path: PathBuf,
        install_root: MariaDbPaths,
        server_root: PathBuf,
    ) {
        let deadline = Instant::now() + START_TIMEOUT;
        loop {
            thread::sleep(POLL_INTERVAL);
            let mut changed = false;
            let mut finished = false;
            {
                let mut inner = self.lock();
                if inner.generation != generation {
                    return;
                }
                if let Some(process) = inner.process.as_mut() {
                    match process.poll() {
                        Ok(Some(status)) => {
                            inner.process = None;
                            inner.state = MariaDbState::Error;
                            inner.last_error = Some(format!(
                                "数据库启动失败（{status}）{}",
                                log_tail(&log_path)
                            ));
                            changed = true;
                            finished = true;
                        }
                        Ok(None) => {}
                        Err(err) => {
                            inner.process = None;
                            inner.state = MariaDbState::Error;
                            inner.last_error = Some(format!("检查数据库进程失败：{err}"));
                            changed = true;
                            finished = true;
                        }
                    }
                } else {
                    return;
                }
                if !finished && port_listening(port) {
                    if install_root.mysql {
                        drop(inner);
                        let ready = crate::mysql_runtime::finish_start(&install_root, &server_root, port);
                        inner = self.lock();
                        if inner.generation != generation { return; }
                        if let Err(err) = ready {
                            if let Some(mut process) = inner.process.take() {
                                let _ = process.terminate();
                            }
                            inner.state = MariaDbState::Error;
                            inner.last_error = Some(err);
                            drop(inner);
                            self.mark_dirty();
                            return;
                        }
                    }
                    inner.state = MariaDbState::Running;
                    inner.last_error = None;
                    changed = true;
                    finished = true;
                }
                if !finished && Instant::now() >= deadline {
                    if let Some(mut process) = inner.process.take() {
                        let _ = process.terminate();
                    }
                    inner.state = MariaDbState::Error;
                    inner.last_error = Some(format!(
                        "等待数据库端口 {port} 监听超时{}",
                        log_tail(&log_path)
                    ));
                    changed = true;
                    finished = true;
                }
            }
            if changed {
                self.mark_dirty();
            }
            if finished {
                return;
            }
        }
    }

    /// Non-blocking stop: returns immediately after marking the state
    /// `Stopping`; a background thread sends `mariadb-admin shutdown` and
    /// waits for the process to exit, marking `Stopped` when done.
    pub fn stop(&self, install_root: &MariaDbPaths, state: &State) -> MariaDbResult<()> {
        if install_root.postgres { return pg::dispatch(self, install_root, state, pg::Action::Stop); }
        let mut inner = self.lock();
        if matches!(inner.state, MariaDbState::Initializing | MariaDbState::Starting) {
            return Err("请等待数据库启动完成".into());
        }
        if inner.state == MariaDbState::Stopping { return Ok(()); }
        inner.generation = inner.generation.wrapping_add(1);
        let Some(mut process) = inner.process.take() else { return Ok(()); };
        let running_port = inner.running_port;
        inner.state = MariaDbState::Stopping;
        drop(inner);
        self.mark_dirty();

        let root = install_root.entry(state).map(|e| e.path.clone());
        let install_root = install_root.clone();
        let state = state.clone();
        let runtime = self.clone();
        // The admin client blocks until the server finishes shutting down, so
        // run the graceful shutdown off the UI thread.
        let handle = thread::spawn(move || {
            if let Some(root) = root {
                let admin = root.join("bin").join(install_root.admin());
                if admin.is_file() {
                    if let Some(password) = read_password(&install_root) {
                        let mut command = Command::new(&admin);
                        command
                            .env("MYSQL_PWD", &password)
                            .args([
                                "--no-defaults",
                                "--host=127.0.0.1",
                                "-u",
                                "root",
                                "--protocol=tcp",
                                "--connect-timeout=2",
                                &format!("--port={running_port}"),
                                "shutdown",
                            ])
                            .current_dir(&root)
                            .stdin(Stdio::null())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null());
                        #[cfg(windows)]
                        {
                            command.creation_flags(0x0800_0000);
                        }
                        if let Ok(mut admin) = command.spawn() {
                            let deadline = Instant::now() + STOP_TIMEOUT;
                            while let Ok(None) = admin.try_wait() {
                                if Instant::now() >= deadline {
                                    let _ = admin.kill();
                                    let _ = admin.wait();
                                    break;
                                }
                                thread::sleep(POLL_INTERVAL);
                            }
                        }
                    }
                }
            }
            let deadline = Instant::now() + STOP_TIMEOUT;
            let mut exited = false;
            while Instant::now() < deadline {
                match process.poll() {
                    Ok(Some(_)) => {
                        exited = true;
                        break;
                    }
                    Ok(None) => thread::sleep(Duration::from_millis(120)),
                    Err(_) => break,
                }
            }
            let mut inner = runtime.lock();
            if exited {
                inner.process = None;
                inner.state = MariaDbState::Stopped;
                inner.last_error = None;
            } else {
                inner.process = Some(process);
                inner.state = MariaDbState::Running;
                inner.last_error = Some("停止未完成，请稍后重试".into());
            }
            drop(inner);
            runtime.mark_dirty();
            let _ = state;
        });
        // Do not join: the caller must not block. Keep the handle dropable.
        drop(handle);
        Ok(())
    }

    pub fn restart(&self, install_root: &MariaDbPaths, state: &State) -> MariaDbResult<()> {
        if install_root.postgres { return pg::dispatch(self, install_root, state, pg::Action::Restart); }
        let status = self.status(install_root, state);
        if !status.has_process && status.state != MariaDbState::Running {
            return Err("数据库未运行".to_string());
        }
        self.stop(install_root, state)?;
        // Wait for the background stop to finish, then start again.
        let install_root = install_root.clone();
        let state = state.clone();
        let runtime = self.clone();
        thread::spawn(move || {
            let deadline = Instant::now() + STOP_TIMEOUT * 2 + Duration::from_secs(8);
            loop {
                {
                    let inner = runtime.lock();
                    if inner.state == MariaDbState::Stopped {
                        break;
                    }
                }
                if runtime.lock().last_error.is_some() || Instant::now() >= deadline {
                    return;
                }
                thread::sleep(Duration::from_millis(150));
            }
            if let Err(err) = runtime.start(&install_root, &state) {
                let mut inner = runtime.lock();
                inner.state = MariaDbState::Error;
                inner.last_error = Some(err);
                drop(inner);
                runtime.mark_dirty();
            }
        });
        Ok(())
    }

    pub fn stop_for_exit(&self, paths: &MariaDbPaths, state: &State) -> MariaDbResult<()> {
        self.stop(paths, state)?;
        let deadline = Instant::now() + STOP_TIMEOUT * 2 + Duration::from_secs(5);
        loop {
            let inner = self.lock();
            if inner.process.is_none() && inner.state != MariaDbState::Stopping {
                return Ok(());
            }
            if inner.state != MariaDbState::Stopping || Instant::now() >= deadline {
                return Err("数据库尚未停止，已取消退出".into());
            }
            drop(inner);
            thread::sleep(POLL_INTERVAL);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, MariaDbInner> {
        self.inner.lock().unwrap_or_else(|err| err.into_inner())
    }

    fn mark_dirty(&self) {
        self.dirty.store(true, Ordering::Relaxed);
    }
}

fn read_password(install_root: &MariaDbPaths) -> Option<String> {
    let password = load_settings(install_root).ok()?.root_password;
    if password.trim().is_empty() {
        None
    } else {
        Some(password)
    }
}

/// A MariaDB user entry shown in the UI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MariaDbUser {
    pub user: String,
    pub host: String,
    #[serde(default)]
    pub password: String,
}

/// A database name shown in the UI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MariaDbDatabase {
    pub name: String,
}

// ---------------------------------------------------------------------------
// SQL execution via the bundled `mariadb.exe` client
// ---------------------------------------------------------------------------

/// Host to use when connecting from a local client. `0.0.0.0` is a bind-only
/// address and cannot be connected to, so use loopback in that case.
fn client_host(bind_address: &str) -> String {
    if bind_address.trim() == "0.0.0.0" {
        "127.0.0.1".to_string()
    } else {
        bind_address.to_string()
    }
}

fn sql_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\'', "\\'")
}

/// Execute a SQL statement against the running DevHub-managed instance using
/// the bundled CLI client. Returns stdout on success.
pub fn run_sql(
    install_root: &MariaDbPaths,
    state: &State,
    sql: &str,
) -> MariaDbResult<String> {
    if install_root.postgres { return Err("PostgreSQL 不支持此操作".into()); }
    let entry = install_root.entry(state)
        .ok_or_else(|| "请先启用数据库版本".to_string())?;
    if install_root.mysql {
        let config = load_settings(install_root)?;
        return crate::mysql_runtime::query(install_root, &entry.path, config.port, &config.root_password, sql);
    }
    let client = entry.path.join("bin").join("mariadb.exe");
    if !client.is_file() {
        return Err(format!("未找到 MariaDB 客户端：{}", client.display()));
    }
    let config = load_settings(install_root)?;
    let host = client_host(&config.bind_address);
    let mut command = Command::new(&client);
    command
        .args([
            "--protocol=tcp",
            "--default-character-set=utf8mb4",
            "--skip-column-names",
            "--batch",
            "-h",
            &host,
            "-P",
            &config.port.to_string(),
            "-u",
            "root",
            &format!("--password={}", config.root_password),
            "-e",
            sql,
        ])
        .current_dir(&entry.path)
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        command.creation_flags(0x0800_0000);
    }
    let output = command
        .output()
        .map_err(|err| format!("执行 MariaDB 客户端失败：{err}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = if stderr.trim().is_empty() {
            stdout.trim().to_string()
        } else {
            stderr.trim().to_string()
        };
        Err(detail)
    }
}

/// Run the bundled client under a given root password and return stdout.
fn run_client_query(
    entry_path: &Path,
    host: &str,
    port: u16,
    password: &str,
    sql: &str,
) -> MariaDbResult<String> {
    let client = entry_path.join("bin").join("mariadb.exe");
    if !client.is_file() {
        return Err(format!("未找到 MariaDB 客户端：{}", client.display()));
    }
    let mut command = Command::new(&client);
    command
        .args([
            "--protocol=tcp",
            "--default-character-set=utf8mb4",
            "-h",
            host,
            "-P",
            &port.to_string(),
            "-u",
            "root",
            "-N",
            "-B",
            &format!("--password={password}"),
            "-e",
            sql,
        ])
        .current_dir(entry_path)
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        command.creation_flags(0x0800_0000);
    }
    let output = command
        .output()
        .map_err(|err| format!("执行 MariaDB 客户端失败：{err}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

fn parse_root_hosts(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

/// Fix the error output for ALTER USER when the "old password" check is
/// enabled (`--password=<new>` used with a stale value). Updates every
/// `root@<host>` account (localhost / 127.0.0.1 / ::1 / machine hostname are
/// separate accounts created by mariadb-install-db).
fn ensure_root_password_updated(
    install_root: &MariaDbPaths,
    state: &State,
    old_password: &str,
    new_password: &str,
) -> MariaDbResult<()> {
    let entry = install_root.entry(state)
        .ok_or_else(|| "请先启用数据库版本".to_string())?;
    if install_root.mysql {
        let sql = password_statement(install_root, "'root'@'localhost'", new_password);
        return run_sql(install_root, state, &sql).map(|_| ());
    }
    let library = entry.path.join("bin").join("mariadb.exe");
    if !library.is_file() {
        return Err(format!("未找到 MariaDB 客户端：{}", library.display()));
    }
    let config = load_settings(install_root)?;
    let host = client_host(&config.bind_address);
    let mut last_error = String::new();
    for attempt in [old_password, new_password] {
        if attempt.is_empty() {
            continue;
        }
        // Discover every root@<host> account so all of them stay in sync.
        let hosts_sql = "SELECT host FROM mysql.user WHERE user='root';";
        let mut hosts = match run_client_query(
            &entry.path,
            &host,
            config.port,
            attempt,
            hosts_sql,
        ) {
            Ok(stdout) => parse_root_hosts(&stdout),
            Err(err) => {
                last_error = err;
                continue;
            }
        };
        if hosts.is_empty() {
            hosts.push("localhost".to_string());
        }
        let mut sql = String::new();
        for root_host in &hosts {
            sql.push_str(&format!(
                "ALTER USER 'root'@'{}' IDENTIFIED BY '{}'; ",
                sql_escape(root_host),
                sql_escape(new_password)
            ));
        }
        sql.push_str("FLUSH PRIVILEGES;");
        match run_client_query(&entry.path, &host, config.port, attempt, &sql) {
            Ok(_) => return Ok(()),
            Err(err) => last_error = err,
        }
    }
    Err(last_error)
}

// ---------------------------------------------------------------------------
// Config mutations (persist to mariadb.json + regenerate my.ini)
// ---------------------------------------------------------------------------

/// Update the DevHub-managed MariaDB port/bind address in `mariadb.json` and
/// regenerate `my.ini`. Caller must restart the server if it is running.
pub fn set_settings(
    install_root: &MariaDbPaths,
    mariadb_root: &Path,
    port: u16,
    bind_address: &str,
) -> MariaDbResult<MariaDbConfig> {
    let _guard = crate::util::lock(&settings_path(install_root)).map_err(|e| e.to_string())?;
    if port == 0 {
        return Err("端口必须在 1–65535 之间".to_string());
    }
    let bind = bind_address.trim();
    if bind != "127.0.0.1" && bind != "0.0.0.0" {
        return Err("监听地址只能是 127.0.0.1 或 0.0.0.0".to_string());
    }
    if install_root.postgres { return pg::configure(install_root, port, bind); }
    let config = ensure_root_password(install_root)?;
    if port != config.port && !port_available(port) {
        return Err(format!(
            "端口 {port} 已被占用"
        ));
    }
    let new_config = MariaDbConfig {
        port,
        bind_address: bind.to_string(),
        root_password: config.root_password.clone(),
    };
    // Keep the old my.ini so we can roll back if writing the json fails.
    let ini_path = config_path(install_root);
    let previous_ini = fs::read(&ini_path).ok();
    write_config(install_root, mariadb_root, &new_config)?;
    if let Err(err) = save_settings(install_root, &new_config) {
        // Roll back my.ini to keep it consistent with mariadb.json.
        match previous_ini {
            Some(bytes) => {
                let _ = fs::write(&ini_path, bytes);
            }
            None => {
                let _ = fs::remove_file(&ini_path);
            }
        }
        return Err(format!("保存数据库配置失败：{err}"));
    }
    Ok(new_config)
}

/// Change the root password: run ALTER USER against the running instance and
/// persist the new value. Returns the new config.
pub fn change_root_password(
    install_root: &MariaDbPaths,
    state: &State,
    new_password: &str,
) -> MariaDbResult<MariaDbConfig> {
    if install_root.postgres { return pg::change_admin(install_root, state, new_password); }
    let _guard = crate::util::lock(&settings_path(install_root)).map_err(|e| e.to_string())?;
    let new_password = new_password.trim();
    if new_password.len() < 8 {
        return Err("密码至少 8 位".to_string());
    }
    let old = load_settings(install_root)?.root_password;
    ensure_root_password_updated(install_root, state, &old, new_password)?;
    let mut config = load_settings(install_root)?;
    config.root_password = new_password.to_string();
    if let Err(err) = save_settings(install_root, &config) {
        return Err(format!(
            "数据库 root 密码已改为新值，但保存配置失败（{err}）；\
             请手动把新密码写入配置文件，或重启 DevHub 后重新修改"
        ));
    }
    Ok(config)
}

/// Apply a new root password: try ALTER USER with the stored password first;
/// if that fails (stored password out of sync), fall back to the forced
/// `--skip-grant-tables` reset.
pub fn change_or_reset_root_password(
    install_root: &MariaDbPaths,
    state: &State,
    runtime: &MariaDbRuntime,
    new_password: &str,
) -> MariaDbResult<MariaDbConfig> {
    let _ = runtime;
    change_root_password(install_root, state, new_password)
}

/// Force-reset the root password when the stored password no longer matches
/// the database (e.g. the config was generated before the password was set).
/// Stops the managed instance, starts a temporary `--skip-grant-tables`
/// instance, sets the password, then stops the temporary instance.
pub fn reset_root_password(
    install_root: &MariaDbPaths,
    state: &State,
    runtime: &MariaDbRuntime,
    new_password: &str,
) -> MariaDbResult<MariaDbConfig> {
    if install_root.postgres { return Err("PostgreSQL 不支持此操作".into()); }
    let _guard = crate::util::lock(&settings_path(install_root)).map_err(|e| e.to_string())?;
    let new_password = new_password.trim();
    if new_password.len() < 8 {
        return Err("密码至少 8 位".to_string());
    }
    if install_root.mysql { return Err("MySQL 不支持强制重置".into()); }
    let entry = install_root.entry(state)
        .ok_or_else(|| "请先启用数据库版本".to_string())?;
    let root = entry.path.clone();
    let mariadbd = root.join("bin").join(install_root.server());
    if !mariadbd.is_file() {
        return Err(format!("未找到数据库服务端：{}", mariadbd.display()));
    }
    let config = load_settings(install_root)?;
    let port = config.port;
    let host = client_host(&config.bind_address);

    // 1. Stop the managed instance (if any) and wait for it to go down. The
    // stored password may be wrong, so go through the runtime which falls
    // back to terminating the process when the admin shutdown fails.
    if port_listening(port) || runtime.status(install_root, state).has_process {
        runtime.stop(install_root, state)?;
        let deadline = Instant::now() + STOP_TIMEOUT + Duration::from_secs(4);
        loop {
            let current = runtime.status(install_root, state);
            if matches!(current.state, MariaDbState::Stopped | MariaDbState::Error)
                && !current.has_process
            {
                break;
            }
            if Instant::now() >= deadline {
                break;
            }
            thread::sleep(Duration::from_millis(150));
        }
    }
    if port_listening(port) || !port_available(port) {
        return Err(format!(
            "无法停止正在监听端口 {port} 的 MariaDB 进程，请先手动停止后再重置密码"
        ));
    }

    // 2. Start a temporary server with --skip-grant-tables.
    let log = console_log_path(install_root);
    let args = vec![
        format!("--defaults-file={}", line_quote(&config_path(install_root))),
        "--skip-log-error".to_string(),
        "--console".to_string(),
        "--skip-grant-tables".to_string(),
    ];
    let mut process = spawn_managed(&mariadbd, &args, &root, &log, &[])?;
    let deadline = Instant::now() + START_TIMEOUT;
    while Instant::now() < deadline {
        match process.poll() {
            Ok(Some(code)) => {
                return Err(format!(
                    "临时 MariaDB 启动失败（{code}）{}",
                    log_tail(&log)
                ));
            }
            Ok(None) => {}
            Err(err) => return Err(format!("检查临时 MariaDB 进程失败：{err}")),
        }
        if port_listening(port) {
            break;
        }
        thread::sleep(POLL_INTERVAL);
    }
    if !port_listening(port) {
        let _ = process.terminate();
        if port_listening(port) {
            let _ = wait_port_free(port, Duration::from_secs(2));
        }
        return Err(format!(
            "等待临时 MariaDB 监听端口 {port} 超时{}",
            log_tail(&log)
        ));
    }

    // 3. Set the password without authentication (skip-grant-tables).
    let client = root.join("bin").join("mariadb.exe");
    // Update every root@<host> account so all aliases stay in sync.
    let hosts_sql = "SELECT host FROM mysql.user WHERE user='root';";
    let mut hosts = {
        let mut query_command = Command::new(&client);
        query_command
            .args([
                "--protocol=tcp",
                "--default-character-set=utf8mb4",
                "-h",
                &host,
                "-P",
                &port.to_string(),
                "-u",
                "root",
                "-N",
                "-B",
                "-e",
                hosts_sql,
            ])
            .current_dir(&root)
            .stdin(Stdio::null());
        #[cfg(windows)]
        {
            query_command.creation_flags(0x0800_0000);
        }
        query_command
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| parse_root_hosts(&String::from_utf8_lossy(&output.stdout)))
            .unwrap_or_default()
    };
    if hosts.is_empty() {
        hosts.push("localhost".to_string());
    }
    let mut sql = String::from("FLUSH PRIVILEGES; ");
    for root_host in &hosts {
        sql.push_str(&format!(
            "ALTER USER 'root'@'{}' IDENTIFIED BY '{}'; ",
            sql_escape(root_host),
            sql_escape(new_password)
        ));
    }
    sql.push_str("FLUSH PRIVILEGES;");
    let mut command = Command::new(&client);
    command
        .args([
            "--protocol=tcp",
            "--default-character-set=utf8mb4",
            "-h",
            &host,
            "-P",
            &port.to_string(),
            "-u",
            "root",
            "-e",
            &sql,
        ])
        .current_dir(&root)
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        command.creation_flags(0x0800_0000);
    }
    let output = command
        .output()
        .map_err(|err| format!("执行 MariaDB 客户端失败：{err}"))?;

    // 4. Stop the temporary server.
    let admin = root.join("bin").join(install_root.admin());
    if admin.is_file() {
        let mut command = Command::new(&admin);
        command
            .args([
                "-u",
                "root",
                &format!("--password={new_password}"),
                "--protocol=tcp",
                "--connect-timeout=2",
                "--port",
                &port.to_string(),
                "shutdown",
            ])
            .current_dir(&root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            command.creation_flags(0x0800_0000);
        }
        let _ = command.output();
    }
    let mut stopped = wait_port_free(port, Duration::from_secs(5));
    if !stopped {
        // Graceful shutdown failed: kill the temporary process and wait.
        let _ = process.terminate();
        stopped = wait_port_free(port, Duration::from_secs(5));
    }
    if !stopped {
        return Err(format!(
            "临时 MariaDB 实例未能停止，端口 {port} 仍被占用；请手动结束监听该端口的进程后重试"
        ));
    }

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = if stderr.trim().is_empty() {
            stdout.trim().to_string()
        } else {
            stderr.trim().to_string()
        };
        return Err(format!("重置 root 密码失败：{detail}"));
    }

    // 5. Persist the new password.
    let mut config = load_settings(install_root)?;
    config.root_password = new_password.to_string();
    if let Err(err) = save_settings(install_root, &config) {
        return Err(format!(
            "数据库 root 密码已重置，但保存配置失败（{err}）"
        ));
    }
    Ok(config)
}

fn wait_port_free(port: u16, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if !port_listening(port) {
            return true;
        }
        thread::sleep(Duration::from_millis(150));
    }
    !port_listening(port)
}

/// Regenerate a random root password (and persist it). Does not run SQL – the
/// caller should use `change_root_password` when the server is running.
pub fn generate_and_store_root_password(install_root: &MariaDbPaths) -> MariaDbResult<String> {
    if install_root.postgres { return Err("PostgreSQL 不支持此操作".into()); }
    let _guard = crate::util::lock(&settings_path(install_root)).map_err(|e| e.to_string())?;
    let password = generate_password();
    let mut config = load_settings(install_root)?;
    config.root_password = password.clone();
    save_settings(install_root, &config)?;
    Ok(password)
}

// ---------------------------------------------------------------------------
// Users / databases (read queries + create user)
// ---------------------------------------------------------------------------

/// Stored passwords for users created through DevHub, keyed by `user@host`.
/// MariaDB itself only keeps password hashes, so we remember the plaintext
/// (only for display in the user list).
fn user_password_store_path(install_root: &MariaDbPaths) -> PathBuf {
    config_dir(install_root).join("user-passwords.json")
}

fn load_user_passwords(install_root: &MariaDbPaths) -> MariaDbResult<std::collections::BTreeMap<String, String>> {
    let path = user_password_store_path(install_root);
    Ok(crate::util::optional(crate::util::read_json(&path))
        .map_err(|e| format!("读取 {} 失败：{e}", path.display()))?
        .unwrap_or_default())
}

fn save_user_passwords(
    install_root: &MariaDbPaths,
    store: &std::collections::BTreeMap<String, String>,
) -> MariaDbResult<()> {
    crate::util::write_json_atomic(&user_password_store_path(install_root), store)
        .map_err(|err| format!("写入用户密码失败：{err}"))
}

fn remember_user_password(
    install_root: &MariaDbPaths,
    user: &str,
    host: &str,
    password: &str,
) -> MariaDbResult<()> {
    let mut store = load_user_passwords(install_root)?;
    store.insert(format!("{user}@{host}"), password.to_string());
    save_user_passwords(install_root, &store)
}

fn forget_user_password(install_root: &MariaDbPaths, user: &str, host: &str) -> MariaDbResult<()> {
    let mut store = load_user_passwords(install_root)?;
    if store.remove(&format!("{user}@{host}")).is_some() {
        save_user_passwords(install_root, &store)?;
    }
    Ok(())
}

/// List users (including root). Returns an empty list when the server is not
/// running. Passwords are filled from DevHub's own store; root's password
/// comes from `mariadb.json`.
pub fn list_users(install_root: &MariaDbPaths, state: &State) -> MariaDbResult<Vec<MariaDbUser>> {
    if install_root.postgres { return pg::users(install_root, state); }
    let output = run_sql(
        install_root,
        state,
        if install_root.mysql && crate::mysql_runtime::legacy(&install_root.version) {
            "SELECT user, host FROM mysql.user WHERE user <> '';"
        } else if install_root.mysql {
            "SELECT user, host FROM mysql.user WHERE user NOT IN ('mysql.sys','mysql.session','mysql.infoschema') AND account_locked='N';"
        } else {
            // MariaDB 10.6 can expose is_role with a different collation
            // from the Windows client. Compare the flag outside SQL.
            "SELECT user, host, is_role FROM mysql.user;"
        },
    )?;
    let stored = load_user_passwords(install_root)?;
    let root_password = load_settings(install_root)?.root_password;
    let mut users = Vec::new();
    for line in output.lines() {
        let mut parts = line.split('\t');
        let Some(user) = parts.next() else { continue };
        let host = parts.next().unwrap_or("");
        let user = user.trim();
        let host = host.trim();
        if !install_root.mysql && (user == "mariadb.sys" || parts.next() != Some("N")) {
            continue;
        }
        if user.is_empty() {
            continue;
        }
        let password = if user == "root" {
            root_password.clone()
        } else {
            stored
                .get(&format!("{user}@{host}"))
                .cloned()
                .unwrap_or_default()
        };
        users.push(MariaDbUser {
            user: user.to_string(),
            host: host.to_string(),
            password,
        });
    }
    Ok(users)
}

/// Create a MariaDB user (no database grants; bind databases separately).
pub fn create_user(
    install_root: &MariaDbPaths,
    state: &State,
    user: &str,
    host: &str,
    password: &str,
) -> MariaDbResult<()> {
    if install_root.postgres { return pg::role(install_root, state, user, pg::Role::Create(password)); }
    let _guard = crate::util::lock(&user_password_store_path(install_root)).map_err(|e| e.to_string())?;
    load_user_passwords(install_root)?;
    let user = user.trim();
    let host = host.trim();
    if user.is_empty() {
        return Err("用户名不能为空".to_string());
    }
    if host.is_empty() {
        return Err("主机不能为空".to_string());
    }
    if install_root.mysql && crate::mysql_runtime::legacy(&install_root.version) && user.chars().count() > 16 {
        return Err("此版本用户名最长 16 个字符".into());
    }
    if user == "root" {
        return Err("root 是内置用户，不能新建".to_string());
    }
    if password.len() < 8 {
        return Err("密码至少 8 位".to_string());
    }
    let user_ident = format!("'{}'@'{}'", sql_escape(user), sql_escape(host));
    let quoted_password = sql_escape(password);
    let sql = format!(
        "CREATE USER {user_ident} IDENTIFIED BY '{quoted_password}'; FLUSH PRIVILEGES;"
    );
    run_sql(install_root, state, &sql)?;
    remember_user_password(install_root, user, host, password)?;
    Ok(())
}

fn password_statement(paths: &MariaDbPaths, identity: &str, password: &str) -> String {
    let password = sql_escape(password);
    if paths.mysql && crate::mysql_runtime::legacy(&paths.version) {
        format!("SET PASSWORD FOR {identity} = PASSWORD('{password}');")
    } else {
        format!("ALTER USER {identity} IDENTIFIED BY '{password}';")
    }
}

/// Change a (non-root) user's password.
pub fn change_user_password(
    install_root: &MariaDbPaths,
    state: &State,
    user: &str,
    host: &str,
    password: &str,
) -> MariaDbResult<()> {
    if install_root.postgres { return pg::role(install_root, state, user, pg::Role::Change(password)); }
    let _guard = crate::util::lock(&user_password_store_path(install_root)).map_err(|e| e.to_string())?;
    load_user_passwords(install_root)?;
    let user = user.trim();
    let host = host.trim();
    if user.is_empty() || host.is_empty() {
        return Err("用户名和主机不能为空".to_string());
    }
    if password.len() < 8 {
        return Err("密码至少 8 位".to_string());
    }
    let user_ident = format!("'{}'@'{}'", sql_escape(user), sql_escape(host));
    let sql = password_statement(install_root, &user_ident, password);
    run_sql(install_root, state, &sql)?;
    remember_user_password(install_root, user, host, password)?;
    Ok(())
}

/// Drop a user. Built-in `root` (and `mariadb.sys`) cannot be deleted.
pub fn drop_user(install_root: &MariaDbPaths, state: &State, user: &str, host: &str) -> MariaDbResult<()> {
    if install_root.postgres { return pg::role(install_root, state, user, pg::Role::Drop); }
    let _guard = crate::util::lock(&user_password_store_path(install_root)).map_err(|e| e.to_string())?;
    load_user_passwords(install_root)?;
    let user = user.trim();
    let host = host.trim();
    if user.is_empty() || host.is_empty() {
        return Err("用户名和主机不能为空".to_string());
    }
    if user == "root" {
        return Err("root 是内置用户，不允许删除".to_string());
    }
    if user == "mariadb.sys" {
        return Err("mariadb.sys 是系统用户，不允许删除".to_string());
    }
    let user_ident = format!("'{}'@'{}'", sql_escape(user), sql_escape(host));
    let sql = format!("DROP USER {user_ident}; FLUSH PRIVILEGES;");
    run_sql(install_root, state, &sql)?;
    forget_user_password(install_root, user, host)?;
    Ok(())
}

/// Bind a user to a database: grant ALL PRIVILEGES on `db`.* to `'user'@'host'`.
pub fn bind_user_to_database(
    install_root: &MariaDbPaths,
    state: &State,
    database: &str,
    user: &str,
    host: &str,
) -> MariaDbResult<()> {
    if install_root.postgres { return Err("PostgreSQL 不支持此操作".into()); }
    let database = validate_database_name(database)?;
    let user = user.trim();
    let host = host.trim();
    if user.is_empty() || host.is_empty() {
        return Err("用户名和主机不能为空".to_string());
    }
    let user_ident = format!("'{}'@'{}'", sql_escape(user), sql_escape(host));
    let sql = format!(
        "GRANT ALL PRIVILEGES ON `{database}`.* TO {user_ident}; FLUSH PRIVILEGES;"
    );
    run_sql(install_root, state, &sql).map(|_| ())
}

/// List databases. Returns an empty list when the server is not running.
pub fn list_databases(install_root: &MariaDbPaths, state: &State) -> MariaDbResult<Vec<String>> {
    if install_root.postgres { return Ok(pg::databases(install_root, state)?.into_keys().collect()); }
    let output = run_sql(install_root, state, "SHOW DATABASES;")?;
    let mut databases = Vec::new();
    for line in output.lines() {
        let name = line.trim();
        if name.is_empty() {
            continue;
        }
        databases.push(name.to_string());
    }
    Ok(databases)
}

/// Built-in MariaDB databases that must not be dropped from the UI.
pub fn is_system_database(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "mysql" | "information_schema" | "performance_schema" | "sys" | "test"
    )
}

fn validate_database_name(name: &str) -> MariaDbResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("数据库名不能为空".to_string());
    }
    if name.len() > 64 {
        return Err("数据库名最长 64 个字符".to_string());
    }
    if name.contains('`') || name.contains('\'') || name.contains('\\') || name.contains('\0') {
        return Err("数据库名不能包含 ` ' \\ 等字符".to_string());
    }
    Ok(name.to_string())
}

/// Create a database.
pub fn create_database(install_root: &MariaDbPaths, state: &State, name: &str) -> MariaDbResult<()> {
    if install_root.postgres { return pg::create_database(install_root, state, name, "postgres"); }
    let name = validate_database_name(name)?;
    let sql = format!(
        "CREATE DATABASE `{name}` CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci;"
    );
    run_sql(install_root, state, &sql).map(|_| ())
}

/// Drop a database. Built-in databases are refused.
pub fn drop_database(install_root: &MariaDbPaths, state: &State, name: &str) -> MariaDbResult<()> {
    if install_root.postgres { return pg::drop_database(install_root, state, name); }
    let name = name.trim();
    if name.is_empty() {
        return Err("数据库名不能为空".to_string());
    }
    if is_system_database(name) {
        return Err(format!("{name} 是自带数据库，不允许删除"));
    }
    let name = validate_database_name(name)?;
    let sql = format!("DROP DATABASE `{name}`;");
    run_sql(install_root, state, &sql).map(|_| ())
}

fn log_tail(path: &Path) -> String {
    let tail = read_log_tail(path, LOG_TAIL_BYTES);
    if tail.is_empty() {
        String::new()
    } else {
        format!("\n日志尾部（{}）：\n{tail}", path.display())
    }
}

fn log_tail_for(path: &Path) -> String {
    let tail = read_log_tail(path, LOG_TAIL_BYTES);
    if tail.is_empty() {
        String::new()
    } else {
        format!("\n{}", tail)
    }
}

// ---------------------------------------------------------------------------
// Helpers used outside the runtime
// ---------------------------------------------------------------------------

/// Read the stored root password (for display / external tooling).
pub fn stored_root_password(install_root: &MariaDbPaths) -> Option<String> {
    read_password(install_root)
}

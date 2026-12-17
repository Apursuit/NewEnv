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
/// Grace period for the admin shutdown before falling back to a kill.
const STOP_TIMEOUT: Duration = Duration::from_secs(8);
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

/// Root directory of the DevHub-managed MariaDB data files.
pub fn data_dir(install_root: &Path) -> PathBuf {
    install_root.join("data").join("mariadb")
}

/// Root directory for MariaDB configuration.
pub fn config_dir(install_root: &Path) -> PathBuf {
    install_root.join("config").join("mariadb")
}

/// Generated `my.ini` path.
pub fn config_path(install_root: &Path) -> PathBuf {
    config_dir(install_root).join("my.ini")
}

/// Where the generated root password is stored.
pub fn password_path(install_root: &Path) -> PathBuf {
    config_dir(install_root).join("root-password.txt")
}

/// Log directory for the DevHub-managed MariaDB instance.
pub fn log_dir(install_root: &Path) -> PathBuf {
    install_root.join("logs").join("mariadb")
}

pub fn error_log_path(install_root: &Path) -> PathBuf {
    log_dir(install_root).join("error.log")
}

pub fn console_log_path(install_root: &Path) -> PathBuf {
    log_dir(install_root).join("devhub-console.log")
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
pub fn settings_path(install_root: &Path) -> PathBuf {
    config_dir(install_root).join("mariadb.json")
}

/// Load `mariadb.json`. When missing or malformed, return defaults and, when
/// a legacy `root-password.txt` exists, migrate its password over.
pub fn load_settings(install_root: &Path) -> MariaDbConfig {
    let path = settings_path(install_root);
    if let Ok(text) = fs::read_to_string(&path) {
        if let Ok(mut config) = serde_json::from_str::<MariaDbConfig>(&text) {
            if config.root_password.is_empty() {
                if let Some(legacy) = read_legacy_password(install_root) {
                    config.root_password = legacy;
                }
            }
            if config.bind_address.is_empty() {
                config.bind_address = default_bind_address();
            }
            return config;
        }
    }
    let mut config = MariaDbConfig::default();
    if let Some(legacy) = read_legacy_password(install_root) {
        config.root_password = legacy;
    }
    config
}

/// Cached variant of [`load_settings`] keyed by (path, mtime, len). Used on
/// the UI render path so the page does not re-read/parse the file every frame.
pub fn load_settings_cached(install_root: &Path) -> MariaDbConfig {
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
    let config = load_settings(install_root);
    *guard = Some((path, mtime, len, config.clone()));
    config
}

fn read_legacy_password(install_root: &Path) -> Option<String> {
    fs::read_to_string(password_path(install_root))
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Persist `mariadb.json`.
pub fn save_settings(install_root: &Path, config: &MariaDbConfig) -> MariaDbResult<()> {
    if let Some(parent) = settings_path(install_root).parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("创建 MariaDB 配置目录失败：{err}"))?;
    }
    let text = serde_json::to_string_pretty(config)
        .map_err(|err| format!("序列化 MariaDB 配置失败：{err}"))?;
    fs::write(settings_path(install_root), text)
        .map_err(|err| format!("写入 MariaDB 配置失败：{err}"))
}

/// Ensure the root password exists in `mariadb.json` (generating a fresh one
/// when absent), returning the effective config.
fn ensure_root_password(install_root: &Path) -> MariaDbResult<MariaDbConfig> {
    let mut config = load_settings(install_root);
    if config.root_password.trim().is_empty() {
        config.root_password = generate_password();
        save_settings(install_root, &config)?;
    }
    Ok(config)
}

/// True when the data directory contains an initialized system schema.
pub fn is_initialized(install_root: &Path) -> bool {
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
    install_root: &Path,
    mariadb_root: &Path,
    config: &MariaDbConfig,
) -> MariaDbResult<()> {
    let path = config_path(install_root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("创建 MariaDB 配置目录失败：{err}"))?;
    }
    let content = render_my_ini(
        mariadb_root,
        &data_dir(install_root),
        &error_log_path(install_root),
        config.port,
        &config.bind_address,
    );
    fs::write(&path, content).map_err(|err| format!("写入 MariaDB my.ini 失败：{err}"))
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
                        inner.last_error = Some(format!("MariaDB 进程意外退出（{status}）"));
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
                MariaDbState::Initializing | MariaDbState::Starting
            ),
        };
        alive
    }

    pub fn status(&self, install_root: &Path, state: &State) -> MariaDbStatus {
        let active = active_mariadb_entry(state);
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
                            "MariaDB 进程已退出".to_string()
                        } else {
                            format!("MariaDB 进程已退出（{status}）{}", log_tail(&log))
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
                        inner.last_error = Some(format!("检查 MariaDB 进程失败：{err}"));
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
    pub fn start(&self, install_root: &Path, state: &State) -> MariaDbResult<()> {
        let entry = active_mariadb_entry(state)
            .ok_or_else(|| "请先在「环境 → MariaDB」启用一个 MariaDB 版本".to_string())?;
        let version = entry.version.clone();
        let root = entry.path.clone();
        let bin = root.join("bin");
        let mariadbd = bin.join("mariadbd.exe");
        if !mariadbd.is_file() {
            return Err(format!(
                "未找到 MariaDB 服务端：{}",
                mariadbd.display()
            ));
        }
        {
            let mut inner = self.lock();
            if let Some(process) = inner.process.as_mut() {
                if matches!(process.poll(), Ok(None)) {
                    return Err("MariaDB 已在运行".to_string());
                }
                inner.process = None;
            }
            if matches!(inner.state, MariaDbState::Initializing | MariaDbState::Starting) {
                return Err("MariaDB 正在初始化或启动中".to_string());
            }
        }

        let config = ensure_root_password(install_root)?;
        if !port_available(config.port) {
            return Err(format!(
                "端口 {} 已被占用，请关闭占用端口的程序后再启动 MariaDB",
                config.port
            ));
        }

        if let Some(parent) = log_dir(install_root).parent() {
            fs::create_dir_all(parent).map_err(|err| format!("创建日志目录失败：{err}"))?;
        }
        fs::create_dir_all(log_dir(install_root))
            .map_err(|err| format!("创建 MariaDB 日志目录失败：{err}"))?;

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
            let install_root = install_root.to_path_buf();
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
        install_root: &Path,
        _state: &State,
        root: &Path,
        mariadbd: &Path,
        version: &str,
        port: u16,
    ) -> MariaDbResult<()> {
        let config = config_path(install_root);
        let log = console_log_path(install_root);
        let args = vec![
            format!("--defaults-file={}", line_quote(&config)),
            "--console".to_string(),
        ];
        let mut inner = self.lock();
        inner.generation = inner.generation.wrapping_add(1);
        let generation = inner.generation;
        let mut process = match spawn_managed(mariadbd, &args, root, &log, &[]) {
            Ok(process) => process,
            Err(err) => {
                inner.state = MariaDbState::Error;
                inner.version = Some(version.to_string());
                inner.last_error = Some(format!("启动 MariaDB 失败：{err}"));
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
        let install_root = install_root.to_path_buf();
        let log_path = log.clone();
        thread::spawn(move || {
            runtime.wait_started(generation, port, log_path, install_root);
        });
        Ok(())
    }

    fn run_initialization(
        &self,
        install_root: &Path,
        state: &State,
        root: &Path,
        password: &str,
        port: u16,
    ) {
        let bin = root.join("bin");
        let install_db = bin.join("mariadb-install-db.exe");
        let data = data_dir(install_root);
        let result = (|| -> MariaDbResult<()> {
            if !install_db.is_file() {
                return Err(format!(
                    "未找到 MariaDB 初始化程序：{}",
                    install_db.display()
                ));
            }
            if let Some(parent) = data.parent() {
                fs::create_dir_all(parent)
                    .map_err(|err| format!("创建数据目录失败：{err}"))?;
            }
            fs::create_dir_all(&data).map_err(|err| format!("创建数据目录失败：{err}"))?;
            let log = console_log_path(install_root);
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
            command
                .current_dir(root)
                .args([
                    format!("--datadir={}", line_quote(&data)),
                    format!("--password={password}"),
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::from(log_file))
                .stderr(Stdio::from(log_err));
            #[cfg(windows)]
            {
                command.creation_flags(0x0800_0000);
            }
            let mut child = command
                .spawn()
                .map_err(|err| format!("执行 mariadb-install-db 失败：{err}"))?;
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
                        return Err(format!("等待 mariadb-install-db 失败：{err}"));
                    }
                }
            };
            let Some(status) = status else {
                return Err(format!(
                    "MariaDB 初始化超时（{} 秒）{}",
                    INIT_TIMEOUT.as_secs(),
                    log_tail_for(&log)
                ));
            };
            if !status.success() {
                return Err(format!(
                    "MariaDB 初始化失败（{status}）：{}",
                    log_tail_for(&log)
                ));
            }
            if !is_initialized(install_root) {
                return Err(format!(
                    "MariaDB 初始化完成但未找到系统表目录{}",
                    log_tail_for(&log)
                ));
            }
            Ok(())
        })();

        match result {
            Ok(()) => {
                // Initialization succeeded; now start the server.
                let mariadbd = root.join("bin").join("mariadbd.exe");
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
        _install_root: PathBuf,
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
                                "MariaDB 启动失败（{status}）{}",
                                log_tail(&log_path)
                            ));
                            changed = true;
                            finished = true;
                        }
                        Ok(None) => {}
                        Err(err) => {
                            inner.process = None;
                            inner.state = MariaDbState::Error;
                            inner.last_error = Some(format!("检查 MariaDB 进程失败：{err}"));
                            changed = true;
                            finished = true;
                        }
                    }
                } else {
                    return;
                }
                if !finished && port_listening(port) {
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
                        "等待 MariaDB 端口 {port} 监听超时{}",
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
    pub fn stop(&self, install_root: &Path, state: &State) -> MariaDbResult<()> {
        let mut inner = self.lock();
        inner.generation = inner.generation.wrapping_add(1);
        let Some(mut process) = inner.process.take() else {
            if matches!(inner.state, MariaDbState::Initializing | MariaDbState::Starting) {
                inner.state = MariaDbState::Stopped;
                inner.last_error = None;
                drop(inner);
                self.mark_dirty();
            }
            return Ok(());
        };
        inner.state = MariaDbState::Stopping;
        drop(inner);
        self.mark_dirty();

        let root = active_mariadb_root(state);
        let install_root = install_root.to_path_buf();
        let state = state.clone();
        let runtime = self.clone();
        // The admin client blocks until the server finishes shutting down, so
        // run the graceful shutdown off the UI thread.
        let handle = thread::spawn(move || {
            if let Some(root) = root {
                let admin = root.join("bin").join("mariadb-admin.exe");
                if admin.is_file() {
                    if let Some(password) = read_password(&install_root) {
                        let mut command = Command::new(&admin);
                        command
                            .args([
                                "-u",
                                "root",
                                &format!("--password={password}"),
                                "--protocol=tcp",
                                "--connect-timeout=2",
                                &format!("--port={}", load_settings(&install_root).port),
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
            if !exited {
                let _ = process.terminate();
            }
            let mut inner = runtime.lock();
            inner.process = None;
            inner.state = MariaDbState::Stopped;
            inner.last_error = None;
            drop(inner);
            runtime.mark_dirty();
            let _ = state;
        });
        // Do not join: the caller must not block. Keep the handle dropable.
        drop(handle);
        Ok(())
    }

    pub fn restart(&self, install_root: &Path, state: &State) -> MariaDbResult<()> {
        let status = self.status(install_root, state);
        if !status.has_process && status.state != MariaDbState::Running {
            return Err("MariaDB 未运行".to_string());
        }
        self.stop(install_root, state)?;
        // Wait for the background stop to finish, then start again.
        let install_root = install_root.to_path_buf();
        let state = state.clone();
        let runtime = self.clone();
        thread::spawn(move || {
            let deadline = Instant::now() + STOP_TIMEOUT + Duration::from_secs(2);
            loop {
                {
                    let inner = runtime.lock();
                    if inner.state == MariaDbState::Stopped || inner.state == MariaDbState::Error {
                        break;
                    }
                }
                if Instant::now() >= deadline {
                    break;
                }
                thread::sleep(Duration::from_millis(150));
            }
            let _ = runtime.start(&install_root, &state);
        });
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, MariaDbInner> {
        self.inner.lock().unwrap_or_else(|err| err.into_inner())
    }

    fn mark_dirty(&self) {
        self.dirty.store(true, Ordering::Relaxed);
    }
}

fn read_password(install_root: &Path) -> Option<String> {
    let password = load_settings(install_root).root_password;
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
    install_root: &Path,
    state: &State,
    sql: &str,
) -> MariaDbResult<String> {
    let entry = active_mariadb_entry(state)
        .ok_or_else(|| "请先在「环境 → MariaDB」启用一个 MariaDB 版本".to_string())?;
    let client = entry.path.join("bin").join("mariadb.exe");
    if !client.is_file() {
        return Err(format!("未找到 MariaDB 客户端：{}", client.display()));
    }
    let config = load_settings(install_root);
    let host = client_host(&config.bind_address);
    let mut command = Command::new(&client);
    command
        .args([
            "--protocol=tcp",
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
    install_root: &Path,
    state: &State,
    old_password: &str,
    new_password: &str,
) -> MariaDbResult<()> {
    let entry = active_mariadb_entry(state)
        .ok_or_else(|| "请先在「环境 → MariaDB」启用一个 MariaDB 版本".to_string())?;
    let library = entry.path.join("bin").join("mariadb.exe");
    if !library.is_file() {
        return Err(format!("未找到 MariaDB 客户端：{}", library.display()));
    }
    let config = load_settings(install_root);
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
    install_root: &Path,
    mariadb_root: &Path,
    port: u16,
    bind_address: &str,
) -> MariaDbResult<MariaDbConfig> {
    if port == 0 {
        return Err("端口必须在 1–65535 之间".to_string());
    }
    let bind = bind_address.trim();
    if bind != "127.0.0.1" && bind != "0.0.0.0" {
        return Err("监听地址只能是 127.0.0.1 或 0.0.0.0".to_string());
    }
    let config = ensure_root_password(install_root)?;
    if port != config.port && !port_available(port) {
        return Err(format!(
            "端口 {port} 已被占用，请换一个端口或先释放该端口"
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
        return Err(format!("保存 MariaDB 配置失败：{err}"));
    }
    Ok(new_config)
}

/// Change the root password: run ALTER USER against the running instance and
/// persist the new value. Returns the new config.
pub fn change_root_password(
    install_root: &Path,
    state: &State,
    new_password: &str,
) -> MariaDbResult<MariaDbConfig> {
    let new_password = new_password.trim();
    if new_password.len() < 8 {
        return Err("密码至少 8 位".to_string());
    }
    let old = load_settings(install_root).root_password;
    ensure_root_password_updated(install_root, state, &old, new_password)?;
    let mut config = load_settings(install_root);
    config.root_password = new_password.to_string();
    if let Err(err) = save_settings(install_root, &config) {
        return Err(format!(
            "数据库 root 密码已改为新值，但写入 config/mariadb/mariadb.json 失败（{err}）；\
             请手动把新密码写入配置文件，或重启 DevHub 后重新修改"
        ));
    }
    Ok(config)
}

/// Apply a new root password: try ALTER USER with the stored password first;
/// if that fails (stored password out of sync), fall back to the forced
/// `--skip-grant-tables` reset.
pub fn change_or_reset_root_password(
    install_root: &Path,
    state: &State,
    runtime: &MariaDbRuntime,
    new_password: &str,
) -> MariaDbResult<MariaDbConfig> {
    match change_root_password(install_root, state, new_password) {
        Ok(config) => Ok(config),
        Err(_) => reset_root_password(install_root, state, runtime, new_password),
    }
}

/// Force-reset the root password when the stored password no longer matches
/// the database (e.g. the config was generated before the password was set).
/// Stops the managed instance, starts a temporary `--skip-grant-tables`
/// instance, sets the password, then stops the temporary instance.
pub fn reset_root_password(
    install_root: &Path,
    state: &State,
    runtime: &MariaDbRuntime,
    new_password: &str,
) -> MariaDbResult<MariaDbConfig> {
    let new_password = new_password.trim();
    if new_password.len() < 8 {
        return Err("密码至少 8 位".to_string());
    }
    let entry = active_mariadb_entry(state)
        .ok_or_else(|| "请先在「环境 → MariaDB」启用一个 MariaDB 版本".to_string())?;
    let root = entry.path.clone();
    let mariadbd = root.join("bin").join("mariadbd.exe");
    if !mariadbd.is_file() {
        return Err(format!("未找到 MariaDB 服务端：{}", mariadbd.display()));
    }
    let config = load_settings(install_root);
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
        if port_listening(port) && !kill_port_listener(port) {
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
    let admin = root.join("bin").join("mariadb-admin.exe");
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
    if !stopped && port_listening(port) {
        // Last resort: terminate whatever process still listens on the port
        // (the temporary skip-grant instance is the only thing we started).
        let killed = kill_port_listener(port);
        if killed {
            stopped = wait_port_free(port, Duration::from_secs(5));
        }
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
    let mut config = load_settings(install_root);
    config.root_password = new_password.to_string();
    if let Err(err) = save_settings(install_root, &config) {
        return Err(format!(
            "数据库 root 密码已重置，但写入 config/mariadb/mariadb.json 失败（{err}）"
        ));
    }
    Ok(config)
}

/// Find the PID listening on `port` (via `netstat -ano`) and force-kill it.
/// Only used as a last resort after the temporary reset instance fails to exit.
#[cfg(windows)]
fn kill_port_listener(port: u16) -> bool {
    let mut command = Command::new("netstat");
    command.args(["-ano", "-p", "TCP"]).stdin(Stdio::null());
    command.creation_flags(0x0800_0000);
    let Ok(output) = command.output() else {
        return false;
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let suffix = format!(":{port}");
    let mut killed_any = false;
    for line in text.lines() {
        let line = line.trim();
        // e.g. "TCP    0.0.0.0:3306    0.0.0.0:0    LISTENING    1234"
        if !line.starts_with("TCP") {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 5 {
            continue;
        }
        let local = fields[1];
        let state = fields[3];
        if !local.ends_with(&suffix) || !state.eq_ignore_ascii_case("LISTENING") {
            continue;
        }
        let pid = fields[4];
        if pid.is_empty() || pid == "0" {
            continue;
        }
        let mut kill = Command::new("taskkill");
        kill.args(["/PID", pid, "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        kill.creation_flags(0x0800_0000);
        if kill.output().map(|o| o.status.success()).unwrap_or(false) {
            killed_any = true;
        }
    }
    killed_any
}

#[cfg(not(windows))]
fn kill_port_listener(_port: u16) -> bool {
    false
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
pub fn generate_and_store_root_password(install_root: &Path) -> MariaDbResult<String> {
    let password = generate_password();
    let mut config = load_settings(install_root);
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
fn user_password_store_path(install_root: &Path) -> PathBuf {
    config_dir(install_root).join("user-passwords.json")
}

pub fn load_user_passwords(install_root: &Path) -> std::collections::BTreeMap<String, String> {
    fs::read_to_string(user_password_store_path(install_root))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_user_passwords(
    install_root: &Path,
    store: &std::collections::BTreeMap<String, String>,
) -> MariaDbResult<()> {
    if let Some(parent) = user_password_store_path(install_root).parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("创建 MariaDB 配置目录失败：{err}"))?;
    }
    let text = serde_json::to_string_pretty(store)
        .map_err(|err| format!("序列化用户密码失败：{err}"))?;
    fs::write(user_password_store_path(install_root), text)
        .map_err(|err| format!("写入用户密码失败：{err}"))
}

fn remember_user_password(
    install_root: &Path,
    user: &str,
    host: &str,
    password: &str,
) -> MariaDbResult<()> {
    let mut store = load_user_passwords(install_root);
    store.insert(format!("{user}@{host}"), password.to_string());
    save_user_passwords(install_root, &store)
}

fn forget_user_password(install_root: &Path, user: &str, host: &str) -> MariaDbResult<()> {
    let mut store = load_user_passwords(install_root);
    if store.remove(&format!("{user}@{host}")).is_some() {
        save_user_passwords(install_root, &store)?;
    }
    Ok(())
}

/// List users (including root). Returns an empty list when the server is not
/// running. Passwords are filled from DevHub's own store; root's password
/// comes from `mariadb.json`.
pub fn list_users(install_root: &Path, state: &State) -> MariaDbResult<Vec<MariaDbUser>> {
    let output = run_sql(
        install_root,
        state,
        "SELECT user, host FROM mysql.user WHERE user NOT IN ('mariadb.sys');",
    )?;
    let stored = load_user_passwords(install_root);
    let root_password = load_settings(install_root).root_password;
    let mut users = Vec::new();
    for line in output.lines() {
        let mut parts = line.split('\t');
        let Some(user) = parts.next() else { continue };
        let host = parts.next().unwrap_or("");
        let user = user.trim();
        let host = host.trim();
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
    install_root: &Path,
    state: &State,
    user: &str,
    host: &str,
    password: &str,
) -> MariaDbResult<()> {
    let user = user.trim();
    let host = host.trim();
    if user.is_empty() {
        return Err("用户名不能为空".to_string());
    }
    if host.is_empty() {
        return Err("主机不能为空".to_string());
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
        "CREATE USER IF NOT EXISTS {user_ident} IDENTIFIED BY '{quoted_password}'; FLUSH PRIVILEGES;"
    );
    run_sql(install_root, state, &sql)?;
    remember_user_password(install_root, user, host, password)?;
    Ok(())
}

/// Change a (non-root) user's password.
pub fn change_user_password(
    install_root: &Path,
    state: &State,
    user: &str,
    host: &str,
    password: &str,
) -> MariaDbResult<()> {
    let user = user.trim();
    let host = host.trim();
    if user.is_empty() || host.is_empty() {
        return Err("用户名和主机不能为空".to_string());
    }
    if password.len() < 8 {
        return Err("密码至少 8 位".to_string());
    }
    let user_ident = format!("'{}'@'{}'", sql_escape(user), sql_escape(host));
    let sql = format!(
        "ALTER USER {user_ident} IDENTIFIED BY '{}'; FLUSH PRIVILEGES;",
        sql_escape(password)
    );
    run_sql(install_root, state, &sql)?;
    remember_user_password(install_root, user, host, password)?;
    Ok(())
}

/// Drop a user. Built-in `root` (and `mariadb.sys`) cannot be deleted.
pub fn drop_user(install_root: &Path, state: &State, user: &str, host: &str) -> MariaDbResult<()> {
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
    install_root: &Path,
    state: &State,
    database: &str,
    user: &str,
    host: &str,
) -> MariaDbResult<()> {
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
pub fn list_databases(install_root: &Path, state: &State) -> MariaDbResult<Vec<String>> {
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
        name,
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
pub fn create_database(install_root: &Path, state: &State, name: &str) -> MariaDbResult<()> {
    let name = validate_database_name(name)?;
    let sql = format!(
        "CREATE DATABASE `{name}` CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci;"
    );
    run_sql(install_root, state, &sql).map(|_| ())
}

/// Drop a database. Built-in databases are refused.
pub fn drop_database(install_root: &Path, state: &State, name: &str) -> MariaDbResult<()> {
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
pub fn stored_root_password(install_root: &Path) -> Option<String> {
    read_password(install_root)
}

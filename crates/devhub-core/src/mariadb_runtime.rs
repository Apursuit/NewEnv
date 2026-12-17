use crate::site_runtime::{read_log_tail, spawn_managed, ManagedProcess};
use crate::state::{InstalledRuntime, State};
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
    Running,
    Error,
}

impl MariaDbState {
    pub fn label(self) -> &'static str {
        match self {
            MariaDbState::Stopped => "已停止",
            MariaDbState::Initializing => "初始化中",
            MariaDbState::Starting => "启动中",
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
    pub port_available: bool,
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

/// Generate a 32-char strong password (letters + digits, grouped).
fn generate_password() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    const CHARSET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789";
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut seed = now ^ counter.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xDEAD_BEEF_1234_5678;
    let mut out = String::with_capacity(32);
    for _ in 0..32 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let idx = (seed % CHARSET.len() as u64) as usize;
        out.push(CHARSET[idx] as char);
    }
    out
}

/// Read the stored root password, generating and persisting one when absent.
fn ensure_root_password(install_root: &Path) -> MariaDbResult<String> {
    let path = password_path(install_root);
    if let Ok(existing) = fs::read_to_string(&path) {
        let trimmed = existing.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }
    let password = generate_password();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("创建 MariaDB 配置目录失败：{err}"))?;
    }
    fs::write(&path, format!("{password}\n"))
        .map_err(|err| format!("写入 MariaDB root 密码失败：{err}"))?;
    Ok(password)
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
         bind-address=127.0.0.1\n\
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
    port: u16,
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
        port,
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
        MariaDbStatus {
            version,
            state: runtime_state,
            port: DEFAULT_PORT,
            port_available: port_available(DEFAULT_PORT),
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

        if !port_available(DEFAULT_PORT) {
            return Err(format!(
                "端口 {DEFAULT_PORT} 已被占用，请关闭占用端口的程序后再启动 MariaDB"
            ));
        }

        if let Some(parent) = log_dir(install_root).parent() {
            fs::create_dir_all(parent).map_err(|err| format!("创建日志目录失败：{err}"))?;
        }
        fs::create_dir_all(log_dir(install_root))
            .map_err(|err| format!("创建 MariaDB 日志目录失败：{err}"))?;

        let password = ensure_root_password(install_root)?;
        write_config(install_root, &root, DEFAULT_PORT)?;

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
            thread::spawn(move || {
                runtime.run_initialization(&install_root, &state_clone, &root_clone, &password);
            });
            return Ok(());
        }

        self.spawn_server(install_root, &state, &root, &mariadbd, &version)
    }

    /// Spawn `mariadbd.exe --defaults-file=...` and start the readiness waiter.
    fn spawn_server(
        &self,
        install_root: &Path,
        _state: &State,
        root: &Path,
        mariadbd: &Path,
        version: &str,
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
            runtime.wait_started(generation, DEFAULT_PORT, log_path, install_root);
        });
        Ok(())
    }

    fn run_initialization(
        &self,
        install_root: &Path,
        state: &State,
        root: &Path,
        password: &str,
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
                    format!("--basedir={}", line_quote(root)),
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
                match self.spawn_server(install_root, state, root, &mariadbd, &version) {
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
        drop(inner);

        let root = active_mariadb_root(state);
        if let Some(root) = root {
            let admin = root.join("bin").join("mariadb-admin.exe");
            if admin.is_file() {
                if let Some(password) = read_password(install_root) {
                    let mut command = Command::new(&admin);
                    command
                        .args([
                            "-u",
                            "root",
                            &format!("--password={password}"),
                            "--protocol=tcp",
                            "--port=3306",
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
        let mut inner = self.lock();
        inner.process = None;
        inner.state = MariaDbState::Stopped;
        inner.last_error = None;
        drop(inner);
        self.mark_dirty();
        Ok(())
    }

    pub fn restart(&self, install_root: &Path, state: &State) -> MariaDbResult<()> {
        let status = self.status(install_root, state);
        if !status.has_process && status.state != MariaDbState::Running {
            return Err("MariaDB 未运行".to_string());
        }
        self.stop(install_root, state)?;
        self.start(install_root, state)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, MariaDbInner> {
        self.inner.lock().unwrap_or_else(|err| err.into_inner())
    }

    fn mark_dirty(&self) {
        self.dirty.store(true, Ordering::Relaxed);
    }
}

fn read_password(install_root: &Path) -> Option<String> {
    fs::read_to_string(password_path(install_root))
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|value| !value.is_empty())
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

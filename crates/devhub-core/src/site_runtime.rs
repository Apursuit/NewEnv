use crate::sites::{self, Site, SiteStore};
use crate::state::State;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[cfg(windows)]
use std::ffi::OsString;
#[cfg(windows)]
use std::os::windows::ffi::OsStringExt;
#[cfg(windows)]
use std::os::windows::io::AsRawHandle;
#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, GetLastError, FILETIME, HANDLE, INVALID_HANDLE_VALUE, WAIT_TIMEOUT,
    },
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject, TerminateJobObject,
        },
        Threading::{
            CREATE_NO_WINDOW, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess,
            WaitForSingleObject,
        },
    },
};

const NGINX_START_TIMEOUT: Duration = Duration::from_millis(1500);
const PHP_START_TIMEOUT: Duration = Duration::from_millis(2500);
const GRACEFUL_STOP_TIMEOUT: Duration = Duration::from_millis(3000);
const POLL_INTERVAL: Duration = Duration::from_millis(50);
const LOG_TAIL_BYTES: usize = 8 * 1024;
const LOG_ROTATE_BYTES: u64 = 5 * 1024 * 1024;

type RtResult<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessState {
    Stopped,
    Running,
    Error,
}

impl ProcessState {
    pub fn label(self) -> &'static str {
        match self {
            ProcessState::Stopped => "已停止",
            ProcessState::Running => "运行中",
            ProcessState::Error => "异常",
        }
    }
}

#[derive(Debug, Clone)]
pub struct NginxStatus {
    pub version: String,
    pub state: ProcessState,
    pub pid: Option<u32>,
    pub external: bool,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PhpPoolStatus {
    pub site_id: String,
    pub state: ProcessState,
    pub pid: Option<u32>,
    pub port: Option<u16>,
    pub last_error: Option<String>,
}

pub fn nginx_error_log_path(nginx_root: &Path) -> PathBuf {
    nginx_root.join("logs").join("error.log")
}

pub fn nginx_runtime_log_path(install_root: &Path, version: &str) -> PathBuf {
    let safe = sanitize_version(version);
    install_root
        .join("config")
        .join("nginx")
        .join("runtime")
        .join(format!("nginx-{safe}.log"))
}

fn sanitize_version(version: &str) -> String {
    version
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
}

pub fn php_cgi_log_path(install_root: &Path, port: u16) -> PathBuf {
    install_root
        .join("logs")
        .join("phpcgi")
        .join(port.to_string())
        .join("php-cgi.log")
}

/// Return PIDs whose executable lives under `root`. Used before uninstalling
/// an Nginx/PHP version so a running process is never hidden behind a rename
/// failure or partial cleanup.
pub fn processes_using_executable_root(root: &Path) -> Vec<u32> {
    let mut root_text = normalize_windows_path(root);
    if !root_text.ends_with('\\') {
        root_text.push('\\');
    }
    let mut pids = Vec::new();
    for (pid, _parent) in process_parent_map() {
        if pid == 0 {
            continue;
        }
        let Some(image) = process_image_path(pid) else {
            continue;
        };
        if normalize_windows_path(&image).starts_with(&root_text) {
            pids.push(pid);
        }
    }
    pids.sort_unstable();
    pids
}

/// Same as [`processes_using_executable_root`], but ignores processes that
/// are part of the uninstall itself: the cleanup CLI process and Inno Setup's
/// `unins*.exe` uninstaller living directly under the install root.
pub fn processes_blocking_uninstall(root: &Path) -> Vec<u32> {
    let mut root_text = normalize_windows_path(root);
    while root_text.len() > 3 && root_text.ends_with('\\') {
        root_text.pop();
    }
    let root_key = root_text.trim_end_matches('\\');
    let prefix = if root_text.ends_with('\\') {
        root_text.clone()
    } else {
        format!("{root_text}\\")
    };
    let current = std::process::id();
    let mut pids = Vec::new();
    for (pid, _parent) in process_parent_map() {
        if pid == 0 || pid == current {
            continue;
        }
        let Some(image) = process_image_path(pid) else {
            continue;
        };
        let image_text = normalize_windows_path(&image);
        if !image_text.starts_with(&prefix) {
            continue;
        }
        let (parent_text, name) = match image_text.rsplit_once('\\') {
            Some(parts) => parts,
            None => continue,
        };
        if parent_text.trim_end_matches('\\') == root_key && name.starts_with("unins") {
            continue;
        }
        pids.push(pid);
    }
    pids.sort_unstable();
    pids
}

pub fn read_log_tail(path: &Path, max_bytes: usize) -> String {
    let Ok(mut file) = fs::File::open(path) else {
        return String::new();
    };
    let Ok(metadata) = file.metadata() else {
        return String::new();
    };
    let len = metadata.len();
    let start = len.saturating_sub(max_bytes as u64);
    if start > 0 && file.seek(SeekFrom::Start(start)).is_err() {
        return String::new();
    }
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return String::new();
    }
    String::from_utf8_lossy(&bytes).trim().to_string()
}

pub struct SiteRuntime {
    inner: Mutex<RuntimeInner>,
}

impl Default for SiteRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl SiteRuntime {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(RuntimeInner::default()),
        }
    }

    pub fn nginx_status(&self, _install_root: &Path, state: &State, version: &str) -> NginxStatus {
        let mut inner = self.lock();
        let mut running: Option<(u32, bool)> = None;
        if let Some(managed) = inner.nginx.get_mut(version) {
            match managed.process.poll() {
                Ok(None) => running = Some((managed.process.pid, false)),
                Ok(Some(status)) => {
                    let nginx_root = managed.nginx_root.clone();
                    let runtime_log = managed.runtime_log.clone();
                    inner.nginx.remove(version);
                    if !status.success() {
                        let message = format!(
                            "Nginx {version} 意外退出（{status}）{}",
                            process_failure_details(&runtime_log, &nginx_root)
                        );
                        inner.nginx_errors.insert(version.to_string(), message);
                    }
                }
                Err(err) => {
                    inner.nginx.remove(version);
                    inner
                        .nginx_errors
                        .insert(version.to_string(), format!("检查 Nginx {version} 进程失败：{err}"));
                }
            }
        }

        if running.is_none() {
            if let Some(root) = sites::installed_runtime_root(state, "nginx", version) {
                if let Some(pid) = external_nginx_pid(&root) {
                    running = Some((pid, true));
                }
            }
        }

        if let Some((pid, external)) = running {
            NginxStatus {
                version: version.to_string(),
                state: ProcessState::Running,
                pid: Some(pid),
                external,
                last_error: None,
            }
        } else {
            let last_error = inner.nginx_errors.get(version).cloned();
            let state = if last_error.is_some() {
                ProcessState::Error
            } else {
                ProcessState::Stopped
            };
            NginxStatus {
                version: version.to_string(),
                state,
                pid: None,
                external: false,
                last_error,
            }
        }
    }

    pub fn nginx_running(&self, install_root: &Path, state: &State) -> bool {
        self.nginx_status_global(install_root, state).state == ProcessState::Running
    }

    pub fn nginx_status_global(&self, install_root: &Path, state: &State) -> NginxStatus {
        match sites::active_nginx_version(state) {
            Some(version) => self.nginx_status(install_root, state, &version),
            None => NginxStatus {
                version: String::new(),
                state: ProcessState::Stopped,
                pid: None,
                external: false,
                last_error: None,
            },
        }
    }

    pub fn start_nginx(&self, install_root: &Path, state: &State, version: &str) -> RtResult<()> {
        let nginx_root = nginx_root(state, version)?;
        let exe = nginx_root.join("nginx.exe");
        if !exe.is_file() {
            return Err(format!("未找到 Nginx 可执行文件：{}", exe.display()));
        }
        let mut inner = self.lock();
        if inner.nginx_has_live(version) {
            return Err(format!("Nginx {version} 已在运行"));
        }
        let other_live = inner
            .nginx
            .iter_mut()
            .any(|(other, managed)| other != version && matches!(managed.process.poll(), Ok(None)));
        if other_live {
            return Err("已有其他 Nginx 版本在运行，请先停止".to_string());
        }
        if external_nginx_pid(&nginx_root).is_some() {
            return Err(format!("Nginx {version} 已在运行（外部进程）"));
        }
        if let Err(err) = sites::validate_nginx_config(&nginx_root) {
            let message = format!("Nginx {version} 配置校验失败：\n{err}");
            inner.nginx_errors.insert(version.to_string(), message.clone());
            return Err(message);
        }
        let runtime_log = nginx_runtime_log_path(install_root, version);
        rotate_log_if_needed(&runtime_log);
        let prefix = nginx_prefix(&nginx_root);
        let args = vec![
            "-p".to_string(),
            prefix,
            "-c".to_string(),
            "conf/nginx.conf".to_string(),
        ];
        let mut process = spawn_managed(&exe, &args, &nginx_root, &runtime_log, &[])?;
        let site_ports = enabled_site_ports(install_root);
        if let Err(err) = wait_nginx_started(&mut process, &nginx_root, &runtime_log, &site_ports) {
            let _ = process.terminate();
            let message = format!("启动 Nginx {version} 失败：{err}");
            inner.nginx_errors.insert(version.to_string(), message.clone());
            return Err(message);
        }
        inner.nginx.insert(
            version.to_string(),
            ManagedNginx {
                process,
                nginx_root,
                runtime_log,
            },
        );
        inner.nginx_errors.remove(version);
        Ok(())
    }

    pub fn reload_nginx(&self, install_root: &Path, state: &State, version: &str) -> RtResult<()> {
        let _ = install_root;
        let nginx_root = nginx_root(state, version)?;
        let mut inner = self.lock();
        if !inner.nginx_has_live(version) && external_nginx_pid(&nginx_root).is_none() {
            return Err(format!("Nginx {version} 未运行"));
        }
        if let Err(err) = sites::validate_nginx_config(&nginx_root) {
            let message = format!("Nginx {version} 配置校验失败：\n{err}");
            inner.nginx_errors.insert(version.to_string(), message.clone());
            return Err(message);
        }
        match run_nginx_command(&nginx_root, "conf/nginx.conf", &["-s", "reload"]) {
            Ok(_) => {
                inner.nginx_errors.remove(version);
                Ok(())
            }
            Err(err) => {
                let message = format!("重载 Nginx {version} 失败：{err}");
                inner.nginx_errors.insert(version.to_string(), message.clone());
                Err(message)
            }
        }
    }

    pub fn start_or_reload_nginx(
        &self,
        install_root: &Path,
        state: &State,
        version: &str,
    ) -> RtResult<()> {
        let status = self.nginx_status(install_root, state, version);
        if status.state == ProcessState::Running {
            self.reload_nginx(install_root, state, version)
        } else {
            self.start_nginx(install_root, state, version)
        }
    }

    pub fn stop_nginx(&self, install_root: &Path, state: &State, version: &str) -> RtResult<()> {
        let _ = install_root;
        let nginx_root = nginx_root(state, version)?;
        let mut inner = self.lock();
        let managed = if let Some(managed) = inner.nginx.get_mut(version) {
            match managed.process.poll() {
                Ok(None) => inner.nginx.remove(version),
                Ok(Some(_)) | Err(_) => {
                    inner.nginx.remove(version);
                    None
                }
            }
        } else {
            None
        };
        if let Some(mut managed) = managed {
            // Graceful first; the job object guarantees the tree is gone if it
            // does not exit in time.
            let _ = run_nginx_command(&managed.nginx_root, "conf/nginx.conf", &["-s", "quit"]);
            _ = wait_child_exit(&mut managed.process.child, GRACEFUL_STOP_TIMEOUT);
            let _ = managed.process.terminate();
            inner.nginx_errors.remove(version);
            return Ok(());
        }

        if let Some(pid) = external_nginx_pid(&nginx_root) {
            let _ = run_nginx_command(&nginx_root, "conf/nginx.conf", &["-s", "quit"]);
            if !wait_pid_gone(pid, GRACEFUL_STOP_TIMEOUT) {
                terminate_process_tree_verified(pid, &nginx_root.join("nginx.exe"))?;
                if !wait_pid_gone(pid, Duration::from_millis(1500)) {
                    return Err(format!("Nginx {version} 停止后仍在运行（PID {pid}）"));
                }
            }
            inner.nginx_errors.remove(version);
            return Ok(());
        }
        Ok(())
    }

    pub fn php_status(&self, site_id: &str) -> PhpPoolStatus {
        let mut inner = self.lock();
        let mut running: Option<(u32, u16)> = None;
        if let Some(managed) = inner.php.get_mut(site_id) {
            match managed.process.poll() {
                Ok(None) => running = Some((managed.process.pid, managed.port)),
                Ok(Some(status)) => {
                    let log_path = managed.log_path.clone();
                    inner.php.remove(site_id);
                    if !status.success() {
                        let message = format!(
                            "站点 {} 的 php-cgi 意外退出（{status}）{}",
                            site_id,
                            format_log_tail(&log_path)
                        );
                        inner.php_errors.insert(site_id.to_string(), message);
                    }
                }
                Err(err) => {
                    inner.php.remove(site_id);
                    inner.php_errors.insert(
                        site_id.to_string(),
                        format!("检查站点 {site_id} 的 php-cgi 进程失败：{err}"),
                    );
                }
            }
        }
        if let Some((pid, port)) = running {
            PhpPoolStatus {
                site_id: site_id.to_string(),
                state: ProcessState::Running,
                pid: Some(pid),
                port: Some(port),
                last_error: None,
            }
        } else {
            let last_error = inner.php_errors.get(site_id).cloned();
            PhpPoolStatus {
                site_id: site_id.to_string(),
                state: if last_error.is_some() {
                    ProcessState::Error
                } else {
                    ProcessState::Stopped
                },
                pid: None,
                port: None,
                last_error,
            }
        }
    }

    pub fn start_php(&self, install_root: &Path, state: &State, site: &Site) -> RtResult<()> {
        if !site.php.enabled {
            return Ok(());
        }
        let version = site
            .php
            .version
            .as_deref()
            .ok_or_else(|| format!("站点「{}」启用了 PHP 但未指定 PHP 版本", site.name))?;
        let port = site
            .php
            .fastcgi_port
            .ok_or_else(|| format!("站点「{}」启用了 PHP 但未分配 FastCGI 端口", site.name))?;
        let php_root = sites::installed_runtime_root(state, "php", version)
            .ok_or_else(|| format!("PHP 版本 {version} 尚未安装"))?;
        let exe = php_root.join("php-cgi.exe");
        if !exe.is_file() {
            return Err(format!(
                "未找到 PHP {version} 的 php-cgi.exe：{}",
                exe.display()
            ));
        }
        let log_path = php_cgi_log_path(install_root, port);
        let mut inner = self.lock();
        if inner.php_has_live(&site.id) {
            return Ok(());
        }
        for (other_id, other) in &inner.php {
            if other_id != &site.id && other.port == port {
                return Err(format!(
                    "FastCGI 端口 127.0.0.1:{port} 已被站点 {other_id} 的 php-cgi 占用"
                ));
            }
        }
        check_port_free(port).map_err(|err| {
            let message = format!("FastCGI 端口 127.0.0.1:{port} 不可用：{err}");
            inner.php_errors.insert(site.id.clone(), message.clone());
            message
        })?;
        if let Some(parent) = log_path.parent() {
            if let Err(err) = fs::create_dir_all(parent) {
                return Err(format!("创建 php-cgi 日志目录失败：{err}"));
            }
        }
        rotate_log_if_needed(&log_path);
        append_log_header(
            &log_path,
            &format!(
                "starting php-cgi {} on 127.0.0.1:{}",
                version, port
            ),
        );
        let php_config_dir = crate::php_site::prepare_php_cgi_env(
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
        if let Err(err) = wait_php_ready(&mut process, port, &log_path) {
            let _ = process.terminate();
            let message = format!("启动站点「{}」的 php-cgi 失败：{err}", site.name);
            inner.php_errors.insert(site.id.clone(), message.clone());
            return Err(message);
        }
        inner.php.insert(
            site.id.clone(),
            ManagedPhp {
                process,
                port,
                log_path,
            },
        );
        inner.php_errors.remove(&site.id);
        Ok(())
    }

    pub fn stop_php(&self, site_id: &str) -> RtResult<()> {
        let mut inner = self.lock();
        if let Some(mut managed) = inner.php.remove(site_id) {
            let _ = managed.process.terminate();
        }
        inner.php_errors.remove(site_id);
        Ok(())
    }

    pub fn restart_php(&self, install_root: &Path, state: &State, site: &Site) -> RtResult<()> {
        self.stop_php(&site.id)?;
        self.start_php(install_root, state, site)
    }

    pub fn stop_all_php(&self) {
        let mut inner = self.lock();
        let ids = inner.php.keys().cloned().collect::<Vec<_>>();
        for id in ids {
            if let Some(mut managed) = inner.php.remove(&id) {
                let _ = managed.process.terminate();
            }
        }
    }

    pub fn stop_all_nginx(&self) {
        let mut inner = self.lock();
        let versions = inner.nginx.keys().cloned().collect::<Vec<_>>();
        for version in versions {
            if let Some(mut managed) = inner.nginx.remove(&version) {
                let _ = managed.process.terminate();
            }
        }
    }

    pub fn php_log_tail(&self, install_root: &Path, site_id: &str) -> String {
        let port = sites::load_sites(install_root)
            .ok()
            .and_then(|store| store.site(site_id).and_then(|site| site.php.fastcgi_port));
        match port {
            Some(port) => read_log_tail(&php_cgi_log_path(install_root, port), LOG_TAIL_BYTES),
            None => String::new(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, RuntimeInner> {
        self.inner.lock().unwrap_or_else(|err| err.into_inner())
    }
}

#[derive(Default)]
struct RuntimeInner {
    nginx: HashMap<String, ManagedNginx>,
    php: HashMap<String, ManagedPhp>,
    nginx_errors: HashMap<String, String>,
    php_errors: HashMap<String, String>,
}

impl RuntimeInner {
    fn nginx_has_live(&mut self, version: &str) -> bool {
        let Some(managed) = self.nginx.get_mut(version) else {
            return false;
        };
        match managed.process.poll() {
            Ok(None) => true,
            Ok(Some(_)) | Err(_) => {
                self.nginx.remove(version);
                false
            }
        }
    }

    fn php_has_live(&mut self, site_id: &str) -> bool {
        let Some(managed) = self.php.get_mut(site_id) else {
            return false;
        };
        match managed.process.poll() {
            Ok(None) => true,
            Ok(Some(_)) | Err(_) => {
                self.php.remove(site_id);
                false
            }
        }
    }
}

struct ManagedNginx {
    process: ManagedProcess,
    nginx_root: PathBuf,
    runtime_log: PathBuf,
}

struct ManagedPhp {
    process: ManagedProcess,
    port: u16,
    log_path: PathBuf,
}

pub(crate) struct ManagedProcess {
    child: Child,
    job: JobHandle,
    pid: u32,
    #[allow(dead_code)]
    creation_time: Option<u64>,
}

impl ManagedProcess {
    pub(crate) fn pid(&self) -> u32 {
        self.pid
    }

    pub(crate) fn poll(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        self.child.try_wait()
    }

    pub(crate) fn terminate(&mut self) -> RtResult<()> {
        let job_result = self.job.terminate();
        let _ = self.child.kill();
        let wait_result = self.child.wait();
        job_result?;
        wait_result.map_err(|err| format!("等待进程退出失败：{err}"))?;
        Ok(())
    }
}

struct JobHandle {
    raw: isize,
}

impl JobHandle {
    fn new() -> RtResult<Self> {
        #[cfg(windows)]
        {
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(format!("创建 Job Object 失败：{}", last_os_error()));
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION =
                unsafe { std::mem::zeroed() };
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = unsafe {
                SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if ok == 0 {
                let err = last_os_error();
                unsafe { CloseHandle(handle) };
                return Err(format!("配置 Job Object 失败：{err}"));
            }
            Ok(Self {
                raw: handle as isize,
            })
        }
        #[cfg(not(windows))]
        {
            Err("当前平台不支持 Windows Job Object".to_string())
        }
    }

    fn assign(&self, process: HANDLE) -> RtResult<()> {
        #[cfg(windows)]
        {
            let ok = unsafe { AssignProcessToJobObject(self.handle(), process) };
            if ok == 0 {
                Err(format!("将进程加入 Job Object 失败：{}", last_os_error()))
            } else {
                Ok(())
            }
        }
        #[cfg(not(windows))]
        {
            let _ = process;
            Ok(())
        }
    }

    fn terminate(&self) -> RtResult<()> {
        #[cfg(windows)]
        {
            let ok = unsafe { TerminateJobObject(self.handle(), 1) };
            if ok == 0 {
                let err = last_os_error();
                // The process may already have exited; that is not a failure.
                if err.raw_os_error() == Some(5) {
                    return Ok(());
                }
                Err(format!("终止 Job Object 失败：{err}"))
            } else {
                Ok(())
            }
        }
        #[cfg(not(windows))]
        {
            Ok(())
        }
    }

    fn handle(&self) -> HANDLE {
        self.raw as HANDLE
    }
}

impl Drop for JobHandle {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            if !self.handle().is_null() {
                unsafe { CloseHandle(self.handle()) };
            }
        }
    }
}

fn nginx_root(state: &State, version: &str) -> RtResult<PathBuf> {
    let root = sites::installed_runtime_root(state, "nginx", version)
        .ok_or_else(|| format!("Nginx 版本 {version} 尚未安装"))?;
    Ok(root)
}

fn nginx_prefix(nginx_root: &Path) -> String {
    let root_text = nginx_root.to_string_lossy();
    format!("{}\\", root_text.trim_end_matches(['\\', '/']))
}

fn nginx_pid_path(nginx_root: &Path) -> PathBuf {
    nginx_root.join("logs").join("nginx.pid")
}

fn external_nginx_pid(nginx_root: &Path) -> Option<u32> {
    let pid = read_pid_file(&nginx_pid_path(nginx_root))?;
    if pid == 0 || !process_alive(pid) {
        return None;
    }
    if !process_matches_executable(pid, &nginx_root.join("nginx.exe")) {
        return None;
    }
    Some(pid)
}

fn read_pid_file(path: &Path) -> Option<u32> {
    let text = fs::read_to_string(path).ok()?;
    text.trim().parse::<u32>().ok()
}

pub(crate) fn check_port_free(port: u16) -> std::io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    drop(listener);
    Ok(())
}

pub(crate) fn rotate_log_if_needed(path: &Path) {
    let Ok(metadata) = fs::metadata(path) else {
        return;
    };
    if metadata.len() < LOG_ROTATE_BYTES {
        return;
    }
    let mut backup = path.as_os_str().to_os_string();
    backup.push(".1");
    let backup = PathBuf::from(backup);
    let _ = fs::remove_file(&backup);
    let _ = fs::rename(path, &backup);
}

pub(crate) fn append_log_header(path: &Path, message: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_secs())
            .unwrap_or(0);
        let _ = writeln!(file, "[NewEnv {stamp}] {message}");
    }
}

pub(crate) fn spawn_managed(
    exe: &Path,
    args: &[String],
    cwd: &Path,
    log_path: &Path,
    envs: &[(&str, String)],
) -> RtResult<ManagedProcess> {
    if !exe.is_file() {
        return Err(format!("未找到可执行文件：{}", exe.display()));
    }
    if let Some(parent) = log_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("创建日志目录失败（{}）：{err}", parent.display()))?;
    }
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
        .map_err(|err| format!("打开日志文件失败（{}）：{err}", log_path.display()))?;
    let stdout = log
        .try_clone()
        .map_err(|err| format!("复制日志文件句柄失败：{err}"))?;
    let mut command = Command::new(exe);
    command
        .current_dir(cwd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(log));
    for (key, value) in envs {
        command.env(key, value);
    }
    #[cfg(windows)]
    {
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .map_err(|err| format!("启动进程失败（{}）：{err}", exe.display()))?;
    let pid = child.id();
    let job = match JobHandle::new() {
        Ok(job) => job,
        Err(err) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(err);
        }
    };
    #[cfg(windows)]
    if let Err(err) = job.assign(child.as_raw_handle() as HANDLE) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(err);
    }
    let creation_time = process_creation_time(pid);
    Ok(ManagedProcess {
        child,
        job,
        pid,
        creation_time,
    })
}

fn enabled_site_ports(install_root: &Path) -> Vec<u16> {
    let Ok(store) = sites::load_sites(install_root) else {
        return Vec::new();
    };
    let mut ports = store
        .sites
        .iter()
        .filter(|site| site.enabled)
        .map(|site| site.listen.port)
        .collect::<Vec<_>>();
    ports.sort_unstable();
    ports.dedup();
    ports
}

fn wait_nginx_started(
    process: &mut ManagedProcess,
    nginx_root: &Path,
    runtime_log: &Path,
    site_ports: &[u16],
) -> RtResult<()> {
    let pid_file = nginx_pid_path(nginx_root);
    let deadline = Instant::now() + NGINX_START_TIMEOUT;
    let mut pid_seen = false;
    let mut settle_deadline = None;
    loop {
        match process.poll() {
            Ok(Some(status)) => {
                return Err(format!(
                    "Nginx 进程已退出（{status}）{}",
                    process_failure_details(runtime_log, nginx_root)
                ));
            }
            Ok(None) => {}
            Err(err) => return Err(format!("检查 Nginx 进程失败：{err}")),
        }
        if !pid_seen && read_pid_file(&pid_file) == Some(process.pid) {
            pid_seen = true;
            settle_deadline = Some(Instant::now() + Duration::from_millis(250));
        }
        if pid_seen {
            if !site_ports.is_empty() {
                if site_ports.iter().all(|port| port_listening(*port)) {
                    return Ok(());
                }
            } else if settle_deadline.is_some_and(|settle| Instant::now() >= settle) {
                return Ok(());
            }
        }
        if Instant::now() >= deadline {
            // The process is still alive; do not turn a slow start into a
            // failure that tears the server down.
            return Ok(());
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn port_listening(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok()
}

pub(crate) fn wait_php_ready(process: &mut ManagedProcess, port: u16, log_path: &Path) -> RtResult<()> {
    let deadline = Instant::now() + PHP_START_TIMEOUT;
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    loop {
        match process.poll() {
            Ok(Some(status)) => {
                return Err(format!(
                    "php-cgi 进程已退出（{status}）{}",
                    format_log_tail(log_path)
                ));
            }
            Ok(None) => {}
            Err(err) => return Err(format!("检查 php-cgi 进程失败：{err}")),
        }
        if TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "等待 php-cgi 监听 127.0.0.1:{port} 超时{}",
                format_log_tail(log_path)
            ));
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn wait_child_exit(child: &mut Child, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) => {}
            Err(_) => return false,
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn run_nginx_command(
    nginx_root: &Path,
    config_arg: &str,
    extra_args: &[&str],
) -> RtResult<String> {
    let exe = nginx_root.join("nginx.exe");
    if !exe.is_file() {
        return Err(format!("未找到 Nginx 可执行文件：{}", exe.display()));
    }
    let prefix = nginx_prefix(nginx_root);
    let mut command = Command::new(&exe);
    command
        .current_dir(nginx_root)
        .arg("-p")
        .arg(&prefix)
        .arg("-c")
        .arg(config_arg)
        .args(extra_args)
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command
        .output()
        .map_err(|err| format!("执行 nginx 命令失败：{err}"))?;
    let text = combined_output(&output);
    if output.status.success() {
        Ok(text)
    } else if text.is_empty() {
        Err(format!("nginx 命令失败（{}）", output.status))
    } else {
        Err(text)
    }
}

fn combined_output(output: &std::process::Output) -> String {
    let mut text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !stderr.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&stderr);
    }
    text
}

fn process_failure_details(runtime_log: &Path, nginx_root: &Path) -> String {
    let mut details = format_log_tail(runtime_log);
    let error_log = read_log_tail(&nginx_error_log_path(nginx_root), LOG_TAIL_BYTES);
    if !error_log.is_empty() {
        if !details.is_empty() {
            details.push('\n');
        }
        details.push_str("error.log:\n");
        details.push_str(&error_log);
    }
    details
}

fn format_log_tail(path: &Path) -> String {
    let tail = read_log_tail(path, LOG_TAIL_BYTES);
    if tail.is_empty() {
        String::new()
    } else {
        format!("\n日志尾部（{}）：\n{tail}", path.display())
    }
}

#[cfg(windows)]
fn last_os_error() -> std::io::Error {
    std::io::Error::from_raw_os_error(unsafe { GetLastError() } as i32)
}

#[cfg(not(windows))]
fn last_os_error() -> std::io::Error {
    std::io::Error::last_os_error()
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    let handle = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    if handle.is_null() {
        return false;
    }
    let wait = unsafe { WaitForSingleObject(handle, 0) };
    unsafe { CloseHandle(handle) };
    wait == WAIT_TIMEOUT
}

#[cfg(not(windows))]
fn process_alive(_pid: u32) -> bool {
    false
}

#[cfg(windows)]
fn process_image_path(pid: u32) -> Option<PathBuf> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let mut buffer = vec![0u16; 32768];
    let mut size = buffer.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size) };
    unsafe { CloseHandle(handle) };
    if ok == 0 {
        return None;
    }
    buffer.truncate(size as usize);
    Some(PathBuf::from(OsString::from_wide(&buffer)))
}

#[cfg(not(windows))]
fn process_image_path(_pid: u32) -> Option<PathBuf> {
    None
}

#[cfg(windows)]
pub(crate) fn process_creation_time(pid: u32) -> Option<u64> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let mut creation = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut exit = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut kernel = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut user = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let ok = unsafe {
        GetProcessTimes(
            handle,
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    unsafe { CloseHandle(handle) };
    if ok == 0 {
        None
    } else {
        Some(((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64)
    }
}

#[cfg(not(windows))]
pub(crate) fn process_creation_time(_pid: u32) -> Option<u64> {
    None
}

pub(crate) fn process_matches_executable(pid: u32, expected: &Path) -> bool {
    let Some(actual) = process_image_path(pid) else {
        return false;
    };
    let actual = fs::canonicalize(&actual).unwrap_or(actual);
    let expected = fs::canonicalize(expected).unwrap_or_else(|_| expected.to_path_buf());
    normalize_windows_path(&actual) == normalize_windows_path(&expected)
}

fn normalize_windows_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace('/', "\\");
    let text = text.strip_prefix("\\\\?\\").unwrap_or(&text);
    text.to_ascii_lowercase()
}

#[cfg(windows)]
fn terminate_process_tree_verified(root_pid: u32, expected_exe: &Path) -> RtResult<()> {
    if !process_matches_executable(root_pid, expected_exe) {
        return Err(format!(
            "PID {root_pid} 不是预期的可执行文件，拒绝终止进程"
        ));
    }
    let parents = process_parent_map();
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for (pid, parent) in parents {
        children.entry(parent).or_default().push(pid);
    }
    let mut order = Vec::new();
    let mut seen = HashSet::new();
    let mut stack = vec![root_pid];
    while let Some(pid) = stack.pop() {
        if !seen.insert(pid) {
            continue;
        }
        order.push(pid);
        if let Some(kids) = children.get(&pid) {
            stack.extend(kids.iter().copied());
        }
    }
    for pid in order.into_iter().rev() {
        if !process_matches_executable(pid, expected_exe) {
            continue;
        }
        let handle = unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) };
        if handle.is_null() {
            continue;
        }
        unsafe {
            TerminateProcess(handle, 1);
            CloseHandle(handle);
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn terminate_process_tree_verified(_root_pid: u32, _expected_exe: &Path) -> RtResult<()> {
    Err("当前平台不支持终止进程树".to_string())
}

#[cfg(windows)]
fn process_parent_map() -> HashMap<u32, u32> {
    let mut map = HashMap::new();
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot.is_null() || snapshot == INVALID_HANDLE_VALUE {
        return map;
    }
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    let mut ok = unsafe { Process32FirstW(snapshot, &mut entry) };
    while ok != 0 {
        map.insert(entry.th32ProcessID, entry.th32ParentProcessID);
        ok = unsafe { Process32NextW(snapshot, &mut entry) };
    }
    unsafe { CloseHandle(snapshot) };
    map
}

#[cfg(not(windows))]
fn process_parent_map() -> HashMap<u32, u32> {
    HashMap::new()
}

fn wait_pid_gone(pid: u32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if !process_alive(pid) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(POLL_INTERVAL);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RuntimeIntent {
    Save,
    Start,
    Stop,
    Restart,
    Delete,
}

fn derive_intent(
    before: &SiteStore,
    after: &SiteStore,
    force_restart_site: Option<&str>,
    force_start_site: Option<&str>,
) -> (RuntimeIntent, Option<String>) {
    if let Some(site_id) = force_restart_site {
        return (RuntimeIntent::Restart, Some(site_id.to_string()));
    }
    if let Some(site_id) = force_start_site {
        return (RuntimeIntent::Start, Some(site_id.to_string()));
    }
    if let Some(removed) = before.sites.iter().find(|site| after.site(&site.id).is_none()) {
        return (RuntimeIntent::Delete, Some(removed.id.clone()));
    }
    for site in &after.sites {
        if let Some(old) = before.site(&site.id) {
            if old.enabled && !site.enabled {
                return (RuntimeIntent::Stop, Some(site.id.clone()));
            }
        }
    }
    (RuntimeIntent::Save, None)
}

fn php_identity(site: &Site) -> Option<(String, u16, crate::php_site::SitePhpConfig)> {
    if !site.php.enabled {
        return None;
    }
    Some((
        site.php.version.clone().unwrap_or_default(),
        site.php.fastcgi_port.unwrap_or(0),
        site.php.config.clone(),
    ))
}

fn all_site_ids(before: &SiteStore, after: &SiteStore) -> std::collections::BTreeSet<String> {
    before
        .sites
        .iter()
        .chain(after.sites.iter())
        .map(|site| site.id.clone())
        .collect()
}

/// Only enabled sites participate in runtime Nginx configuration. Editing or
/// deleting a disabled site must not trigger a needless Nginx reload.
fn runtime_changed(before: &SiteStore, after: &SiteStore) -> bool {
    let before_sites = before
        .sites
        .iter()
        .filter(|site| site.enabled)
        .collect::<Vec<_>>();
    let after_sites = after
        .sites
        .iter()
        .filter(|site| site.enabled)
        .collect::<Vec<_>>();
    if before_sites.len() != after_sites.len() {
        return true;
    }
    after_sites.iter().any(|site| match before.site(&site.id) {
        Some(old) if old.enabled => nginx_runtime_site_changed(old, site),
        _ => true,
    })
}

/// PHP configuration only changes the site's php-cgi pool; it does not alter
/// the generated Nginx vhost, so saving it should not reload Nginx.
fn nginx_runtime_site_changed(old: &Site, new: &Site) -> bool {
    old.enabled != new.enabled
        || old.domains != new.domains
        || old.listen != new.listen
        || old.root != new.root
        || old.index != new.index
        || old.php.enabled != new.php.enabled
        || old.php.version != new.php.version
        || old.php.fastcgi_address != new.php.fastcgi_address
        || old.php.fastcgi_port != new.php.fastcgi_port
}

fn snapshot_plan_files(
    install_root: &Path,
    plan: &sites::SiteChangePlan,
) -> RtResult<Vec<(PathBuf, Option<Vec<u8>>)>> {
    let path = sites::sites_path(install_root);
    let mut paths = vec![path.with_added_extension("bak"), path];
    for (path, _) in &plan.site_files_to_write {
        paths.push(path.clone());
    }
    for path in &plan.site_files_to_remove {
        paths.push(path.clone());
    }
    for (path, _) in &plan.nginx_patches {
        paths.push(path.clone());
    }
    let mut unique = Vec::new();
    for path in paths {
        if !unique.contains(&path) {
            unique.push(path);
        }
    }
    let mut snapshots = Vec::new();
    for path in unique {
        let previous = match fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => return Err(format!("备份文件失败（{}）：{err}", path.display())),
        };
        snapshots.push((path, previous));
    }
    Ok(snapshots)
}

fn restore_snapshots(snapshots: &[(PathBuf, Option<Vec<u8>>)]) {
    for (path, previous) in snapshots {
        match previous {
            Some(bytes) => {
                if let Some(parent) = path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = crate::util::replace(path, bytes);
            }
            None => {
                let _ = fs::remove_file(path);
            }
        }
    }
}

pub fn apply_site_change_with_runtime(
    runtime: &SiteRuntime,
    install_root: &Path,
    state: &State,
    store_before: &SiteStore,
    store_after: SiteStore,
    force_restart_site: Option<&str>,
    force_start_site: Option<&str>,
) -> RtResult<Vec<String>> {
    let _guard = crate::util::lock(&sites::sites_path(install_root)).map_err(|e| e.to_string())?;
    if &sites::load_sites(install_root)? != store_before {
        return Err("站点配置已更改，请刷新后重试".into());
    }
    let effective_after = if force_restart_site.is_some() {
        store_before.clone()
    } else {
        store_after
    };
    let plan = if let Some(site_id) = force_restart_site {
        sites::prepare_site_restart(install_root, state, store_before, site_id)?
    } else {
        sites::prepare_site_change(install_root, state, store_before, effective_after.clone())?
    };
    let (intent, target_site) = derive_intent(
        store_before,
        &effective_after,
        force_restart_site,
        force_start_site,
    );
    let active_version = sites::active_nginx_version(state);
    let site_ids = all_site_ids(store_before, &effective_after);
    let running_nginx_before = active_version.as_deref().is_some_and(|version| {
        runtime.nginx_status(install_root, state, version).state == ProcessState::Running
    });
    let running_php_before = site_ids
        .iter()
        .filter(|site_id| runtime.php_status(site_id).state == ProcessState::Running)
        .cloned()
        .collect::<std::collections::BTreeSet<_>>();
    let snapshots = snapshot_plan_files(install_root, &plan)?;
    let apply_options = sites::SiteApplyOptions {
        remove_log_dirs: !matches!(intent, RuntimeIntent::Delete),
    };
    let outcome = sites::apply_site_change_with_options(install_root, state, &plan, apply_options)?;
    let mut warnings = outcome.warnings;
    match apply_runtime_change(
        runtime,
        install_root,
        state,
        store_before,
        &effective_after,
        intent,
        target_site.as_deref(),
        active_version.as_deref(),
        running_nginx_before,
    ) {
        Ok(mut runtime_warnings) => {
            warnings.append(&mut runtime_warnings);
            if matches!(intent, RuntimeIntent::Delete) {
                warnings.extend(sites::cleanup_site_log_dirs(&plan.log_dirs_to_remove));
            }
            Ok(warnings)
        }
        Err(err) => {
            restore_snapshots(&snapshots);
            let rollback_warnings = restore_runtime_baseline(
                runtime,
                install_root,
                state,
                store_before,
                &effective_after,
                active_version.as_deref(),
                &site_ids,
                running_nginx_before,
                &running_php_before,
            );
            if rollback_warnings.is_empty() {
                Err(format!("{err}\n\n已回滚站点配置和运行状态。"))
            } else {
                Err(format!(
                    "{err}\n\n已回滚站点配置，但运行状态恢复存在问题：\n{}",
                    rollback_warnings.join("\n")
                ))
            }
        }
    }
}

fn rollback_error(err: String, warnings: Vec<String>) -> String {
    if warnings.is_empty() {
        format!("{err}\n\n已回滚运行状态。")
    } else {
        format!(
            "{err}\n\n运行状态回滚存在问题：\n{}",
            warnings.join("\n")
        )
    }
}

pub fn start_site_runtime(
    runtime: &SiteRuntime,
    install_root: &Path,
    state: &State,
    store: &SiteStore,
    site_id: &str,
) -> RtResult<Vec<String>> {
    let site = store
        .site(site_id)
        .ok_or_else(|| "站点不存在，可能已被删除".to_string())?;
    if !site.enabled {
        return Err("站点未在配置中启用".to_string());
    }
    let active_version = sites::active_nginx_version(state)
        .ok_or_else(|| "请先在「环境 → Nginx」启用一个已安装的 Nginx 版本".to_string())?;
    let site_ids = all_site_ids(store, store);
    let running_nginx_before = runtime.nginx_running(install_root, state);
    let running_php_before = site_ids
        .iter()
        .filter(|id| runtime.php_status(id).state == ProcessState::Running)
        .cloned()
        .collect::<std::collections::BTreeSet<_>>();
    match apply_runtime_change(
        runtime,
        install_root,
        state,
        store,
        store,
        RuntimeIntent::Start,
        Some(site_id),
        Some(&active_version),
        running_nginx_before,
    ) {
        Ok(warnings) => Ok(warnings),
        Err(err) => {
            let warnings = restore_runtime_baseline(
                runtime,
                install_root,
                state,
                store,
                store,
                Some(&active_version),
                &site_ids,
                running_nginx_before,
                &running_php_before,
            );
            Err(rollback_error(err, warnings))
        }
    }
}

pub fn switch_nginx_version(
    runtime: &SiteRuntime,
    install_root: &Path,
    old_state: &State,
    new_state: &State,
    store: &SiteStore,
) -> RtResult<Vec<String>> {
    let old_version = sites::active_nginx_version(old_state);
    let new_version = sites::active_nginx_version(new_state)
        .ok_or_else(|| "目标 Nginx 版本尚未安装".to_string())?;
    if old_version.as_deref() == Some(new_version.as_str()) {
        return Ok(Vec::new());
    }
    let new_root = sites::installed_runtime_root(new_state, "nginx", &new_version)
        .ok_or_else(|| format!("Nginx 版本 {new_version} 尚未安装"))?;
    let conf_path = sites::nginx_conf_path(&new_root);
    let previous_conf = fs::read(&conf_path).ok();
    if !store.sites.is_empty() {
        let enabled_conf = sites::nginx_enabled_conf_path(install_root);
        if !enabled_conf.exists() {
            if let Some(parent) = enabled_conf.parent() {
                fs::create_dir_all(parent)
                    .map_err(|err| format!("创建 Nginx 配置目录失败：{err}"))?;
            }
            fs::write(
                &enabled_conf,
                sites::generate_enabled_sites_config(install_root, store),
            )
            .map_err(|err| format!("写入 enabled.conf 失败：{err}"))?;
        }
        if let Err(err) = sites::sync_nginx_conf_for_version(install_root, new_state, &new_version) {
            restore_file(&conf_path, previous_conf);
            return Err(format!("同步 Nginx {new_version} 配置失败：{err}"));
        }
        if let Err(err) = sites::validate_nginx_config(&new_root) {
            restore_file(&conf_path, previous_conf);
            return Err(format!("Nginx {new_version} 配置校验失败：\n{err}"));
        }
    }

    let old_running = old_version.as_deref().is_some_and(|version| {
        runtime.nginx_status(install_root, old_state, version).state == ProcessState::Running
    });
    if old_running {
        let old_version = old_version.clone().unwrap_or_default();
        if let Err(err) = runtime.stop_nginx(install_root, old_state, &old_version) {
            restore_file(&conf_path, previous_conf);
            return Err(format!("停止旧 Nginx {old_version} 失败：{err}"));
        }
        if let Err(err) = runtime.start_nginx(install_root, new_state, &new_version) {
            let rollback = runtime.start_nginx(install_root, old_state, &old_version);
            restore_file(&conf_path, previous_conf);
            return Err(match rollback {
                Ok(()) => format!(
                    "启动 Nginx {new_version} 失败：{err}\n\n已恢复原 Nginx {old_version}"
                ),
                Err(rollback_err) => format!(
                    "启动 Nginx {new_version} 失败：{err}\n\n恢复原 Nginx {old_version} 也失败：{rollback_err}"
                ),
            });
        }
    }
    Ok(Vec::new())
}

pub fn start_global_nginx(
    runtime: &SiteRuntime,
    install_root: &Path,
    state: &State,
    store: &SiteStore,
) -> RtResult<Vec<String>> {
    let active_version = sites::active_nginx_version(state)
        .ok_or_else(|| "请先在「环境 → Nginx」启用一个已安装的 Nginx 版本".to_string())?;
    if runtime.nginx_status(install_root, state, &active_version).state == ProcessState::Running {
        return Err(format!("Nginx {active_version} 已在运行"));
    }
    let mut started_pools: Vec<String> = Vec::new();
    for site in store
        .sites
        .iter()
        .filter(|site| site.enabled && site.php.enabled)
    {
        if runtime.php_status(&site.id).state == ProcessState::Running {
            continue;
        }
        if let Err(err) = runtime.start_php(install_root, state, site) {
            for id in started_pools {
                let _ = runtime.stop_php(&id);
            }
            return Err(err);
        }
        started_pools.push(site.id.clone());
    }
    if let Err(err) = runtime.start_nginx(install_root, state, &active_version) {
        for id in started_pools {
            let _ = runtime.stop_php(&id);
        }
        return Err(err);
    }
    Ok(Vec::new())
}

pub fn restart_global_nginx(
    runtime: &SiteRuntime,
    install_root: &Path,
    state: &State,
    store: &SiteStore,
) -> RtResult<Vec<String>> {
    let active_version = sites::active_nginx_version(state)
        .ok_or_else(|| "请先在「环境 → Nginx」启用一个已安装的 Nginx 版本".to_string())?;
    if runtime.nginx_status(install_root, state, &active_version).state != ProcessState::Running {
        return Err(format!("Nginx {active_version} 未运行"));
    }
    let mut started_pools: Vec<String> = Vec::new();
    for site in store
        .sites
        .iter()
        .filter(|site| site.enabled && site.php.enabled)
    {
        if runtime.php_status(&site.id).state == ProcessState::Running {
            continue;
        }
        if let Err(err) = runtime.start_php(install_root, state, site) {
            for id in started_pools {
                let _ = runtime.stop_php(&id);
            }
            return Err(err);
        }
        started_pools.push(site.id.clone());
    }
    if let Err(err) = runtime.stop_nginx(install_root, state, &active_version) {
        for id in started_pools {
            let _ = runtime.stop_php(&id);
        }
        return Err(err);
    }
    if let Err(err) = runtime.start_nginx(install_root, state, &active_version) {
        let retry = runtime.start_nginx(install_root, state, &active_version);
        return match retry {
            Ok(()) => Ok(vec![format!("首次重启失败，已重新启动成功：{err}")]),
            Err(retry_err) => {
                for id in started_pools {
                    let _ = runtime.stop_php(&id);
                }
                Err(format!(
                    "重启 Nginx {active_version} 失败：{err}\n\n再次尝试启动也失败：{retry_err}"
                ))
            }
        };
    }
    Ok(Vec::new())
}

pub fn stop_global_nginx(
    runtime: &SiteRuntime,
    install_root: &Path,
    state: &State,
) -> RtResult<Vec<String>> {
    let active_version = sites::active_nginx_version(state)
        .ok_or_else(|| "请先在「环境 → Nginx」启用一个已安装的 Nginx 版本".to_string())?;
    runtime.stop_nginx(install_root, state, &active_version)?;
    runtime.stop_all_php();
    Ok(Vec::new())
}

fn restore_file(path: &Path, previous: Option<Vec<u8>>) {
    match previous {
        Some(bytes) => {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(path, bytes);
        }
        None => {
            let _ = fs::remove_file(path);
        }
    }
}

fn apply_runtime_change(
    runtime: &SiteRuntime,
    install_root: &Path,
    state: &State,
    before: &SiteStore,
    after: &SiteStore,
    intent: RuntimeIntent,
    target_site: Option<&str>,
    active_version: Option<&str>,
    running_nginx_before: bool,
) -> RtResult<Vec<String>> {
    let mut warnings = Vec::new();
    let target_enabled = target_site
        .and_then(|site_id| after.site(site_id))
        .is_some_and(|site| site.enabled);
    let target_intent = matches!(intent, RuntimeIntent::Start | RuntimeIntent::Restart) && target_enabled;
    if target_intent && active_version.is_none() {
        return Err("请先在「环境 → Nginx」启用一个已安装的 Nginx 版本".to_string());
    }
    let runtime_changed = runtime_changed(before, after);
    let should_reload = running_nginx_before
        && active_version.is_some()
        && (runtime_changed || target_intent);
    let should_start = !running_nginx_before
        && active_version.is_some()
        && target_intent;
    let has_enabled_sites_after = after.sites.iter().any(|site| site.enabled);
    let nginx_runs_after = if running_nginx_before {
        !(should_reload && !has_enabled_sites_after)
    } else {
        should_start
    };

    // 1. Prepare php-cgi pools needed by the new configuration. Pools that
    // will not be used by a running Nginx instance are not started on save.
    for site in after
        .sites
        .iter()
        .filter(|site| site.enabled && site.php.enabled)
    {
        let is_target = target_site == Some(site.id.as_str());
        let before_site = before.site(&site.id);
        let identity_changed = match before_site {
            Some(old) => php_identity(old) != php_identity(site),
            None => true,
        };
        let pool_needs_restart = identity_changed
            || (is_target && matches!(intent, RuntimeIntent::Restart))
            || matches!(
                before_site,
                Some(old) if !old.enabled || !old.php.enabled
            );
        let pool_running = runtime.php_status(&site.id).state == ProcessState::Running;
        if pool_needs_restart {
            if pool_running {
                runtime.stop_php(&site.id)?;
            }
            if nginx_runs_after {
                runtime.start_php(install_root, state, site)?;
            }
        } else if target_intent && nginx_runs_after && !pool_running {
            runtime.start_php(install_root, state, site)?;
        }
    }

    // 2. Schedule pools that are no longer needed. If Nginx is running they
    // stop after the reload, so the old worker never hits a dead backend.
    let mut stop_after_reload = Vec::new();
    for old_site in before.sites.iter().filter(|site| site.php.enabled) {
        let after_site = after.site(&old_site.id);
        let still_active_php = after_site.is_some_and(|site| {
            site.enabled
                && site.php.enabled
                && php_identity(site) == php_identity(old_site)
        });
        if still_active_php {
            continue;
        }
        if let Some(new_site) = after_site {
            if new_site.enabled
                && new_site.php.enabled
                && php_identity(new_site) != php_identity(old_site)
            {
                // The old pool was replaced in step 1; do not stop the new one
                // after reload.
                continue;
            }
        }
        if should_reload {
            stop_after_reload.push(old_site.id.clone());
        } else if runtime.php_status(&old_site.id).state == ProcessState::Running {
            runtime.stop_php(&old_site.id)?;
        }
    }

    // 3. Reload/start the single global Nginx instance, or stop it once the
    // last enabled site has left so no idle master lingers without a global
    // stop entry.
    if should_reload || should_start {
        let version = active_version.unwrap_or_default();
        if !has_enabled_sites_after && should_reload {
            runtime.stop_nginx(install_root, state, version)?;
        } else if should_reload {
            runtime.reload_nginx(install_root, state, version)?;
        } else {
            runtime.start_nginx(install_root, state, version)?;
        }
    }

    // 4. Now the running config no longer references these sites.
    for site_id in stop_after_reload {
        if let Err(err) = runtime.stop_php(&site_id) {
            warnings.push(format!("停止站点 {site_id} 的 php-cgi 失败：{err}"));
        }
    }
    Ok(warnings)
}

fn restore_runtime_baseline(
    runtime: &SiteRuntime,
    install_root: &Path,
    state: &State,
    before: &SiteStore,
    after: &SiteStore,
    active_version: Option<&str>,
    site_ids: &std::collections::BTreeSet<String>,
    running_nginx_before: bool,
    running_php_before: &std::collections::BTreeSet<String>,
) -> Vec<String> {
    let mut warnings = Vec::new();

    // Restore php-cgi pools first so a restarted Nginx has backends ready.
    for site_id in site_ids {
        let was_running = running_php_before.contains(site_id);
        let is_running = runtime.php_status(site_id).state == ProcessState::Running;
        let before_site = before.site(site_id);
        let after_site = after.site(site_id);
        let php_changed = match (before_site, after_site) {
            (Some(old), Some(new)) => php_identity(old) != php_identity(new),
            _ => false,
        };
        if was_running {
            if !is_running {
                if let Some(site) = before_site.filter(|site| site.php.enabled) {
                    if let Err(err) = runtime.start_php(install_root, state, site) {
                        warnings.push(format!("恢复站点 {site_id} 的 php-cgi 失败：{err}"));
                    }
                }
            } else if php_changed {
                let _ = runtime.stop_php(site_id);
                if let Some(site) = before_site.filter(|site| site.php.enabled) {
                    if let Err(err) = runtime.start_php(install_root, state, site) {
                        warnings.push(format!("恢复站点 {site_id} 的 php-cgi 失败：{err}"));
                    }
                }
            }
        } else if is_running {
            if let Err(err) = runtime.stop_php(site_id) {
                warnings.push(format!("停止新增的 php-cgi（{site_id}）失败：{err}"));
            }
        }
    }

    // Restore the single global Nginx instance using the restored on-disk
    // configuration.
    if let Some(version) = active_version {
        let is_running = runtime.nginx_status(install_root, state, version).state
            == ProcessState::Running;
        if running_nginx_before {
            let result = if is_running {
                runtime.reload_nginx(install_root, state, version)
            } else {
                runtime.start_nginx(install_root, state, version)
            };
            if let Err(err) = result {
                warnings.push(format!("恢复 Nginx {version} 运行状态失败：{err}"));
            }
        } else if is_running {
            if let Err(err) = runtime.stop_nginx(install_root, state, version) {
                warnings.push(format!("停止新增的 Nginx {version} 失败：{err}"));
            }
        }
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "devhub-site-runtime-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn static_site(id: &str, root: &str, port: u16) -> Site {
        Site {
            id: id.into(),
            name: id.into(),
            enabled: true,
            domains: vec![format!("{id}.test")],
            listen: sites::SiteListen {
                address: "127.0.0.1".into(),
                port,
            },
            root: root.into(),
            index: vec!["index.html".into()],
            php: sites::SitePhp {
                enabled: false,
                version: None,
                fastcgi_address: "127.0.0.1".into(),
                fastcgi_port: None,
                config: Default::default(),
            },
        }
    }

    #[test]
    fn derive_intent_matches_site_operations() {
        let dir = temp_dir("intent");
        let root = dir.to_string_lossy().to_string();
        let mut before = SiteStore::empty();
        let mut site = static_site("site-cccc3333", &root, 8103);
        site.enabled = false;
        before.sites.push(site);
        let mut after = before.clone();
        after.sites[0].enabled = true;
        let (intent, _) = derive_intent(&before, &after, None, None);
        assert_eq!(intent, RuntimeIntent::Save);
        let (intent, target) = derive_intent(
            &before,
            &after,
            None,
            Some("site-cccc3333"),
        );
        assert_eq!(intent, RuntimeIntent::Start);
        assert_eq!(target.as_deref(), Some("site-cccc3333"));
        let (intent, target) = derive_intent(&after, &before, None, None);
        assert_eq!(intent, RuntimeIntent::Stop);
        assert_eq!(target.as_deref(), Some("site-cccc3333"));
        let (intent, target) = derive_intent(&after, &after, Some("site-cccc3333"), None);
        assert_eq!(intent, RuntimeIntent::Restart);
        assert_eq!(target.as_deref(), Some("site-cccc3333"));
        let (intent, _) = derive_intent(&after, &SiteStore::empty(), None, None);
        assert_eq!(intent, RuntimeIntent::Delete);
        let (intent, _) = derive_intent(&after, &after, None, None);
        assert_eq!(intent, RuntimeIntent::Save);
        let mut new_store = SiteStore::empty();
        new_store.sites.push(static_site(
            "site-dddd4444",
            &root,
            8104,
        ));
        let (intent, _) = derive_intent(&SiteStore::empty(), &new_store, None, None);
        assert_eq!(intent, RuntimeIntent::Save);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn disabled_site_edits_do_not_trigger_nginx_runtime_change() {
        let dir = temp_dir("runtime-change");
        let root = dir.to_string_lossy().to_string();
        let mut before = SiteStore::empty();
        let mut site = static_site("site-eeee5555", &root, 8105);
        site.enabled = false;
        before.sites.push(site);
        let mut after = before.clone();
        after.sites[0].name = "renamed".into();
        assert!(!runtime_changed(&before, &after));
        after.sites[0].enabled = true;
        assert!(runtime_changed(&before, &after));
        let mut changed_root = after.clone();
        changed_root.sites[0].root = dir.join("other").to_string_lossy().to_string();
        assert!(runtime_changed(&after, &changed_root));
        assert!(!runtime_changed(&after, &after));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_log_tail_and_normalizes_windows_paths() {
        let dir = temp_dir("tail");
        let log = dir.join("app.log");
        fs::write(&log, "0123456789abcdef").unwrap();
        assert_eq!(read_log_tail(&log, 6), "abcdef");
        assert_eq!(read_log_tail(&dir.join("missing.log"), 6), "");
        let normalized =
            normalize_windows_path(Path::new(r"\\?\E:\NewEnv\Versions\Nginx.EXE"));
        assert_eq!(normalized, r"e:\newenv\versions\nginx.exe");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn finds_processes_under_executable_root() {
        let exe = std::env::current_exe().unwrap();
        let root = exe.parent().unwrap();
        let pids = processes_using_executable_root(root);
        assert!(pids.contains(&std::process::id()));
        assert!(!processes_blocking_uninstall(root).contains(&std::process::id()));
        let empty = temp_dir("empty-root");
        assert!(processes_using_executable_root(&empty).is_empty());
        fs::remove_dir_all(empty).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn job_object_terminates_managed_process() {
        let dir = temp_dir("job");
        let log = dir.join("cmd.log");
        let comspec = std::env::var("ComSpec")
            .unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".to_string());
        let args = vec![
            "/C".to_string(),
            "ping -n 30 127.0.0.1 >nul".to_string(),
        ];
        let mut process =
            spawn_managed(Path::new(&comspec), &args, &dir, &log, &[]).unwrap();
        let pid = process.pid;
        assert!(process_alive(pid));
        assert!(process_matches_executable(pid, Path::new(&comspec)));
        process.terminate().unwrap();
        assert!(!process_alive(pid));
        fs::remove_dir_all(&dir).unwrap();
    }
}

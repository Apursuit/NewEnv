use crate::site_runtime::{
    append_log_header, read_log_tail, rotate_log_if_needed, spawn_managed, ManagedProcess,
};
use crate::state::{InstalledRuntime, State};
use std::{
    collections::BTreeSet,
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

const START_TIMEOUT: Duration = Duration::from_secs(30);
const STOP_TIMEOUT: Duration = Duration::from_secs(8);
const POLL_INTERVAL: Duration = Duration::from_millis(200);
const LOG_TAIL_BYTES: usize = 8 * 1024;

type TomcatResult<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TomcatState {
    Stopped,
    Starting,
    Running,
    Error,
}

impl TomcatState {
    pub fn label(self) -> &'static str {
        match self {
            TomcatState::Stopped => "已停止",
            TomcatState::Starting => "启动中",
            TomcatState::Running => "运行中",
            TomcatState::Error => "异常",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TomcatStatus {
    pub version: Option<String>,
    pub state: TomcatState,
    pub java_version: Option<String>,
    pub java_requirement: String,
    pub java_error: Option<String>,
    pub http_port: Option<u16>,
    pub shutdown_port: Option<u16>,
    pub ports_error: Option<String>,
    pub last_error: Option<String>,
    pub has_process: bool,
}

#[derive(Debug, Clone)]
pub struct TomcatJavaStatus {
    pub java_version: Option<String>,
    pub requirement: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TomcatPorts {
    pub http_port: u16,
    pub shutdown_port: u16,
    pub connector_ports: Vec<u16>,
}

pub fn console_log_path(tomcat_root: &Path) -> PathBuf {
    tomcat_root.join("logs").join("newenv-console.log")
}

pub fn active_tomcat_root(state: &State) -> Option<PathBuf> {
    active_tomcat_entry(state).map(|entry| entry.path.clone())
}

#[derive(Clone)]
pub struct TomcatRuntime {
    inner: Arc<Mutex<TomcatInner>>,
    dirty: Arc<AtomicBool>,
}

impl Default for TomcatRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl TomcatRuntime {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(TomcatInner::default())),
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
                        inner.state = TomcatState::Error;
                        inner.last_error = Some(format!("Tomcat 进程意外退出（{status}）"));
                    }
                    false
                }
                Err(_) => {
                    inner.process = None;
                    false
                }
            },
            None => false,
        };
        alive
    }

    pub fn status(&self, state: &State) -> TomcatStatus {
        let active_tomcat = active_tomcat_entry(state);
        let version = active_tomcat.map(|entry| entry.version.clone());
        let active_java = active_java_entry(state);
        let java_version = active_java.map(|entry| entry.version.clone());
        let java_status = match version.as_deref() {
            Some(version) => tomcat_java_status(state, version),
            None => TomcatJavaStatus {
                java_version: java_version.clone(),
                requirement: String::new(),
                error: None,
            },
        };
        let (http_port, shutdown_port, ports_error) = match active_tomcat {
            Some(entry) => match read_tomcat_ports(&entry.path) {
                Ok(ports) => (Some(ports.http_port), Some(ports.shutdown_port), None),
                Err(err) => (None, None, Some(err)),
            },
            None => (None, None, None),
        };

        let mut changed = false;
        let (runtime_state, last_error, has_process) = {
            let mut inner = self.lock();
            if let Some(process) = inner.process.as_mut() {
                match process.poll() {
                    Ok(Some(status)) => {
                        let root = inner
                            .tomcat_root
                            .clone()
                            .unwrap_or_else(|| PathBuf::from("."));
                        let log = console_log_path(&root);
                        let exit_note = if status.success() {
                            "Tomcat 进程已退出".to_string()
                        } else {
                            format!("Tomcat 进程已退出（{status}）{}", log_tail(&log))
                        };
                        inner.process = None;
                        if inner.state != TomcatState::Error {
                            inner.state = TomcatState::Error;
                            inner.last_error = Some(exit_note);
                        }
                        changed = true;
                    }
                    Ok(None) => {}
                    Err(err) => {
                        inner.process = None;
                        inner.state = TomcatState::Error;
                        inner.last_error = Some(format!("检查 Tomcat 进程失败：{err}"));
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
        TomcatStatus {
            version,
            state: runtime_state,
            java_version: java_status.java_version,
            java_requirement: java_status.requirement,
            java_error: java_status.error,
            http_port,
            shutdown_port,
            ports_error,
            last_error,
            has_process,
        }
    }

    pub fn start(&self, state: &State) -> TomcatResult<()> {
        let entry = active_tomcat_entry(state)
            .ok_or_else(|| "请先在「环境 → Tomcat」启用一个 Tomcat 版本".to_string())?;
        let version = entry.version.clone();
        let root = entry.path.clone();
        let (java_version, java_root, _requirement) = resolve_java(state, &version)?;
        let ports = read_tomcat_ports(&root)?;
        let mut checked_ports = BTreeSet::new();
        checked_ports.insert(ports.shutdown_port);
        checked_ports.insert(ports.http_port);
        for port in &ports.connector_ports {
            checked_ports.insert(*port);
        }
        for port in checked_ports {
            if !port_available(port) {
                return Err(format!(
                    "Tomcat 端口 {port} 已被占用，请检查 conf/server.xml 或关闭占用端口的程序"
                ));
            }
        }
        let batch = root.join("bin").join("catalina.bat");
        if !batch.is_file() {
            return Err(format!(
                "未找到 Tomcat 启动脚本：{}",
                batch.display()
            ));
        }
        let cmd = cmd_exe();
        if !cmd.is_file() {
            return Err(format!("未找到 cmd.exe：{}", cmd.display()));
        }
        let log_path = console_log_path(&root);
        if let Some(parent) = log_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("创建 Tomcat 日志目录失败：{err}"))?;
        }
        rotate_log_if_needed(&log_path);
        append_log_header(
            &log_path,
            &format!("starting Tomcat {version} with Java {java_version}"),
        );
        let root_text = root.to_string_lossy().to_string();
        let java_text = java_root.to_string_lossy().to_string();
        let envs = vec![
            ("CATALINA_HOME", root_text.clone()),
            ("CATALINA_BASE", root_text),
            ("JAVA_HOME", java_text.clone()),
            ("JRE_HOME", java_text),
        ];
        let args = vec![
            "/C".to_string(),
            "call".to_string(),
            batch.to_string_lossy().to_string(),
            "run".to_string(),
        ];

        let mut inner = self.lock();
        if inner.process.is_some() {
            let alive = match inner.process.as_mut() {
                Some(process) => matches!(process.poll(), Ok(None)),
                None => false,
            };
            if alive {
                return Err("Tomcat 已在运行或正在启动".to_string());
            }
            inner.process = None;
        }
        inner.generation = inner.generation.wrapping_add(1);
        let generation = inner.generation;
        let mut process = match spawn_managed(&cmd, &args, &root, &log_path, &envs) {
            Ok(process) => process,
            Err(err) => {
                inner.state = TomcatState::Error;
                inner.version = Some(version);
                inner.last_error = Some(format!("启动 Tomcat 失败：{err}"));
                drop(inner);
                self.mark_dirty();
                return Err(err);
            }
        };
        let _ = process.poll();
        inner.process = Some(process);
        inner.version = Some(version);
        inner.state = TomcatState::Starting;
        inner.last_error = None;
        inner.tomcat_root = Some(root.clone());
        inner.java_root = Some(java_root);
        inner.shutdown_port = Some(ports.shutdown_port);
        drop(inner);
        self.mark_dirty();

        let runtime = self.clone();
        let log_path = log_path.clone();
        let root_clone = root.clone();
        let http_port = ports.http_port;
        thread::spawn(move || {
            runtime.wait_started(generation, http_port, log_path, root_clone);
        });
        Ok(())
    }

    pub fn stop(&self, _state: &State) -> TomcatResult<()> {
        let (mut process, root, java_root, shutdown_port) = {
            let mut inner = self.lock();
            inner.generation = inner.generation.wrapping_add(1);
            let Some(process) = inner.process.take() else {
                inner.state = TomcatState::Stopped;
                inner.last_error = None;
                return Ok(());
            };
            (
                process,
                inner.tomcat_root.clone(),
                inner.java_root.clone(),
                inner.shutdown_port,
            )
        };
        let exited_early = matches!(process.poll(), Ok(Some(_)));
        if !exited_early {
            if let (Some(root), Some(java_root), Some(shutdown_port)) =
                (root.as_ref(), java_root.as_ref(), shutdown_port)
            {
                let shutdown = root.join("bin").join("shutdown.bat");
                if shutdown.is_file() {
                    let _ = run_tomcat_batch(&shutdown, root, java_root);
                }
                let _ = shutdown_port;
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
        }
        let mut inner = self.lock();
        inner.process = None;
        inner.state = TomcatState::Stopped;
        inner.last_error = None;
        drop(inner);
        self.mark_dirty();
        Ok(())
    }

    pub fn restart(&self, state: &State) -> TomcatResult<()> {
        let status = self.status(state);
        if !status.has_process && status.state != TomcatState::Running {
            return Err("Tomcat 未运行".to_string());
        }
        self.stop(state)?;
        self.start(state)
    }

    fn wait_started(
        &self,
        generation: u64,
        http_port: u16,
        log_path: PathBuf,
        root: PathBuf,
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
                            inner.state = TomcatState::Error;
                            inner.last_error = Some(format!(
                                "Tomcat 启动失败（{status}）{}",
                                log_tail(&log_path)
                            ));
                            changed = true;
                            finished = true;
                        }
                        Ok(None) => {}
                        Err(err) => {
                            inner.process = None;
                            inner.state = TomcatState::Error;
                            inner.last_error =
                                Some(format!("检查 Tomcat 进程失败：{err}"));
                            changed = true;
                            finished = true;
                        }
                    }
                } else {
                    return;
                }
                if !finished && port_listening(http_port) {
                    inner.state = TomcatState::Running;
                    inner.last_error = None;
                    changed = true;
                    finished = true;
                }
                if !finished && Instant::now() >= deadline {
                    if let Some(mut process) = inner.process.take() {
                        let _ = process.terminate();
                    }
                    let _ = root;
                    inner.state = TomcatState::Error;
                    inner.last_error = Some(format!(
                        "等待 Tomcat HTTP 端口 {http_port} 监听超时{}",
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

    fn lock(&self) -> std::sync::MutexGuard<'_, TomcatInner> {
        self.inner.lock().unwrap_or_else(|err| err.into_inner())
    }

    fn mark_dirty(&self) {
        self.dirty.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct TomcatInner {
    process: Option<ManagedProcess>,
    version: Option<String>,
    state: TomcatState,
    last_error: Option<String>,
    tomcat_root: Option<PathBuf>,
    java_root: Option<PathBuf>,
    shutdown_port: Option<u16>,
    generation: u64,
}

impl Default for TomcatState {
    fn default() -> Self {
        TomcatState::Stopped
    }
}

fn cmd_exe() -> PathBuf {
    if let Some(value) = std::env::var_os("ComSpec") {
        let path = PathBuf::from(value);
        if path.is_file() {
            return path;
        }
    }
    let system_root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    system_root.join("System32").join("cmd.exe")
}

fn run_tomcat_batch(batch: &Path, root: &Path, java_root: &Path) -> Result<(), String> {
    let root_text = root.to_string_lossy().to_string();
    let java_text = java_root.to_string_lossy().to_string();
    let mut command = Command::new(cmd_exe());
    command
        .current_dir(root)
        .args([
            "/C",
            "call",
            &batch.to_string_lossy(),
        ])
        .env("CATALINA_HOME", &root_text)
        .env("CATALINA_BASE", &root_text)
        .env("JAVA_HOME", &java_text)
        .env("JRE_HOME", &java_text)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        command.creation_flags(0x0800_0000);
    }
    command
        .output()
        .map(|_| ())
        .map_err(|err| format!("执行 {} 失败：{err}", batch.display()))
}

fn log_tail(path: &Path) -> String {
    let tail = read_log_tail(path, LOG_TAIL_BYTES);
    if tail.is_empty() {
        String::new()
    } else {
        format!("\n日志尾部（{}）：\n{tail}", path.display())
    }
}

fn port_listening(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok()
}

fn port_available(port: u16) -> bool {
    if port_listening(port) {
        return false;
    }
    let any = TcpListener::bind(("0.0.0.0", port)).is_ok();
    let local = TcpListener::bind(("127.0.0.1", port)).is_ok();
    any && local
}

fn active_tomcat_entry(state: &State) -> Option<&InstalledRuntime> {
    let key = state.active.get("tomcat")?;
    state.installed.iter().find(|entry| {
        entry.runtime == "tomcat" && entry.version == key.version && entry.variant == key.variant
    })
}

fn active_java_entry(state: &State) -> Option<&InstalledRuntime> {
    let key = state.active.get("java")?;
    state
        .installed
        .iter()
        .find(|entry| entry.runtime == "java" && entry.version == key.version && entry.variant == key.variant)
}

pub fn tomcat_java_status(state: &State, tomcat_version: &str) -> TomcatJavaStatus {
    let requirement = requirement_for(tomcat_version)
        .map(|(_, _, text)| text)
        .unwrap_or_else(|err| err);
    let java_version = active_java_entry(state).map(|entry| entry.version.clone());
    match resolve_java(state, tomcat_version) {
        Ok((version, _root, requirement)) => TomcatJavaStatus {
            java_version: Some(version),
            requirement,
            error: None,
        },
        Err(err) => TomcatJavaStatus {
            java_version,
            requirement,
            error: Some(err),
        },
    }
}

fn resolve_java(
    state: &State,
    tomcat_version: &str,
) -> TomcatResult<(String, PathBuf, String)> {
    let (min_java, max_java, requirement) =
        requirement_for(tomcat_version).map_err(|err| err)?;
    let key = state
        .active
        .get("java")
        .ok_or_else(|| "请先在「环境 → Java」启用一个 Java 版本".to_string())?;
    let entry = state.installed.iter().find(|entry| {
        entry.runtime == "java" && entry.version == key.version && entry.variant == key.variant
    });
    let entry = entry.ok_or_else(|| {
        format!(
            "当前启用的 Java {} 未安装，请重新启用一个已安装的 Java 版本",
            key.version
        )
    })?;
    let java_root = entry.path.clone();
    if !java_root.join("bin").join("java.exe").is_file() {
        return Err(format!(
            "Java {} 缺少 bin\\java.exe：{}",
            entry.version,
            java_root.display()
        ));
    }
    let java_major = parse_java_major(&entry.version).ok_or_else(|| {
        format!("无法识别 Java 版本号：{}", entry.version)
    })?;
    if java_major < min_java || max_java.is_some_and(|max| java_major > max) {
        return Err(format!(
            "Tomcat {tomcat_version} 需要 {requirement}，当前启用的是 Java {}",
            entry.version
        ));
    }
    Ok((entry.version.clone(), java_root, requirement))
}

fn requirement_for(tomcat_version: &str) -> TomcatResult<(u32, Option<u32>, String)> {
    let (major, minor) = parse_tomcat_version(tomcat_version)
        .ok_or_else(|| format!("无法识别 Tomcat 版本号：{tomcat_version}"))?;
    let (min, max, text) = match (major, minor) {
        (11, _) => (17, None, "Java 17+"),
        (10, m) if m >= 1 => (11, None, "Java 11+"),
        (10, _) => (8, None, "Java 8+"),
        (9, _) => (8, None, "Java 8+"),
        (8, _) => (7, None, "Java 7+（NewEnv 受管 Java 8 起）"),
        (7, _) => (6, Some(8), "Java 6–8（NewEnv 使用 Java 8）"),
        (6, _) => (5, Some(8), "Java 5–8（NewEnv 使用 Java 8）"),
        (5, _) => (4, Some(8), "Java 1.4–8（NewEnv 使用 Java 8）"),
        _ => {
            return Err(format!(
                "暂不支持 Tomcat {tomcat_version} 的 Java 兼容性检查"
            ));
        }
    };
    Ok((min, max, text.to_string()))
}

fn parse_tomcat_version(version: &str) -> Option<(u32, u32)> {
    let mut parts = version.split('.');
    let major = leading_number(parts.next()?)?;
    let minor = parts.next().and_then(leading_number).unwrap_or(0);
    Some((major, minor))
}

pub fn parse_java_major(version: &str) -> Option<u32> {
    let trimmed = version.trim();
    if let Some(rest) = trimmed.strip_prefix("1.") {
        return leading_number(rest);
    }
    leading_number(trimmed)
}

fn leading_number(text: &str) -> Option<u32> {
    let digits = text
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

pub fn read_tomcat_ports(tomcat_root: &Path) -> TomcatResult<TomcatPorts> {
    let path = tomcat_root.join("conf").join("server.xml");
    let text = fs::read_to_string(&path)
        .map_err(|err| format!("读取 Tomcat server.xml 失败（{}）：{err}", path.display()))?;
    parse_tomcat_ports(&text)
}

fn parse_tomcat_ports(text: &str) -> TomcatResult<TomcatPorts> {
    let cleaned = strip_xml_comments(text);
    let shutdown_port = find_tags(&cleaned, "<server")
        .next()
        .and_then(|tag| attribute(&tag, "port"))
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(8005);
    let mut connector_ports = Vec::new();
    let mut http_port = None;
    for tag in find_tags(&cleaned, "<connector") {
        let Some(port) = attribute(&tag, "port").and_then(|value| value.parse::<u16>().ok()) else {
            continue;
        };
        if port == 0 {
            continue;
        }
        connector_ports.push(port);
        let protocol = attribute(&tag, "protocol")
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !protocol.contains("ajp") && http_port.is_none() {
            http_port = Some(port);
        }
    }
    let http_port = http_port.ok_or_else(|| {
        "未在 conf/server.xml 中找到可用的 HTTP Connector（只读检测，不修改该文件）".to_string()
    })?;
    connector_ports.sort_unstable();
    connector_ports.dedup();
    Ok(TomcatPorts {
        http_port,
        shutdown_port,
        connector_ports,
    })
}

fn strip_xml_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 4..];
        if let Some(end) = after.find("-->") {
            out.push(' ');
            rest = &after[end + 3..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn find_tags<'a>(text: &'a str, needle: &str) -> impl Iterator<Item = String> + 'a {
    let lowercase = text.to_ascii_lowercase();
    let mut positions = Vec::new();
    let mut offset = 0;
    while let Some(found) = lowercase[offset..].find(needle) {
        let start = offset + found;
        positions.push(start);
        offset = start + needle.len();
    }
    positions.into_iter().filter_map(move |start| {
        let end = text[start..].find('>')? + start;
        Some(text[start..=end].to_string())
    })
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'<' || bytes[i] == b'/' || bytes[i] == b'>') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
            && bytes[i] != b'>'
        {
            i += 1;
        }
        let attr_name = &tag[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let quote = bytes[i];
        if quote != b'"' && quote != b'\'' {
            continue;
        }
        i += 1;
        let value_start = i;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        let value = &tag[value_start..i];
        if attr_name.eq_ignore_ascii_case(name) {
            return Some(value.to_string());
        }
        if i < bytes.len() {
            i += 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tomcat_ports_from_server_xml() {
        let xml = r#"
<Server port="8005" shutdown="SHUTDOWN">
  <!-- <Connector port="9999" protocol="HTTP/1.1" /> -->
  <Service name="Catalina">
    <Connector port="8080" protocol="HTTP/1.1" connectionTimeout="20000" />
    <Connector port="8009" protocol="AJP/1.3" redirectPort="8443" />
  </Service>
</Server>
"#;
        let ports = parse_tomcat_ports(xml).unwrap();
        assert_eq!(ports.shutdown_port, 8005);
        assert_eq!(ports.http_port, 8080);
        assert_eq!(ports.connector_ports, vec![8009, 8080]);
    }

    #[test]
    fn compatibility_checks_java_major() {
        assert_eq!(parse_java_major("8u514-b01"), Some(8));
        assert_eq!(parse_java_major("1.8.0_202"), Some(8));
        assert_eq!(parse_java_major("17.0.21.1+2"), Some(17));
        assert_eq!(parse_java_major("25.0.5.1+2"), Some(25));
        assert_eq!(parse_tomcat_version("10.1.63"), Some((10, 1)));
        assert_eq!(parse_tomcat_version("11.0.30"), Some((11, 0)));
        assert!(requirement_for("11.0.30").is_ok());
        assert_eq!(requirement_for("10.1.63").unwrap().0, 11);
        assert_eq!(requirement_for("10.0.27").unwrap().0, 8);
    }
}

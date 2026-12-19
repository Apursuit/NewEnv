//! Windows PostgreSQL binaries. Only the data directory selected by DevHub is managed.
use super::{
    MariaDbConfig, MariaDbPaths as Paths, MariaDbRuntime as Runtime, MariaDbState as Phase,
    MariaDbStatus, MariaDbUser, config_dir, data_dir, error_log_path, generate_password,
    load_user_passwords, port_available, save_user_passwords, settings_path,
    user_password_store_path,
};
use crate::{site_runtime::process_matches_executable, state::State, util};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    version: String,
    port: u16,
    bind_address: String,
    postgres_password: String,
}

fn load(p: &Paths) -> Result<Config> {
    let path = settings_path(p);
    let config: Option<Config> =
        util::optional(util::read_json(&path)).map_err(|_| "无法读取 postgresql.json")?;
    let Some(c) = config else {
        if !empty(&data_dir(p))? {
            return Err("缺少该版本的 postgresql.json".into());
        }
        return Ok(Config {
            version: p.version.clone(),
            port: 5432,
            bind_address: "127.0.0.1".into(),
            postgres_password: String::new(),
        });
    };
    if c.version != p.version {
        return Err("实例版本不匹配".into());
    }
    if c.port == 0
        || !matches!(c.bind_address.as_str(), "127.0.0.1" | "0.0.0.0")
        || c.postgres_password.is_empty()
        || c.postgres_password.chars().any(char::is_control)
    {
        return Err("请检查 postgresql.json".into());
    }
    Ok(c)
}
impl Config {
    fn view(&self) -> MariaDbConfig {
        MariaDbConfig {
            port: self.port,
            bind_address: self.bind_address.clone(),
            root_password: self.postgres_password.clone(),
        }
    }
    fn save(&self, p: &Paths) -> Result<()> {
        util::write_json_atomic(&settings_path(p), self).map_err(err)
    }
}

pub(super) fn settings(p: &Paths) -> Result<MariaDbConfig> {
    Ok(load(p)?.view())
}

fn empty(dir: &Path) -> Result<bool> {
    if !dir.try_exists().map_err(err)? {
        return Ok(true);
    }
    Ok(fs::read_dir(dir)
        .map_err(err)?
        .next()
        .transpose()
        .map_err(err)?
        .is_none())
}

fn validate(dir: &Path, p: &Paths) -> Result<()> {
    let major =
        fs::read_to_string(dir.join("PG_VERSION")).map_err(|_| "数据目录缺少 PG_VERSION")?;
    if Some(major.trim()) != p.version.split('.').next() {
        return Err("数据目录版本不匹配".into());
    }
    for file in ["global/pg_control", "postgresql.conf", "pg_hba.conf"] {
        if !dir.join(file).is_file() {
            return Err(format!("数据目录缺少 {file}"));
        }
    }
    Ok(())
}

pub(super) fn configure(p: &Paths, port: u16, bind: &str) -> Result<MariaDbConfig> {
    if p.version.is_empty() {
        return Err("请先启用 PostgreSQL".into());
    }
    let _guard = util::lock(&settings_path(p)).map_err(err)?;
    let mut c = load(p)?;
    if c.port != port && !port_available(port) {
        return Err(format!("端口 {port} 已被占用"));
    }
    if !empty(&data_dir(p))? {
        validate(&data_dir(p), p)?
    }
    if c.postgres_password.is_empty() {
        c.postgres_password = generate_password()
    }
    c.port = port;
    c.bind_address = bind.into();
    c.save(p)?;
    Ok(c.view())
}

// Preserve user rules and their ordering. Only replace our own delimited block.
fn block(path: &Path, body: &str) -> Result<()> {
    const BEGIN: &str = "# BEGIN DevHub";
    const END: &str = "# END DevHub";
    let old = fs::read_to_string(path).map_err(err)?;
    let mut next = String::new();
    let mut inside = false;
    for line in old.split_inclusive('\n') {
        match line.trim() {
            BEGIN if !inside => inside = true,
            END if inside => inside = false,
            BEGIN | END => return Err("配置文件中的 DevHub 标记不完整".into()),
            _ if !inside => next.push_str(line),
            _ => (),
        }
    }
    if inside {
        return Err("配置文件中的 DevHub 标记不完整".into());
    }
    if !next.ends_with('\n') {
        next.push('\n')
    }
    if !body.is_empty() {
        next.push_str(&format!("{BEGIN}\n{body}\n{END}\n"))
    }
    if old != next {
        util::replace(path, next.as_bytes()).map_err(err)?
    }
    Ok(())
}

fn command(root: &Path, tool: &str) -> Command {
    let mut cmd = Command::new(root.join("bin").join(format!("{tool}.exe")));
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().to_ascii_uppercase().starts_with("PG") {
            cmd.env_remove(key);
        }
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

struct Secret(PathBuf);
impl Drop for Secret {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn secret(p: &Paths, content: &str) -> Result<Secret> {
    let path = config_dir(p).join(format!(".pg-{}.tmp", generate_password()));
    let mut file = fs::File::create_new(&path).map_err(err)?;
    let temp = Secret(path);
    let result = writeln!(file, "{content}");
    drop(file);
    result.map_err(err)?;
    Ok(temp)
}

fn initialize(root: &Path, p: &Paths, c: &Config) -> Result<()> {
    let dir = data_dir(p);
    if !empty(&dir)? {
        return validate(&dir, p);
    }
    let parent = dir.parent().ok_or("数据目录无效")?;
    fs::create_dir_all(parent).map_err(err)?;
    let staging = parent.join(format!(".init-{}-{}", p.version, generate_password()));
    let pw = secret(p, &c.postgres_password)?;
    let output = command(root, "initdb")
        .arg("-D")
        .arg(&staging)
        .args([
            "-U",
            "postgres",
            "--encoding=UTF8",
            "--locale=C",
            "--auth=scram-sha-256",
            "--pwfile",
        ])
        .arg(&pw.0)
        .stderr(Stdio::piped())
        .output()
        .map_err(err)?;
    drop(pw);
    if !output.status.success() {
        if let Ok(mut log) = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(error_log_path(p))
        {
            let _ = log.write_all(&output.stderr);
        }
        return Err("初始化失败，请查看 error.log".into());
    }
    validate(&staging, p)?;
    if dir.try_exists().map_err(err)? {
        fs::remove_dir(&dir).map_err(err)?
    }
    fs::rename(staging, dir).map_err(err)
}

fn live(root: &Path, p: &Paths) -> Option<(u32, u16)> {
    let bytes = fs::read(data_dir(p).join("postmaster.pid")).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.lines();
    let pid = lines.next()?.trim().parse().ok()?;
    let directory = lines.next()?;
    if !directory.contains(char::REPLACEMENT_CHARACTER)
        && fs::canonicalize(directory).ok()? != fs::canonicalize(data_dir(p)).ok()?
    {
        return None;
    }
    let started = lines.next()?.trim().parse::<u64>().ok()?;
    let port = lines.next()?.trim().parse().ok()?;
    // Reject stale PID files even if Windows reused the PID for this binary.
    #[cfg(windows)]
    {
        let filetime = crate::site_runtime::process_creation_time(pid)?;
        let created = (filetime / 10_000_000).checked_sub(11_644_473_600)?;
        if created.abs_diff(started) > 60 {
            return None;
        }
    }
    process_matches_executable(pid, &root.join("bin/postgres.exe")).then_some((pid, port))
}

pub(crate) fn operation_lock(root: &Path) -> PathBuf {
    root.join("config/postgresql/instance")
}

pub(crate) fn check_switch(root: &Path, state: &State) -> crate::error::Result<()> {
    let p = Paths::postgres(root, state);
    if p.entry(state)
        .is_some_and(|entry| live(&entry.path, &p).is_some())
    {
        return Err(crate::error::DevHubError::Blocked(
            "请先停止 PostgreSQL".into(),
        ));
    }
    Ok(())
}

fn stop(root: &Path, p: &Paths) -> Result<()> {
    if live(root, p).is_none() {
        return Err("未找到运行中的 PostgreSQL".into());
    }
    let status = command(root, "pg_ctl")
        .args(["stop", "-m", "fast", "-w", "-t", "60", "-D"])
        .arg(data_dir(p))
        .status()
        .map_err(err)?;
    if !status.success() || live(root, p).is_some() {
        return Err("停止 PostgreSQL 失败".into());
    }
    Ok(())
}

fn start(rt: &Runtime, root: &Path, p: &Paths) -> Result<()> {
    for f in [
        "bin/postgres.exe",
        "bin/initdb.exe",
        "bin/pg_ctl.exe",
        "bin/pg_isready.exe",
        "bin/psql.exe",
        "share/postgres.bki",
    ] {
        if !root.join(f).is_file() {
            return Err(format!("安装目录缺少 {f}"));
        }
    }
    let _guard = util::lock(&settings_path(p)).map_err(err)?;
    let mut c = load(p)?;
    let dir = data_dir(p);
    if live(root, p).is_some() {
        return Err("PostgreSQL 已在运行".into());
    }
    if dir.join("postmaster.pid").is_file() {
        let running = command(root, "pg_ctl")
            .args(["status", "-D"])
            .arg(&dir)
            .status()
            .map_err(err)?;
        if running.success() {
            return Err("请检查 postmaster.pid 对应的进程".into());
        }
    }
    if !port_available(c.port) {
        return Err(format!("端口 {} 已被占用", c.port));
    }
    fs::create_dir_all(super::log_dir(p)).map_err(err)?;
    if c.postgres_password.is_empty() {
        c.postgres_password = generate_password();
        c.save(p)?;
    }
    initialize(root, p, &c)?;
    rt.lock().state = Phase::Starting;
    rt.mark_dirty();
    block(
        &dir.join("postgresql.conf"),
        &format!(
            "port = {}\nlisten_addresses = '{}'\npassword_encryption = 'scram-sha-256'",
            c.port, c.bind_address
        ),
    )?;
    block(
        &dir.join("pg_hba.conf"),
        if c.bind_address == "0.0.0.0" {
            "host all all 0.0.0.0/0 scram-sha-256"
        } else {
            ""
        },
    )?;
    let status = command(root, "pg_ctl")
        .args(["start", "-w", "-t", "60", "-D"])
        .arg(&dir)
        .arg("-l")
        .arg(error_log_path(p))
        .arg("-o")
        .arg(format!("-p {} -h {}", c.port, c.bind_address))
        .status()
        .map_err(err)?;
    if !status.success() {
        return Err("启动失败，请查看 error.log".into());
    }
    let ready = command(root, "pg_isready")
        .args(["-h", "127.0.0.1", "-U", "postgres", "-d", "postgres", "-p"])
        .arg(c.port.to_string())
        .status()
        .is_ok_and(|s| s.success());
    if !ready || query(root, p, &c, "SELECT 1").is_err() {
        let _ = stop(root, p);
        return Err("连接失败，请检查 postgres 密码及认证配置".into());
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Start,
    Stop,
    Restart,
}

pub(super) fn dispatch(rt: &Runtime, p: &Paths, state: &State, action: Action) -> Result<()> {
    let root = p.entry(state).ok_or("请先启用 PostgreSQL")?.path.clone();
    if p.version.is_empty() {
        return Err("请选择有效版本".into());
    }
    if action == Action::Start && live(&root, p).is_none() {
        let port = load(p)?.port;
        if !port_available(port) {
            return Err(format!("端口 {port} 已被占用"));
        }
    }
    let mut inner = rt.lock();
    if matches!(
        inner.state,
        Phase::Initializing | Phase::Starting | Phase::Stopping
    ) {
        return Err("请等待当前操作完成".into());
    }
    inner.generation = inner.generation.wrapping_add(1);
    let generation = inner.generation;
    inner.version = Some(p.version.clone());
    inner.last_error = None;
    inner.state = match action {
        Action::Start if !super::is_initialized(p) => Phase::Initializing,
        Action::Start => Phase::Starting,
        _ => Phase::Stopping,
    };
    drop(inner);
    rt.mark_dirty();
    let rt = rt.clone();
    let p = p.clone();
    thread::spawn(move || {
        let result = (|| -> Result<()> {
            let _guard = util::lock(&operation_lock(&p.root)).map_err(err)?;
            let latest = State::load(&p.root).map_err(err)?;
            if !p
                .entry(&latest)
                .is_some_and(|entry| entry.path == root && entry.version == p.version)
            {
                return Err("版本已变更，请刷新后重试".into());
            }
            if action != Action::Start {
                stop(&root, &p)?
            }
            if action != Action::Stop {
                start(&rt, &root, &p)?
            }
            Ok(())
        })();
        let mut inner = rt.lock();
        inner.last_error = result.err();
        inner.state = if live(&root, &p).is_some() {
            Phase::Running
        } else if inner.last_error.is_some() {
            Phase::Error
        } else {
            Phase::Stopped
        };
        let monitor = inner.state == Phase::Running;
        drop(inner);
        rt.mark_dirty();
        // pg_ctl exits after startup. Follow the postmaster until it stops
        // or a newer action takes ownership of the runtime state.
        if monitor {
            loop {
                thread::sleep(std::time::Duration::from_secs(2));
                let alive = live(&root, &p).is_some();
                let mut inner = rt.lock();
                if inner.generation != generation || inner.state != Phase::Running {
                    break;
                }
                if !alive {
                    inner.state = Phase::Error;
                    inner.last_error = Some("PostgreSQL 已退出".into());
                    drop(inner);
                    rt.mark_dirty();
                    break;
                }
            }
        }
    });
    Ok(())
}

pub(super) fn status(rt: &Runtime, p: &Paths, state: &State) -> MariaDbStatus {
    let entry = p.entry(state);
    let active = entry.and_then(|e| live(&e.path, p));
    let mut inner = rt.lock();
    if !matches!(
        inner.state,
        Phase::Initializing | Phase::Starting | Phase::Stopping
    ) {
        if inner.version.as_ref() != Some(&p.version) {
            inner.version = Some(p.version.clone());
            inner.last_error = None;
            inner.state = Phase::Stopped;
        }
        if active.is_some() {
            inner.state = Phase::Running
        } else if inner.state == Phase::Running {
            inner.last_error = Some("PostgreSQL 已退出".into());
            inner.state = Phase::Error;
            rt.mark_dirty();
        }
    }
    MariaDbStatus {
        version: entry.map(|e| e.version.clone()),
        state: inner.state,
        port: active
            .map(|(_, port)| port)
            .unwrap_or_else(|| load(p).map_or(5432, |c| c.port)),
        data_dir: data_dir(p),
        config_path: data_dir(p).join("postgresql.conf"),
        initialized: super::is_initialized(p),
        last_error: inner.last_error.clone(),
        has_process: active.is_some(),
    }
}

pub fn stop_for_exit(rt: &Runtime, p: &Paths, state: &State) -> Result<()> {
    let s = status(rt, p, state);
    if matches!(
        s.state,
        Phase::Initializing | Phase::Starting | Phase::Stopping
    ) {
        return Err("请等待 PostgreSQL 操作完成".into());
    }
    if s.has_process {
        let _guard = util::lock(&operation_lock(&p.root)).map_err(err)?;
        stop(&p.entry(state).ok_or("未找到 PostgreSQL")?.path, p)?;
        rt.lock().state = Phase::Stopped;
    }
    Ok(())
}

fn query(root: &Path, p: &Paths, c: &Config, sql: &str) -> Result<String> {
    let (_, port) = live(root, p).ok_or("PostgreSQL 未运行")?;
    if port != c.port {
        return Err("端口已变更，请重启 PostgreSQL".into());
    }
    let escaped = c
        .postgres_password
        .replace('\\', "\\\\")
        .replace(':', "\\:");
    let pass = secret(p, &format!("127.0.0.1:{port}:postgres:postgres:{escaped}"))?;
    let mut child = command(root, "psql")
        .args([
            "-X",
            "-qAt",
            "-w",
            "-v",
            "ON_ERROR_STOP=1",
            "-v",
            "VERBOSITY=verbose",
            "-h",
            "127.0.0.1",
            "-U",
            "postgres",
            "-d",
            "postgres",
            "-p",
        ])
        .arg(port.to_string())
        .env("PGPASSFILE", &pass.0)
        .env("PGCLIENTENCODING", "UTF8")
        .env("PGCONNECT_TIMEOUT", "5")
        .env(
            "PGOPTIONS",
            "-c statement_timeout=15000 -c standard_conforming_strings=on",
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(err)?;
    let written = writeln!(child.stdin.take().ok_or("无法写入 SQL")?, "{sql};");
    let output = child.wait_with_output().map_err(err)?;
    if !output.status.success() {
        // Never forward a failed statement or a password from stderr.
        let msg = String::from_utf8_lossy(&output.stderr);
        for (code, label) in [
            ("2BP01", "该用户仍拥有对象或关联权限"),
            ("55006", "数据库正在使用"),
            ("42P04", "数据库已存在"),
            ("42710", "用户已存在"),
            ("42501", "权限不足"),
            ("57014", "操作超时"),
            ("3D000", "数据库不存在"),
            ("42704", "用户不存在"),
        ] {
            if msg.contains(code) {
                return Err(label.into());
            }
        }
        return Err(if output.status.code() == Some(2) {
            "连接失败，请检查 postgres 密码及认证配置"
        } else {
            "PostgreSQL 操作失败"
        }
        .into());
    }
    written.map_err(err)?;
    Ok(String::from_utf8(output.stdout)
        .map_err(err)?
        .trim()
        .to_owned())
}

fn run(p: &Paths, state: &State, sql: &str) -> Result<String> {
    let root = &p.entry(state).ok_or("请先启用 PostgreSQL")?.path;
    query(root, p, &load(p)?, sql)
}

fn identifier(name: &str) -> Result<String> {
    if name.trim().is_empty() || name.len() > 63 || name.chars().any(char::is_control) {
        return Err("名称须为 1–63 字节，不能包含控制字符".into());
    }
    Ok(format!("\"{}\"", name.replace('"', "\"\"")))
}
fn password_literal(password: &str) -> Result<String> {
    if password.len() < 8 || password.chars().any(char::is_control) {
        return Err("密码至少 8 位，不能包含控制字符".into());
    }
    Ok(format!("'{}'", password.replace('\'', "''")))
}

pub fn databases(p: &Paths, state: &State) -> Result<BTreeMap<String, String>> {
    let json = run(
        p,
        state,
        "SELECT coalesce(json_object_agg(datname,pg_get_userbyid(datdba)), '{}'::json) FROM pg_database WHERE NOT datistemplate OR datname IN ('postgres','template0','template1')",
    )?;
    serde_json::from_str(&json).map_err(|_| "读取数据库列表失败".into())
}
pub fn system(name: &str) -> bool {
    matches!(name, "postgres" | "template0" | "template1")
}
pub fn create_database(p: &Paths, state: &State, name: &str, owner: &str) -> Result<()> {
    if system(name) {
        return Err("不能使用系统数据库名".into());
    }
    run(
        p,
        state,
        &format!(
            "CREATE DATABASE {} OWNER {}",
            identifier(name)?,
            identifier(owner)?
        ),
    )
    .map(drop)
}
pub(super) fn drop_database(p: &Paths, state: &State, name: &str) -> Result<()> {
    if system(name) {
        return Err("不能删除系统数据库".into());
    }
    run(p, state, &format!("DROP DATABASE {}", identifier(name)?)).map(drop)
}

pub(super) fn users(p: &Paths, state: &State) -> Result<Vec<MariaDbUser>> {
    let rows = run(
        p,
        state,
        "SELECT coalesce(json_agg(rolname ORDER BY rolname), '[]'::json) FROM pg_roles WHERE rolcanlogin AND left(rolname,3) <> 'pg_'",
    )?;
    let names: Vec<String> = serde_json::from_str(&rows).map_err(|_| "读取用户列表失败")?;
    let mut saved = load_user_passwords(p)?;
    saved.insert("postgres".into(), load(p)?.postgres_password);
    Ok(names
        .into_iter()
        .map(|user| MariaDbUser {
            password: saved.remove(&user).unwrap_or_default(),
            user,
            host: String::new(),
        })
        .collect())
}

pub(super) enum Role<'a> {
    Create(&'a str),
    Change(&'a str),
    Drop,
}
pub(super) fn role(p: &Paths, state: &State, name: &str, op: Role<'_>) -> Result<()> {
    if name == "postgres" || name.starts_with("pg_") {
        return Err("不能操作系统用户".into());
    }
    let _guard = util::lock(&user_password_store_path(p)).map_err(err)?;
    let mut saved = load_user_passwords(p)?;
    let id = identifier(name)?;
    let statement = match op {
        Role::Create(pass) | Role::Change(pass) => {
            let verb = if matches!(op, Role::Create(_)) {
                "CREATE ROLE"
            } else {
                "ALTER ROLE"
            };
            saved.insert(name.into(), pass.into());
            format!("{verb} {id} LOGIN PASSWORD {}", password_literal(pass)?)
        }
        Role::Drop => {
            saved.remove(name);
            format!("DROP ROLE {id}")
        }
    };
    run(p, state, &statement)?;
    save_user_passwords(p, &saved).map_err(|_| "用户已变更，本地密码记录保存失败".into())
}

pub(super) fn change_admin(p: &Paths, state: &State, pass: &str) -> Result<MariaDbConfig> {
    let _guard = util::lock(&settings_path(p)).map_err(err)?;
    let mut c = load(p)?;
    let root = &p.entry(state).ok_or("请先启用 PostgreSQL")?.path;
    query(
        root,
        p,
        &c,
        &format!("ALTER ROLE postgres PASSWORD {}", password_literal(pass)?),
    )?;
    let old = std::mem::replace(&mut c.postgres_password, pass.to_string());
    if let Err(e) = c.save(p) {
        query(
            root,
            p,
            &c,
            &format!("ALTER ROLE postgres PASSWORD {}", password_literal(&old)?),
        )
        .map_err(|_| "密码已修改，本地配置保存失败，请保留新密码")?;
        return Err(e);
    }
    Ok(c.view())
}

//! MySQL client and first-start handling. The process lifecycle is shared with MariaDB.
use crate::mariadb_runtime::{MariaDbPaths, config_dir, data_dir, load_settings};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub fn supported(version: &str) -> bool {
    ["8.4.", "8.0.", "5.7.", "5.6.", "5.5."]
        .iter()
        .any(|prefix| version.starts_with(*prefix))
}

pub(crate) fn legacy(version: &str) -> bool {
    version.starts_with("5.5.") || version.starts_with("5.6.")
}

// --initialize writes an expired credential. Keep it out of the console log
// and retain it only until we can authenticate using the saved password.
pub(crate) fn bootstrap_log(paths: &MariaDbPaths) -> PathBuf {
    config_dir(paths).join("initialize.pending")
}

pub(crate) fn finish_start(paths: &MariaDbPaths, root: &Path, port: u16) -> Result<(), String> {
    let pending = bootstrap_log(paths);
    let password = load_settings(paths)?.root_password;
    if !legacy(&paths.version) && pending.is_file() {
        let log = fs::read_to_string(&pending).map_err(|e| format!("读取初始化记录失败：{e}"))?;
        let temporary = log.lines().rev().find_map(|line| {
            line.split_once("temporary password is generated for root@localhost: ")
                .map(|(_, value)| value.trim())
        });
        if let Some(temp) = temporary {
            // An interrupted start may already have changed the password.
            let escaped = password.replace('\\', "\\\\").replace('\'', "\\'");
            let sql = format!("ALTER USER 'root'@'localhost' IDENTIFIED BY '{escaped}';");
            let _ = query(paths, root, port, temp, &sql);
        }
    }
    query(paths, root, port, &password, "SELECT 1;")
        .map_err(|_| "MySQL 无法验证 root 密码，请检查此版本的配置和初始化记录".to_string())?;
    if !legacy(&paths.version) && pending.exists() {
        fs::remove_file(pending).map_err(|e| format!("清理初始化记录失败：{e}"))?;
    }
    Ok(())
}

pub(crate) fn query(
    paths: &MariaDbPaths,
    root: &Path,
    port: u16,
    password: &str,
    sql: &str,
) -> Result<String, String> {
    let mut command = Command::new(root.join("bin/mysql.exe"));
    command
        .current_dir(root)
        .args([
            "--no-defaults",
            "--protocol=tcp",
            "--host=127.0.0.1",
            "--user=root",
            "--connect-timeout=4",
            "--default-character-set=utf8mb4",
            "--batch",
            "--skip-column-names",
        ])
        .arg(format!("--port={port}"))
        .env("MYSQL_PWD", password)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if !legacy(&paths.version) {
        command.args(["--connect-expired-password", "--binary-mode"]);
    } else if sql.contains(['\r', '\n']) {
        return Err("账号、密码或库名不能包含换行符".into());
    }
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut child = command
        .spawn()
        .map_err(|e| format!("启动 MySQL 客户端失败：{e}"))?;
    let written = child
        .stdin
        .take()
        .unwrap()
        .write_all(format!("{sql}\n").as_bytes());
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        if sql.contains("IDENTIFIED BY") || sql.contains("SET PASSWORD") {
            return Err("账号或密码设置失败，请检查账号是否重复及密码要求".into());
        }
        return Err(detail.trim().to_owned());
    }
    written.map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

// Only prepare a fresh copy. Never bootstrap an existing project database.
pub(crate) fn prepare_legacy(
    paths: &MariaDbPaths,
    root: &Path,
    password: &str,
) -> Result<(), String> {
    use std::time::{Duration, Instant};
    let template = root.join("data");
    if !template.join("mysql/user.frm").is_file() {
        return Err("安装包缺少 data/mysql/user.frm，请检查 MySQL 安装目录".into());
    }
    let target = data_dir(paths);
    let parent = target.parent().ok_or("无效的数据目录")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let staging = parent.join(format!(
        ".{}-init-{}",
        paths.version,
        crate::mariadb_runtime::generate_password()
    ));
    fs::create_dir(&staging).map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        copy_template(&template, &staging).map_err(|e| format!("复制 MySQL 初始数据失败：{e}"))?;
        let mut cmd = Command::new(root.join("bin/mysqld.exe"));
        cmd.current_dir(root)
            .args([
                "--no-defaults",
                "--bootstrap",
                "--skip-networking",
                "--console",
            ])
            .arg(format!("--basedir={}", root.display()))
            .arg(format!("--datadir={}", staging.display()))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("启动 MySQL 初始化程序失败：{e}"))?;
        let escaped = password.replace('\\', "\\\\").replace('\'', "\\'");
        let sql = format!(
            "UPDATE mysql.user SET Password=PASSWORD('{escaped}') WHERE User='root';\nDELETE FROM mysql.user WHERE User='' OR (User='root' AND Host <> 'localhost');\n"
        );
        let written = child.stdin.take().unwrap().write_all(sql.as_bytes());
        let deadline = Instant::now() + Duration::from_secs(180);
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() && written.is_ok() => break,
                Ok(Some(status)) => return Err(format!("MySQL 系统表初始化失败（{status}）")),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(200))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("MySQL 初始化超时或进程异常".into());
                }
            }
        }
        // Windows refuses to rename a directory onto an existing directory.
        if target.exists() {
            fs::remove_dir(&target).map_err(|e| format!("数据目录非空或不可用：{e}"))?;
        }
        fs::rename(&staging, &target).map_err(|e| format!("启用 MySQL 数据目录失败：{e}"))
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

fn copy_template(from: &Path, to: &Path) -> std::io::Result<()> {
    for item in fs::read_dir(from)? {
        let item = item?;
        let kind = item.file_type()?;
        let dest = to.join(item.file_name());
        if kind.is_dir() {
            fs::create_dir(&dest)?;
            copy_template(&item.path(), &dest)?;
        } else if kind.is_file() {
            fs::copy(item.path(), dest)?;
        } else {
            return Err(std::io::Error::other("数据模板包含不支持的文件类型"));
        }
    }
    Ok(())
}

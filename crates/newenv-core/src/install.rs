use crate::{
    config::Config,
    error::{NewEnvError, Result},
    manifest::{
        ArtifactSpec, SourceSpec, caddy_artifact, composer_artifact, go_artifact, java_artifact,
        llvm_mingw_artifact, mariadb_artifact, maven_artifact, mysql_artifact, nginx_artifact,
        nodejs_artifact, php_artifact, postgresql_artifact, python_artifact, sqlite_artifact,
        tomcat_artifact,
    },
    settings::Settings,
    source::{self, SourceProbe},
    state::{InstalledRuntime, RuntimeKey, State},
};
use reqwest::{StatusCode, header::RANGE};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(Debug, Clone)]
pub struct InstallResult {
    pub version: String,
    pub variant: String,
    pub path: PathBuf,
    pub source_label: String,
    pub source_url: String,
}

#[derive(Debug, Clone)]
pub struct UninstallResult {
    pub version: String,
    pub variant: String,
    pub was_active: bool,
    pub last_runtime: bool,
    pub shim_removed: bool,
    pub java_home: Option<JavaHomeChange>,
    pub warning: Option<String>,
}

#[derive(Debug, Clone)]
pub struct JavaHomeChange {
    pub previous: Option<String>,
    pub managed_path: PathBuf,
    pub adopted: bool,
    pub restored: bool,
    pub left_unchanged: bool,
}

#[derive(Debug, Clone)]
pub struct UseJavaResult {
    pub config: Config,
    pub java_home: JavaHomeChange,
}

pub trait InstallObserver {
    fn download(&mut self, downloaded: u64, total: Option<u64>);
    fn phase(&mut self, _phase: &str) {}
    fn probing(&mut self, _sources: usize) {}
    fn probes(&mut self, _probes: &[SourceProbe]) {}
    fn selected_source(&mut self, _probe: &SourceProbe) {}
    /// UI can flip this to pause/cancel an in-flight download or checksum pass.
    fn cancelled(&self) -> bool {
        false
    }
}

struct SilentObserver;

impl InstallObserver for SilentObserver {
    fn download(&mut self, _downloaded: u64, _total: Option<u64>) {}
}

trait RuntimeAdapter {
    fn id(&self) -> &'static str;
    fn artifact(&self, version: &str, variant: &str) -> Result<ArtifactSpec>;
    fn commands(&self, root: &Path) -> BTreeMap<String, String>;
    fn post_install(&self, staging: &Path, actions: &[String]) -> Result<()>;
    fn smoke_check(&self, staging: &Path, version: &str) -> Result<()>;
}

struct PhpAdapter;
struct PythonAdapter;
struct GoAdapter;
struct JavaAdapter;
struct NginxAdapter;
struct TomcatAdapter;
struct CaddyAdapter;
struct MariaDbAdapter;
struct PostgresAdapter;
struct SQLiteAdapter;
struct NodeAdapter;
struct MySqlAdapter;
struct LlvmMingwAdapter;
struct MavenAdapter;
struct ComposerAdapter;

impl RuntimeAdapter for PhpAdapter {
    fn id(&self) -> &'static str {
        "php"
    }

    fn artifact(&self, version: &str, variant: &str) -> Result<ArtifactSpec> {
        php_artifact(version, variant)
    }

    fn commands(&self, _root: &Path) -> BTreeMap<String, String> {
        BTreeMap::from([("php".into(), "php.exe".into())])
    }

    fn post_install(&self, staging: &Path, actions: &[String]) -> Result<()> {
        if actions.iter().any(|action| action == "php-ini-development") {
            let template = staging.join("php.ini-development");
            let target = staging.join("php.ini");
            if template.exists() && !target.exists() {
                fs::copy(template, &target)?;
            }
            if target.is_file() {
                enable_php_cli_extensions(&target)?;
            }
        }
        Ok(())
    }

    fn smoke_check(&self, staging: &Path, version: &str) -> Result<()> {
        let hint = vc_runtime_hint(version);
        run_smoke("php", &staging.join("php.exe"), "-v", Some(&hint))
    }
}

impl RuntimeAdapter for PythonAdapter {
    fn id(&self) -> &'static str {
        "python"
    }

    fn artifact(&self, version: &str, variant: &str) -> Result<ArtifactSpec> {
        python_artifact(version, variant)
    }

    fn commands(&self, root: &Path) -> BTreeMap<String, String> {
        let mut commands = BTreeMap::from([("python".into(), "python.exe".into())]);
        let is_python3 = root.join("python3.dll").is_file();
        if is_python3 {
            commands.insert("python3".into(), "python.exe".into());
        }
        if has_python_pip(root) {
            commands.insert("pip".into(), "python.exe".into());
            if is_python3 {
                commands.insert("pip3".into(), "python.exe".into());
            }
        }
        commands
    }

    fn post_install(&self, staging: &Path, _actions: &[String]) -> Result<()> {
        if has_python_pip(staging) {
            fs::create_dir_all(staging.join("Scripts"))?;
        }
        Ok(())
    }

    fn smoke_check(&self, staging: &Path, version: &str) -> Result<()> {
        let python = staging.join("python.exe");
        run_smoke("python", &python, "-V", python_runtime_hint(version))?;
        if has_python_pip(staging) {
            run_smoke_args(
                "python -m pip",
                &python,
                &["-m", "pip", "--version"],
                None,
            )?;
            if staging.join("python3.dll").is_file() {
                run_smoke_args(
                    "python -m venv",
                    &python,
                    &["-m", "venv", "--help"],
                    None,
                )?;
            }
        }
        Ok(())
    }
}

/// Enable the extensions required by Composer and common PHP CLI tooling in
/// the generated `php.ini`. Only uncomment template directives (or append
/// missing ones) so an existing user-maintained file is not overwritten.
fn enable_php_cli_extensions(path: &Path) -> Result<()> {
    let content = fs::read_to_string(path)?;
    let newline = if content.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = content.lines().map(str::to_string).collect();

    enable_php_setting(&mut lines, "extension_dir", "\"ext\"");
    for extension in ["openssl", "mbstring", "zip", "fileinfo"] {
        enable_php_extension(&mut lines, extension);
    }

    let mut updated = lines.join(newline);
    if content.ends_with('\n') {
        updated.push_str(newline);
    }
    fs::write(path, updated)?;
    Ok(())
}

fn parse_php_setting(line: &str) -> (bool, String, String) {
    let trimmed = line.trim();
    let active = !trimmed.starts_with(';');
    let body = trimmed.trim_start_matches(';').trim();
    match body.split_once('=') {
        Some((name, value)) => (
            active,
            name.trim().to_ascii_lowercase(),
            value.trim().to_ascii_lowercase(),
        ),
        None => (active, String::new(), String::new()),
    }
}

fn enable_php_setting(lines: &mut Vec<String>, name: &str, value: &str) {
    let name_lower = name.to_ascii_lowercase();
    if lines
        .iter()
        .any(|line| parse_php_setting(line).0 && parse_php_setting(line).1 == name_lower)
    {
        return;
    }
    if let Some(position) = lines
        .iter()
        .position(|line| parse_php_setting(line).1 == name_lower)
    {
        lines[position] = format!("{name} = {value}");
    } else {
        lines.push(format!("{name} = {value}"));
    }
}

fn enable_php_extension(lines: &mut Vec<String>, extension: &str) {
    let extension = extension.to_ascii_lowercase();
    if lines.iter().any(|line| {
        let (active, name, value) = parse_php_setting(line);
        active && name == "extension" && value == extension
    }) {
        return;
    }
    if let Some(position) = lines.iter().position(|line| {
        let (active, name, value) = parse_php_setting(line);
        !active && name == "extension" && value == extension
    }) {
        lines[position] = format!("extension={extension}");
        return;
    }
    lines.push(format!("extension={extension}"));
}

fn has_python_pip(root: &Path) -> bool {
    root.join("Lib")
        .join("site-packages")
        .join("pip")
        .is_dir()
}

impl RuntimeAdapter for GoAdapter {
    fn id(&self) -> &'static str {
        "go"
    }

    fn artifact(&self, version: &str, variant: &str) -> Result<ArtifactSpec> {
        go_artifact(version, variant)
    }

    fn commands(&self, _root: &Path) -> BTreeMap<String, String> {
        BTreeMap::from([
            ("go".into(), "bin\\go.exe".into()),
            ("gofmt".into(), "bin\\gofmt.exe".into()),
        ])
    }

    fn post_install(&self, _staging: &Path, _actions: &[String]) -> Result<()> {
        Ok(())
    }

    fn smoke_check(&self, staging: &Path, _version: &str) -> Result<()> {
        run_smoke("go", &staging.join("bin").join("go.exe"), "version", None)
    }
}

impl RuntimeAdapter for JavaAdapter {
    fn id(&self) -> &'static str {
        "java"
    }

    fn artifact(&self, version: &str, variant: &str) -> Result<ArtifactSpec> {
        java_artifact(version, variant)
    }

    fn commands(&self, root: &Path) -> BTreeMap<String, String> {
        crate::shim::java_command_files(root)
    }

    fn post_install(&self, _staging: &Path, _actions: &[String]) -> Result<()> {
        Ok(())
    }

    fn smoke_check(&self, staging: &Path, _version: &str) -> Result<()> {
        run_smoke(
            "java",
            &staging.join("bin").join("java.exe"),
            "-version",
            None,
        )?;
        run_smoke(
            "javac",
            &staging.join("bin").join("javac.exe"),
            "-version",
            None,
        )
    }
}

impl RuntimeAdapter for NginxAdapter {
    fn id(&self) -> &'static str {
        "nginx"
    }

    fn artifact(&self, version: &str, variant: &str) -> Result<ArtifactSpec> {
        nginx_artifact(version, variant)
    }

    fn commands(&self, _root: &Path) -> BTreeMap<String, String> {
        BTreeMap::from([("nginx".into(), "nginx.exe".into())])
    }

    fn post_install(&self, _staging: &Path, _actions: &[String]) -> Result<()> {
        Ok(())
    }

    fn smoke_check(&self, staging: &Path, _version: &str) -> Result<()> {
        run_smoke("nginx", &staging.join("nginx.exe"), "-v", None)
    }
}

impl RuntimeAdapter for TomcatAdapter {
    fn id(&self) -> &'static str {
        "tomcat"
    }

    fn artifact(&self, version: &str, variant: &str) -> Result<ArtifactSpec> {
        tomcat_artifact(version, variant)
    }

    fn commands(&self, _root: &Path) -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    fn post_install(&self, _staging: &Path, _actions: &[String]) -> Result<()> {
        Ok(())
    }

    fn smoke_check(&self, staging: &Path, _version: &str) -> Result<()> {
        for relative in ["bin\\catalina.bat", "conf\\server.xml"] {
            if !staging.join(relative).is_file() {
                return Err(NewEnvError::SmokeCheck(format!(
                    "Tomcat layout is incomplete: missing {relative}"
                )));
            }
        }
        let has_catalina_jar = ["lib\\catalina.jar", "server\\lib\\catalina.jar"]
            .iter()
            .any(|relative| staging.join(relative).is_file());
        if !has_catalina_jar {
            return Err(NewEnvError::SmokeCheck(
                "Tomcat layout is incomplete: missing catalina.jar".to_string(),
            ));
        }
        Ok(())
    }
}

impl RuntimeAdapter for CaddyAdapter {
    fn id(&self) -> &'static str {
        "caddy"
    }

    fn artifact(&self, version: &str, variant: &str) -> Result<ArtifactSpec> {
        caddy_artifact(version, variant)
    }

    fn commands(&self, _root: &Path) -> BTreeMap<String, String> {
        BTreeMap::from([("caddy".into(), "caddy.exe".into())])
    }

    fn post_install(&self, _staging: &Path, _actions: &[String]) -> Result<()> {
        Ok(())
    }

    fn smoke_check(&self, staging: &Path, _version: &str) -> Result<()> {
        run_smoke("caddy", &staging.join("caddy.exe"), "version", None)
    }
}

impl RuntimeAdapter for MariaDbAdapter {
    fn id(&self) -> &'static str {
        "mariadb"
    }

    fn artifact(&self, version: &str, variant: &str) -> Result<ArtifactSpec> {
        mariadb_artifact(version, variant)
    }

    fn commands(&self, _root: &Path) -> BTreeMap<String, String> {
        BTreeMap::from([
            ("mariadb".into(), "bin\\mariadb.exe".into()),
            ("mysql".into(), "bin\\mysql.exe".into()),
            ("mysqldump".into(), "bin\\mysqldump.exe".into()),
            ("mysqladmin".into(), "bin\\mysqladmin.exe".into()),
        ])
    }

    fn post_install(&self, _staging: &Path, _actions: &[String]) -> Result<()> {
        Ok(())
    }

    fn smoke_check(&self, staging: &Path, _version: &str) -> Result<()> {
        run_smoke(
            "mariadb",
            &staging.join("bin").join("mariadb.exe"),
            "--version",
            None,
        )
    }
}

impl RuntimeAdapter for PostgresAdapter {
    fn id(&self) -> &'static str {
        "postgresql"
    }

    fn artifact(&self, version: &str, variant: &str) -> Result<ArtifactSpec> {
        postgresql_artifact(version, variant)
    }

    fn commands(&self, _root: &Path) -> BTreeMap<String, String> {
        BTreeMap::from([
            ("psql".into(), "bin\\psql.exe".into()),
            ("pg_dump".into(), "bin\\pg_dump.exe".into()),
        ])
    }

    fn post_install(&self, _staging: &Path, _actions: &[String]) -> Result<()> {
        Ok(())
    }

    fn smoke_check(&self, staging: &Path, _version: &str) -> Result<()> {
        run_smoke(
            "psql",
            &staging.join("bin").join("psql.exe"),
            "--version",
            Some("需要 Microsoft Visual C++ 2015-2022 x64 运行库"),
        )
    }
}

impl RuntimeAdapter for SQLiteAdapter {
    fn id(&self) -> &'static str {
        "sqlite"
    }

    fn artifact(&self, version: &str, variant: &str) -> Result<ArtifactSpec> {
        sqlite_artifact(version, variant)
    }

    fn commands(&self, _root: &Path) -> BTreeMap<String, String> {
        BTreeMap::from([("sqlite3".into(), "sqlite3.exe".into())])
    }

    fn post_install(&self, _staging: &Path, _actions: &[String]) -> Result<()> {
        Ok(())
    }

    fn smoke_check(&self, staging: &Path, _version: &str) -> Result<()> {
        run_smoke("sqlite3", &staging.join("sqlite3.exe"), "--version", None)
    }
}

impl RuntimeAdapter for NodeAdapter {
    fn id(&self) -> &'static str {
        "nodejs"
    }

    fn artifact(&self, version: &str, variant: &str) -> Result<ArtifactSpec> {
        nodejs_artifact(version, variant)
    }

    fn commands(&self, _root: &Path) -> BTreeMap<String, String> {
        BTreeMap::from([
            ("node".into(), "node.exe".into()),
            ("npm".into(), "node_modules\\npm\\bin\\npm-cli.js".into()),
            ("npx".into(), "node_modules\\npm\\bin\\npx-cli.js".into()),
        ])
    }

    fn post_install(&self, _staging: &Path, _actions: &[String]) -> Result<()> {
        Ok(())
    }

    fn smoke_check(&self, staging: &Path, _version: &str) -> Result<()> {
        run_smoke("node", &staging.join("node.exe"), "--version", None)
    }
}

impl RuntimeAdapter for MySqlAdapter {
    fn id(&self) -> &'static str {
        "mysql"
    }

    fn artifact(&self, version: &str, variant: &str) -> Result<ArtifactSpec> {
        mysql_artifact(version, variant)
    }

    fn commands(&self, _root: &Path) -> BTreeMap<String, String> {
        BTreeMap::from([
            ("mysql".into(), "bin\\mysql.exe".into()),
            ("mysqldump".into(), "bin\\mysqldump.exe".into()),
            ("mysqladmin".into(), "bin\\mysqladmin.exe".into()),
        ])
    }

    fn post_install(&self, _staging: &Path, _actions: &[String]) -> Result<()> {
        Ok(())
    }

    fn smoke_check(&self, staging: &Path, version: &str) -> Result<()> {
        let hint = if version.starts_with("5.5") || version.starts_with("5.6") {
            "需要 Microsoft Visual C++ 2012 x64 运行库（msvcr110.dll / MSVCP110.dll）"
        } else if version.starts_with("5.7") {
            "需要 Microsoft Visual C++ 2013 x64 运行库（msvcr120.dll / MSVCP120.dll）"
        } else {
            "需要 Microsoft Visual C++ 2019-2022 x64 运行库（vcruntime140_1.dll）"
        };
        run_smoke(
            "mysql",
            &staging.join("bin").join("mysql.exe"),
            "--version",
            Some(hint),
        )
    }
}

impl RuntimeAdapter for LlvmMingwAdapter {
    fn id(&self) -> &'static str {
        "llvm-mingw"
    }

    fn artifact(&self, version: &str, variant: &str) -> Result<ArtifactSpec> {
        llvm_mingw_artifact(version, variant)
    }

    fn commands(&self, _root: &Path) -> BTreeMap<String, String> {
        const COMMANDS: [&str; 9] = [
            "clang", "clang++", "gcc", "g++", "cc", "c++", "c99", "c11", "mingw32-make",
        ];
        COMMANDS
            .iter()
            .map(|name| ((*name).into(), format!("bin\\{name}.exe")))
            .collect()
    }

    fn post_install(&self, _staging: &Path, _actions: &[String]) -> Result<()> {
        Ok(())
    }

    fn smoke_check(&self, staging: &Path, _version: &str) -> Result<()> {
        run_smoke("clang", &staging.join("bin").join("clang.exe"), "--version", None)
    }
}

impl RuntimeAdapter for MavenAdapter {
    fn id(&self) -> &'static str {
        "maven"
    }

    fn artifact(&self, version: &str, variant: &str) -> Result<ArtifactSpec> {
        maven_artifact(version, variant)
    }

    fn commands(&self, _root: &Path) -> BTreeMap<String, String> {
        BTreeMap::from([("mvn".into(), "bin\\mvn.cmd".into())])
    }

    fn post_install(&self, _staging: &Path, _actions: &[String]) -> Result<()> {
        Ok(())
    }

    fn smoke_check(&self, staging: &Path, _version: &str) -> Result<()> {
        if !staging.join("bin").join("mvn.cmd").is_file() {
            return Err(NewEnvError::SmokeCheck(
                "Maven layout is incomplete: missing bin\\mvn.cmd".into(),
            ));
        }
        let lib = staging.join("lib");
        let has_jar = fs::read_dir(&lib)
            .ok()
            .is_some_and(|entries| entries.flatten().any(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("jar"))
            }));
        if !has_jar {
            return Err(NewEnvError::SmokeCheck(
                "Maven layout is incomplete: no jars found in lib\\".into(),
            ));
        }
        Ok(())
    }
}

impl RuntimeAdapter for ComposerAdapter {
    fn id(&self) -> &'static str {
        "composer"
    }

    fn artifact(&self, version: &str, variant: &str) -> Result<ArtifactSpec> {
        composer_artifact(version, variant)
    }

    fn commands(&self, _root: &Path) -> BTreeMap<String, String> {
        BTreeMap::from([("composer".into(), "composer.phar".into())])
    }

    fn post_install(&self, _staging: &Path, _actions: &[String]) -> Result<()> {
        Ok(())
    }

    fn smoke_check(&self, staging: &Path, _version: &str) -> Result<()> {
        let phar = staging.join("composer.phar");
        let mut file = File::open(&phar).map_err(|_| {
            NewEnvError::SmokeCheck("Composer layout is incomplete: missing composer.phar".into())
        })?;
        let mut header = [0_u8; 64];
        let read = file.read(&mut header).map_err(|_| {
            NewEnvError::SmokeCheck("Composer archive is not a valid phar file".into())
        })?;
        let header = &header[..read];
        let valid = header.starts_with(b"<?php")
            || (header.starts_with(b"#!") && header.windows(5).any(|part| part == b"<?php"));
        if !valid {
            return Err(NewEnvError::SmokeCheck(
                "Composer archive is not a valid phar file".into(),
            ));
        }
        Ok(())
    }
}

pub fn install_php(version: &str, variant: &str) -> Result<InstallResult> {
    install_php_with_progress(version, variant, &mut SilentObserver)
}

pub fn install_php_with_progress(
    version: &str,
    variant: &str,
    observer: &mut dyn InstallObserver,
) -> Result<InstallResult> {
    install_runtime(&PhpAdapter, version, variant, observer)
}

pub fn install_python(version: &str, variant: &str) -> Result<InstallResult> {
    install_python_with_progress(version, variant, &mut SilentObserver)
}

pub fn install_python_with_progress(
    version: &str,
    variant: &str,
    observer: &mut dyn InstallObserver,
) -> Result<InstallResult> {
    install_runtime(&PythonAdapter, version, variant, observer)
}

pub fn install_go(version: &str, variant: &str) -> Result<InstallResult> {
    install_go_with_progress(version, variant, &mut SilentObserver)
}

pub fn install_go_with_progress(
    version: &str,
    variant: &str,
    observer: &mut dyn InstallObserver,
) -> Result<InstallResult> {
    install_runtime(&GoAdapter, version, variant, observer)
}

pub fn install_java(version: &str, variant: &str) -> Result<InstallResult> {
    install_java_with_progress(version, variant, &mut SilentObserver)
}

pub fn install_java_with_progress(
    version: &str,
    variant: &str,
    observer: &mut dyn InstallObserver,
) -> Result<InstallResult> {
    install_runtime(&JavaAdapter, version, variant, observer)
}

pub fn install_nginx(version: &str, variant: &str) -> Result<InstallResult> {
    install_nginx_with_progress(version, variant, &mut SilentObserver)
}

pub fn install_nginx_with_progress(
    version: &str,
    variant: &str,
    observer: &mut dyn InstallObserver,
) -> Result<InstallResult> {
    install_runtime(&NginxAdapter, version, variant, observer)
}

pub fn install_tomcat(version: &str, variant: &str) -> Result<InstallResult> {
    install_tomcat_with_progress(version, variant, &mut SilentObserver)
}

pub fn install_tomcat_with_progress(
    version: &str,
    variant: &str,
    observer: &mut dyn InstallObserver,
) -> Result<InstallResult> {
    install_runtime(&TomcatAdapter, version, variant, observer)
}

pub fn install_caddy(version: &str, variant: &str) -> Result<InstallResult> {
    install_caddy_with_progress(version, variant, &mut SilentObserver)
}

pub fn install_caddy_with_progress(
    version: &str,
    variant: &str,
    observer: &mut dyn InstallObserver,
) -> Result<InstallResult> {
    install_runtime(&CaddyAdapter, version, variant, observer)
}

pub fn install_sqlite(version: &str, variant: &str) -> Result<InstallResult> {
    install_sqlite_with_progress(version, variant, &mut SilentObserver)
}

pub fn install_sqlite_with_progress(
    version: &str,
    variant: &str,
    observer: &mut dyn InstallObserver,
) -> Result<InstallResult> {
    install_runtime(&SQLiteAdapter, version, variant, observer)
}

pub fn install_mariadb(version: &str, variant: &str) -> Result<InstallResult> {
    install_mariadb_with_progress(version, variant, &mut SilentObserver)
}

pub fn install_mariadb_with_progress(
    version: &str,
    variant: &str,
    observer: &mut dyn InstallObserver,
) -> Result<InstallResult> {
    install_runtime(&MariaDbAdapter, version, variant, observer)
}

pub fn install_postgresql(version: &str, variant: &str) -> Result<InstallResult> {
    install_postgresql_with_progress(version, variant, &mut SilentObserver)
}

pub fn install_postgresql_with_progress(
    version: &str,
    variant: &str,
    observer: &mut dyn InstallObserver,
) -> Result<InstallResult> {
    install_runtime(&PostgresAdapter, version, variant, observer)
}

pub fn install_nodejs(version: &str, variant: &str) -> Result<InstallResult> {
    install_nodejs_with_progress(version, variant, &mut SilentObserver)
}

pub fn install_nodejs_with_progress(
    version: &str,
    variant: &str,
    observer: &mut dyn InstallObserver,
) -> Result<InstallResult> {
    install_runtime(&NodeAdapter, version, variant, observer)
}

pub fn install_mysql(version: &str, variant: &str) -> Result<InstallResult> {
    install_mysql_with_progress(version, variant, &mut SilentObserver)
}

pub fn install_mysql_with_progress(
    version: &str,
    variant: &str,
    observer: &mut dyn InstallObserver,
) -> Result<InstallResult> {
    install_runtime(&MySqlAdapter, version, variant, observer)
}

pub fn install_llvm_mingw(version: &str, variant: &str) -> Result<InstallResult> {
    install_llvm_mingw_with_progress(version, variant, &mut SilentObserver)
}

pub fn install_llvm_mingw_with_progress(
    version: &str,
    variant: &str,
    observer: &mut dyn InstallObserver,
) -> Result<InstallResult> {
    install_runtime(&LlvmMingwAdapter, version, variant, observer)
}

pub fn install_maven(version: &str, variant: &str) -> Result<InstallResult> {
    install_maven_with_progress(version, variant, &mut SilentObserver)
}

pub fn install_maven_with_progress(
    version: &str,
    variant: &str,
    observer: &mut dyn InstallObserver,
) -> Result<InstallResult> {
    install_runtime(&MavenAdapter, version, variant, observer)
}

pub fn install_composer(version: &str, variant: &str) -> Result<InstallResult> {
    install_composer_with_progress(version, variant, &mut SilentObserver)
}

pub fn install_composer_with_progress(
    version: &str,
    variant: &str,
    observer: &mut dyn InstallObserver,
) -> Result<InstallResult> {
    install_runtime(&ComposerAdapter, version, variant, observer)
}

fn install_runtime(
    adapter: &dyn RuntimeAdapter,
    version: &str,
    variant: &str,
    observer: &mut dyn InstallObserver,
) -> Result<InstallResult> {
    let runtime = adapter.id();
    let config = Config::load()?;
    let settings = Settings::load(&config.install_root)?;
    let artifact = adapter.artifact(version, variant)?;
    let state = State::load(&config.install_root)?;

    if state.installed.iter().any(|entry| {
        entry.runtime == runtime && entry.version == version && entry.variant == variant
    }) {
        return Err(NewEnvError::Unsupported(format!(
            "{runtime} {version} ({variant}) is already installed"
        )));
    }

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis())
        .unwrap_or(0);
    let archive_path = if settings.cache_enabled {
        config
            .install_root
            .join("cache")
            .join("downloads")
            .join(&artifact.file_name)
    } else {
        config
            .install_root
            .join("cache")
            .join("tmp")
            .join(format!("download-{stamp}-{}", artifact.file_name))
    };
    fs::create_dir_all(archive_path.parent().unwrap_or(Path::new(".")))?;

    let _cache_cleanup = (!settings.cache_enabled).then(|| {
        CacheCleanupGuard(vec![
            archive_path.clone(),
            archive_path.with_extension("part"),
        ])
    });
    let source = ensure_archive(&artifact, &archive_path, observer)?;

    let target = config
        .install_root
        .join("versions")
        .join(runtime)
        .join(format!("{version}-{variant}"));
    if target.exists() {
        return Err(NewEnvError::Unsupported(format!(
            "target directory already exists: {}",
            target.display()
        )));
    }

    let staging = config
        .install_root
        .join("cache")
        .join("tmp")
        .join(format!("{runtime}-{version}-{variant}-{stamp}"));
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    fs::create_dir_all(&staging)?;

    observer.phase("extracting archive (large runtimes can take a while)");
    extract_archive(
        &archive_path,
        &staging,
        &artifact.archive,
        &artifact.strip_prefix,
        artifact.target.as_deref(),
        &artifact.file_name,
    )?;
    adapter.post_install(&staging, &artifact.post_install)?;

    observer.phase("verifying runtime");
    if let Err(err) = adapter.smoke_check(&staging, version) {
        let _ = fs::remove_dir_all(&staging);
        return Err(err);
    }

    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    // Capture the command map while the staging directory still exists.
    // The target and staging trees are identical, but after the rename the
    // staging path is gone.
    let commands = adapter.commands(&staging);
    fs::rename(&staging, &target)?;

    let installed = InstalledRuntime {
        runtime: runtime.into(),
        version: version.into(),
        variant: variant.into(),
        path: target.clone(),
        source_url: source.url.clone(),
        sha256: artifact.sha256,
        installed_at: OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .unwrap_or_else(|_| "unknown".into()),
        status: "ok".into(),
        commands,
    };
    crate::state_writer::state_writer().mutate(config.install_root.clone(), move |state| {
        state.installed.push(installed);
        Ok(())
    })?;

    Ok(InstallResult {
        version: version.into(),
        variant: variant.into(),
        path: target,
        source_label: source.label,
        source_url: source.url,
    })
}

pub fn select_runtime(runtime: &str, version: &str, variant: &str) -> Result<Config> {
    select_runtime_detailed(runtime, version, variant).map(|outcome| outcome.config)
}

struct SelectionOutcome {
    config: Config,
    env_changes: Vec<crate::apply::EnvChange>,
}

fn select_runtime_detailed(
    runtime: &str,
    version: &str,
    variant: &str,
) -> Result<SelectionOutcome> {
    let config = Config::load()?;
    let capabilities = crate::capabilities::runtime_capabilities(runtime)
        .ok_or_else(|| NewEnvError::Unsupported(format!("unknown runtime: {runtime}")))?;
    if !capabilities.selectable {
        return Err(NewEnvError::Unsupported(format!(
            "{runtime} cannot be selected as a global version"
        )));
    }
    let _pg_lock = (runtime == "postgresql")
        .then(|| crate::util::lock(&crate::postgresql_runtime::operation_lock(&config.install_root)))
        .transpose()?;
    let state = State::load(&config.install_root)?;
    if runtime == "postgresql" {
        crate::postgresql_runtime::check_switch(&config.install_root, &state)?;
    }
    let installed = state
        .installed
        .iter()
        .find(|entry| {
            entry.runtime == runtime && entry.version == version && entry.variant == variant
        })
        .ok_or_else(|| {
            NewEnvError::NotFound(format!("{runtime} {version} ({variant}) is not installed"))
        })?;

    if let Some(command) = capabilities.use_command {
        let executable = installed
            .commands
            .get(command)
            .map(|name| installed.path.join(name))
            .unwrap_or_else(|| installed.path.join(capabilities.use_command_path));
        if !executable.exists() {
            return Err(NewEnvError::NotFound(format!(
                "installed {runtime} executable is missing: {}",
                executable.display()
            )));
        }
    }

    let snapshot = state.clone();
    let runtime_key = runtime.to_string();
    let key = RuntimeKey {
        version: version.into(),
        variant: variant.into(),
    };
    crate::state_writer::state_writer().mutate(config.install_root.clone(), move |state| {
        state.active.insert(runtime_key, key);
        Ok(())
    })?;

    let report = match crate::apply::reconcile(
        &config,
        &crate::apply::ReconcileOptions {
            runtime: Some(runtime.to_string()),
            force_env: true,
            ..Default::default()
        },
    ) {
        Ok(report) => {
            if let Some(err) = report.dll_error {
                restore_state(&config, snapshot);
                return Err(NewEnvError::Io(std::io::Error::new(
                    std::io::ErrorKind::Other,
                    err,
                )));
            }
            report
        }
        Err(err) => {
            restore_state(&config, snapshot);
            return Err(err);
        }
    };

    Ok(SelectionOutcome {
        config,
        env_changes: report.env_changes,
    })
}

fn restore_state(config: &Config, snapshot: State) {
    let _ = crate::state_writer::state_writer().mutate(config.install_root.clone(), move |state| {
        *state = snapshot;
        Ok(())
    });
}

pub fn use_php(version: &str, variant: &str) -> Result<Config> {
    select_runtime("php", version, variant)
}

pub fn use_python(version: &str, variant: &str) -> Result<Config> {
    select_runtime("python", version, variant)
}

pub fn use_go(version: &str, variant: &str) -> Result<Config> {
    select_runtime("go", version, variant)
}

pub fn use_nginx(version: &str, variant: &str) -> Result<Config> {
    select_runtime("nginx", version, variant)
}

pub fn use_tomcat(version: &str, variant: &str) -> Result<Config> {
    select_runtime("tomcat", version, variant)
}

pub fn use_caddy(version: &str, variant: &str) -> Result<Config> {
    select_runtime("caddy", version, variant)
}

pub fn use_sqlite(version: &str, variant: &str) -> Result<Config> {
    select_runtime("sqlite", version, variant)
}

pub fn use_mariadb(version: &str, variant: &str) -> Result<Config> {
    select_runtime("mariadb", version, variant)
}

pub fn use_postgresql(version: &str, variant: &str) -> Result<Config> {
    select_runtime("postgresql", version, variant)
}

pub fn use_nodejs(version: &str, variant: &str) -> Result<Config> {
    select_runtime("nodejs", version, variant)
}

pub fn use_mysql(version: &str, variant: &str) -> Result<Config> {
    select_runtime("mysql", version, variant)
}

pub fn use_llvm_mingw(version: &str, variant: &str) -> Result<Config> {
    select_runtime("llvm-mingw", version, variant)
}

pub fn use_maven(version: &str, variant: &str) -> Result<Config> {
    select_runtime("maven", version, variant)
}

pub fn use_composer(version: &str, variant: &str) -> Result<Config> {
    select_runtime("composer", version, variant)
}

/// Stop using a runtime's active version without uninstalling anything.
///
/// Shims are deliberately left in place: running `php -v` afterwards reports
/// "installed but not active" with the command needed to re-enable it, which
/// is more useful than `command not found` and avoids a needless rebuild.
///
/// llvm-mingw also has DLLs staged in the shared `bin`; those belong to the
/// active version, so they are removed when the runtime is deactivated.
pub fn deactivate_runtime(runtime: &str) -> Result<Config> {
    let config = Config::load()?;
    let _pg_lock = (runtime == "postgresql")
        .then(|| crate::util::lock(&crate::postgresql_runtime::operation_lock(&config.install_root)))
        .transpose()?;
    let state = State::load(&config.install_root)?;
    if runtime == "postgresql" {
        crate::postgresql_runtime::check_switch(&config.install_root, &state)?;
    }

    if !state.active.contains_key(runtime) {
        return Err(NewEnvError::NotFound(format!(
            "{runtime} is not active"
        )));
    }

    let runtime_key = runtime.to_string();
    crate::state_writer::state_writer().mutate(config.install_root.clone(), move |state| {
        state.active.remove(&runtime_key);
        Ok(())
    })?;

    let report = crate::apply::reconcile(
        &config,
        &crate::apply::ReconcileOptions {
            runtime: Some(runtime.to_string()),
            ..Default::default()
        },
    )?;
    if let Some(err) = report.dll_error {
        return Err(NewEnvError::Io(std::io::Error::new(
            std::io::ErrorKind::Other,
            err,
        )));
    }

    Ok(config)
}

pub fn use_java(version: &str, variant: &str) -> Result<UseJavaResult> {
    let outcome = select_runtime_detailed("java", version, variant)?;
    let java_home = outcome
        .env_changes
        .iter()
        .find(|change| change.var == "JAVA_HOME")
        .map(java_home_change)
        .ok_or_else(|| NewEnvError::NotFound("JAVA_HOME change was not recorded".into()))?;
    Ok(UseJavaResult {
        config: outcome.config,
        java_home,
    })
}

fn java_home_change(change: &crate::apply::EnvChange) -> JavaHomeChange {
    JavaHomeChange {
        previous: change.previous.clone(),
        managed_path: PathBuf::from(&change.managed_value),
        adopted: change.adopted,
        restored: change.restored,
        left_unchanged: change.left_unchanged,
    }
}

pub fn uninstall_php(version: &str, variant: &str, deactivate: bool) -> Result<UninstallResult> {
    uninstall_runtime("php", version, variant, deactivate)
}

pub fn uninstall_python(version: &str, variant: &str, deactivate: bool) -> Result<UninstallResult> {
    uninstall_runtime("python", version, variant, deactivate)
}

pub fn uninstall_go(version: &str, variant: &str, deactivate: bool) -> Result<UninstallResult> {
    uninstall_runtime("go", version, variant, deactivate)
}

pub fn uninstall_java(version: &str, variant: &str, deactivate: bool) -> Result<UninstallResult> {
    uninstall_runtime("java", version, variant, deactivate)
}

pub fn uninstall_nginx(version: &str, variant: &str, deactivate: bool) -> Result<UninstallResult> {
    uninstall_runtime("nginx", version, variant, deactivate)
}

pub fn uninstall_tomcat(version: &str, variant: &str, deactivate: bool) -> Result<UninstallResult> {
    uninstall_runtime("tomcat", version, variant, deactivate)
}

pub fn uninstall_caddy(version: &str, variant: &str, deactivate: bool) -> Result<UninstallResult> {
    uninstall_runtime("caddy", version, variant, deactivate)
}

pub fn uninstall_sqlite(version: &str, variant: &str, deactivate: bool) -> Result<UninstallResult> {
    uninstall_runtime("sqlite", version, variant, deactivate)
}

pub fn uninstall_mariadb(version: &str, variant: &str, deactivate: bool) -> Result<UninstallResult> {
    uninstall_runtime("mariadb", version, variant, deactivate)
}

pub fn uninstall_postgresql(
    version: &str,
    variant: &str,
    deactivate: bool,
) -> Result<UninstallResult> {
    uninstall_runtime("postgresql", version, variant, deactivate)
}

pub fn uninstall_nodejs(version: &str, variant: &str, deactivate: bool) -> Result<UninstallResult> {
    uninstall_runtime("nodejs", version, variant, deactivate)
}

pub fn uninstall_mysql(version: &str, variant: &str, deactivate: bool) -> Result<UninstallResult> {
    uninstall_runtime("mysql", version, variant, deactivate)
}

pub fn uninstall_llvm_mingw(
    version: &str,
    variant: &str,
    deactivate: bool,
) -> Result<UninstallResult> {
    uninstall_runtime("llvm-mingw", version, variant, deactivate)
}

pub fn uninstall_maven(version: &str, variant: &str, deactivate: bool) -> Result<UninstallResult> {
    uninstall_runtime("maven", version, variant, deactivate)
}

pub fn uninstall_composer(version: &str, variant: &str, deactivate: bool) -> Result<UninstallResult> {
    uninstall_runtime("composer", version, variant, deactivate)
}

fn uninstall_runtime(
    runtime: &str,
    version: &str,
    variant: &str,
    deactivate: bool,
) -> Result<UninstallResult> {
    let config = Config::load()?;
    let _pg_lock = (runtime == "postgresql")
        .then(|| crate::util::lock(&crate::postgresql_runtime::operation_lock(&config.install_root)))
        .transpose()?;
    let state = State::load(&config.install_root)?;
    if runtime == "php" {
        let nginx_referenced = crate::sites::sites_referencing_version(&config.install_root, runtime, version)
            .map_err(|err| NewEnvError::Blocked(format!("sites.json 读取失败（{err}）")))?;
        let caddy_referenced = crate::caddy_sites::sites_referencing_version(&config.install_root, runtime, version)
            .map_err(|err| NewEnvError::Blocked(format!("caddy-sites.json 读取失败（{err}）")))?;
        let mut referenced = nginx_referenced;
        referenced.extend(caddy_referenced);
        if !referenced.is_empty() {
            return Err(NewEnvError::Blocked(format!(
                "{runtime} {version} 仍被站点引用（{}），请先修改站点版本或删除站点",
                referenced.join("、")
            )));
        }
    }
    if runtime == "nginx" {
        let store = crate::sites::load_sites(&config.install_root)
            .map_err(|err| NewEnvError::Blocked(format!("sites.json 读取失败（{err}）")))?;
        let active_matches = state
            .active
            .get("nginx")
            .is_some_and(|key| key.version == version && key.variant == variant);
        if !store.sites.is_empty() && active_matches {
            return Err(NewEnvError::Blocked(format!(
                "Nginx {version} 是当前全局版本且仍有 {} 个站点使用，请先启用其他 Nginx 版本或删除站点",
                store.sites.len()
            )));
        }
    }
    if runtime == "caddy" {
        let store = crate::caddy_sites::load_sites(&config.install_root)
            .map_err(|err| NewEnvError::Blocked(format!("caddy-sites.json 读取失败（{err}）")))?;
        let active_matches = state
            .active
            .get("caddy")
            .is_some_and(|key| key.version == version && key.variant == variant);
        if !store.sites.is_empty() && active_matches {
            return Err(NewEnvError::Blocked(format!(
                "Caddy {version} 是当前全局版本且仍有 {} 个站点使用，请先启用其他 Caddy 版本或删除站点",
                store.sites.len()
            )));
        }
    }
    let position = state
        .installed
        .iter()
        .position(|entry| {
            entry.runtime == runtime && entry.version == version && entry.variant == variant
        })
        .ok_or_else(|| {
            NewEnvError::NotFound(format!("{runtime} {version} ({variant}) is not installed"))
        })?;

    let is_active = state
        .active
        .get(runtime)
        .map(|key| key.version == version && key.variant == variant)
        .unwrap_or(false);
    if is_active && !deactivate {
        return Err(NewEnvError::Unsupported(format!(
            "{runtime} version is active; run `newenv use` for another version, or pass --deactivate to uninstall and stop it"
        )));
    }

    let entry = state.installed[position].clone();
    if matches!(runtime, "nginx" | "php" | "caddy" | "mariadb" | "mysql" | "postgresql") {
        let running = crate::site_runtime::processes_using_executable_root(&entry.path);
        if !running.is_empty() {
            let pids = running
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join("、");
            return Err(NewEnvError::Blocked(format!(
                "{runtime} {version} 仍有进程在运行（PID {pids}），请先停止相关进程再卸载"
            )));
        }
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis())
        .unwrap_or(0);
    let trash = config
        .install_root
        .join("cache")
        .join("tmp")
        .join(format!("trash-{runtime}-{version}-{variant}-{stamp}"));

    if entry.path.exists() {
        if let Some(parent) = trash.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(&entry.path, &trash)?;
    }

    let writer = crate::state_writer::state_writer();
    let runtime_owned = runtime.to_string();
    let version_owned = version.to_string();
    let variant_owned = variant.to_string();
    let committed = writer.mutate_with(config.install_root.clone(), move |state| {
        if is_active {
            state.active.remove(&runtime_owned);
        }
        if let Some(position) = state.installed.iter().position(|installed| {
            installed.runtime == runtime_owned
                && installed.version == version_owned
                && installed.variant == variant_owned
        }) {
            state.installed.remove(position);
        }
        let last_runtime = !state
            .installed
            .iter()
            .any(|installed| installed.runtime == runtime_owned);
        Ok(last_runtime)
    });

    let last_runtime = match committed {
        Ok(value) => value,
        Err(err) => {
            if trash.exists() {
                let _ = fs::rename(&trash, &entry.path);
            }
            return Err(err);
        }
    };

    let mut warning = None;
    let mut reconcile_ok = false;
    let report = match crate::apply::reconcile(
        &config,
        &crate::apply::ReconcileOptions {
            runtime: Some(runtime.to_string()),
            cleanup_dll_bins: if runtime == "llvm-mingw" {
                vec![trash.join("bin")]
            } else {
                Vec::new()
            },
            remove_stale_shims: true,
            force_env: false,
        },
    ) {
        Ok(report) => {
            reconcile_ok = true;
            report
        }
        Err(err) => {
            warning = Some(format!(
                "{runtime} runtime state could not be reconciled: {err}"
            ));
            crate::apply::ApplyReport::default()
        }
    };

    let java_home_change = if runtime == "java" {
        report
            .env_changes
            .iter()
            .find(|change| change.var == "JAVA_HOME")
            .and_then(|change| {
                if change.restored {
                    Some(java_home_change(change))
                } else if is_active && change.left_unchanged {
                    Some(java_home_change(change))
                } else {
                    None
                }
            })
    } else {
        None
    };

    if warning.is_none() {
        if let Some(value) = report.warnings.first() {
            warning = Some(value.clone());
        }
    }
    if warning.is_none() {
        if let Some((_, err)) = report.shim_remove_errors.first() {
            warning = Some(format!("{runtime} shim could not be removed: {err}"));
        }
    }
    if warning.is_none() {
        if let Some(err) = &report.dll_error {
            warning = Some(format!("{runtime} runtime DLLs could not be removed: {err}"));
        }
    }
    let shim_removed = last_runtime && reconcile_ok && report.shim_remove_errors.is_empty();

    if trash.exists() {
        if let Err(err) = fs::remove_dir_all(&trash) {
            if warning.is_none() {
                warning = Some(format!(
                    "trash directory could not be removed: {}: {err}",
                    trash.display()
                ));
            }
        }
    }

    Ok(UninstallResult {
        version: entry.version,
        variant: entry.variant,
        was_active: is_active,
        last_runtime,
        shim_removed,
        java_home: java_home_change,
        warning,
    })
}

/// Suppress Windows crash-dialogs for child processes created by this thread.
/// Missing DLLs otherwise pop up a modal "system error" box that blocks the
/// install worker until somebody clicks OK.
#[cfg(windows)]
fn suppress_child_error_dialog() {
    const SEM_FAILCRITICALERRORS: u32 = 0x0001;
    const SEM_NOGPFAULTERRORBOX: u32 = 0x0002;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadErrorMode(new_mode: u32, old_mode: *mut u32) -> i32;
    }
    unsafe {
        let mut previous = 0_u32;
        let _ = SetThreadErrorMode(
            SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX,
            &mut previous,
        );
    }
}

#[cfg(not(windows))]
fn suppress_child_error_dialog() {}

fn run_smoke(command: &str, executable: &Path, argument: &str, hint: Option<&str>) -> Result<()> {
    run_smoke_args(command, executable, &[argument], hint)
}

fn run_smoke_args(
    command: &str,
    executable: &Path,
    arguments: &[&str],
    hint: Option<&str>,
) -> Result<()> {
    suppress_child_error_dialog();
    let mut child = Command::new(executable);
    child.args(arguments);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        child.creation_flags(CREATE_NO_WINDOW);
    }

    let output = child.output()?;
    if output.status.success() {
        return Ok(());
    }

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let details = if !stderr.is_empty() {
        stderr
    } else if !stdout.is_empty() {
        stdout
    } else {
        "no output".into()
    };
    let hint = hint.map(|value| format!(" {value}")).unwrap_or_default();
    let args = arguments.join(" ");
    Err(NewEnvError::SmokeCheck(format!(
        "{command} {args} failed ({status}): {details}.{hint}",
        status = output.status
    )))
}

fn python_runtime_hint(version: &str) -> Option<&'static str> {
    version.starts_with("2.7").then_some(
        "Python 2.7 requires the Microsoft Visual C++ 2008 x64 runtime (MSVCR90.dll); install it and retry.",
    )
}

fn version_at_least(version: &str, major: u32, minor: u32) -> bool {
    let mut parts = version.split('.');
    let current_major = parts.next().and_then(|part| part.parse::<u32>().ok()).unwrap_or(0);
    let current_minor = parts.next().and_then(|part| part.parse::<u32>().ok()).unwrap_or(0);
    (current_major, current_minor) >= (major, minor)
}

fn vc_runtime_hint(version: &str) -> String {
    if version.starts_with("5.6") {
        "PHP 5.6 requires the VC++ 2012 x64 runtime (msvcr110.dll); install it and retry.".to_string()
    } else if version.starts_with("7.0") || version.starts_with("7.1") {
        "PHP 7.0/7.1 requires the VC++ 2015 x64 runtime; install it and retry.".to_string()
    } else if version.starts_with("7.") {
        "PHP 7.2-7.4 requires the VC++ 2015-2022 x64 runtime; install it and retry.".to_string()
    } else if version_at_least(version, 8, 6) {
        let detected = crate::runtime_libs::vc14_runtime_version()
            .unwrap_or_else(|| "未检测到".to_string());
        let (min_major, min_minor) = crate::runtime_libs::VC14_MIN_VERSION;
        format!(
            "PHP {version} 使用 VS2026 构建，需要 Visual C++ 2015-2026 x64 运行库 {min_major}.{min_minor} 或更新版本（当前检测到 {detected}）。请安装最新版 VC++ Redistributable（https://aka.ms/vc14/vc_redist.x64.exe）后重试。"
        )
    } else {
        "Ensure the required VC++ 2015-2022 x64 runtime is installed and retry.".to_string()
    }
}

fn verify_artifact(
    path: &Path,
    artifact: &ArtifactSpec,
    mut observer: Option<&mut dyn InstallObserver>,
) -> Result<bool> {
    let metadata = fs::metadata(path)?;
    if metadata.len() != artifact.size {
        return Ok(false);
    }

    let mut file = File::open(path)?;
    let mut hasher = <sha2::Sha256 as sha2::Digest>::new();
    let mut hashed = 0_u64;
    let mut buffer = [0_u8; 64 * 1024];
    if let Some(observer) = observer.as_mut() {
        observer.download(0, Some(artifact.size));
    }
    loop {
        if observer.as_ref().is_some_and(|observer| observer.cancelled()) {
            return Err(NewEnvError::Network("下载已暂停".into()));
        }
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        sha2::Digest::update(&mut hasher, &buffer[..read]);
        hashed += read as u64;
        if let Some(observer) = observer.as_mut() {
            observer.download(hashed, Some(artifact.size));
        }
    }
    let digest = sha2::Digest::finalize(hasher);
    let actual = digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok(actual.eq_ignore_ascii_case(&artifact.sha256))
}

fn ensure_archive(
    artifact: &ArtifactSpec,
    archive_path: &Path,
    observer: &mut dyn InstallObserver,
) -> Result<ArchiveSource> {
    if archive_path.exists() {
        if verify_artifact(archive_path, artifact, Some(&mut *observer))? {
            observer.phase("using cached archive (checksum matches)");
            let primary = primary_source(artifact)?;
            let url = primary.url.clone();
            observer.selected_source(&SourceProbe {
                id: "cache".into(),
                url: url.clone(),
                priority: primary.priority,
                bytes_per_sec: None,
                error: None,
            });
            return Ok(ArchiveSource {
                label: "cache".into(),
                url,
            });
        }
        fs::remove_file(archive_path)?;
    }

    let part_path = archive_path.with_extension("part");
    if part_path.exists() {
        let length = fs::metadata(&part_path)?.len();
        if length >= artifact.size {
            if length == artifact.size
                && verify_artifact(&part_path, artifact, Some(&mut *observer))?
            {
                fs::rename(&part_path, archive_path)?;
                observer.phase("completed partial download found in cache");
                let primary = primary_source(artifact)?;
                let url = primary.url.clone();
                observer.selected_source(&SourceProbe {
                    id: "cache".into(),
                    url: url.clone(),
                    priority: primary.priority,
                    bytes_per_sec: None,
                    error: None,
                });
                return Ok(ArchiveSource {
                    label: "cache".into(),
                    url,
                });
            }
            let _ = fs::remove_file(&part_path);
            observer.phase("invalid partial download discarded");
        } else if length > 0 {
            observer.phase("resuming partial download");
        }
    }

    let probes = if artifact.sources.len() > 1 {
        observer.probing(artifact.sources.len());
        let probes = source::probe_all(&artifact.sources);
        observer.probes(&probes);
        probes
    } else {
        artifact
            .sources
            .iter()
            .map(SourceProbe::from_source)
            .collect()
    };
    let ranked = source::rank(probes);
    if ranked.is_empty() {
        return Err(NewEnvError::NotFound(format!(
            "{} has no download sources",
            artifact.file_name
        )));
    }

    let mut last_error = None;
    for (index, probe) in ranked.iter().enumerate() {
        observer.selected_source(probe);
        match download_from(probe, &part_path, artifact, observer) {
            Ok(()) => {
                observer.phase("verifying checksum");
                if verify_artifact(&part_path, artifact, None)? {
                    fs::rename(&part_path, archive_path)?;
                    return Ok(ArchiveSource {
                        label: probe.id.clone(),
                        url: probe.url.clone(),
                    });
                }
                let _ = fs::remove_file(&part_path);
                observer.phase("checksum mismatch; downloaded file discarded");
                last_error = Some(NewEnvError::Checksum(format!(
                    "{} failed checksum after download",
                    artifact.file_name
                )));
            }
            Err(err) => {
                // Pausing surfaces here as an error from the download loop.
                // Treating it as a failed source would walk the whole ranked
                // list, flashing every source in the UI and re-trying each one
                // against an already-cancelled flag.
                if observer.cancelled() {
                    return Err(NewEnvError::Network("下载已暂停".into()));
                }
                observer.phase(&format!("source {} failed: {err}", probe.id));
                last_error = Some(err);
            }
        }

        if let Some(next) = ranked.get(index + 1) {
            observer.phase(&format!("falling back to {}", next.id));
        }
    }

    Err(last_error.unwrap_or_else(|| {
        NewEnvError::Network(format!("all sources failed for {}", artifact.file_name))
    }))
}

struct ArchiveSource {
    label: String,
    url: String,
}

struct CacheCleanupGuard(Vec<PathBuf>);

impl Drop for CacheCleanupGuard {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

fn primary_source(artifact: &ArtifactSpec) -> Result<&SourceSpec> {
    artifact
        .sources
        .iter()
        .min_by_key(|source| source.priority)
        .ok_or_else(|| {
            NewEnvError::NotFound(format!("{} has no download sources", artifact.file_name))
        })
}

fn download_from(
    probe: &SourceProbe,
    part_path: &Path,
    artifact: &ArtifactSpec,
    observer: &mut dyn InstallObserver,
) -> Result<()> {
    const ATTEMPTS: u32 = 2;

    for attempt in 1..=ATTEMPTS {
        match download_once(probe, part_path, artifact, observer) {
            Ok(()) => return Ok(()),
            Err(err) => {
                if attempt == ATTEMPTS {
                    return Err(err);
                }
                observer.phase("download interrupted; retrying from the last byte");
                std::thread::sleep(Duration::from_secs(u64::from(attempt)));
            }
        }
    }

    unreachable!("download attempts are always executed")
}

fn download_once(
    probe: &SourceProbe,
    part_path: &Path,
    artifact: &ArtifactSpec,
    observer: &mut dyn InstallObserver,
) -> Result<()> {
    let mut offset = fs::metadata(part_path).map(|meta| meta.len()).unwrap_or(0);
    if offset > artifact.size {
        let _ = fs::remove_file(part_path);
        offset = 0;
    }
    if offset == artifact.size {
        return Ok(());
    }

    let client = reqwest::blocking::Client::builder()
        .user_agent(crate::source::USER_AGENT)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(120))
        .build()?;
    let mut request = client.get(&probe.url);
    if offset > 0 {
        request = request.header(RANGE, format!("bytes={offset}-"));
    }
    let mut response = request
        .send()
        .map_err(|err| NewEnvError::Network(format!("GET {}: {err}", probe.url)))?;
    let status = response.status();

    if status == StatusCode::PARTIAL_CONTENT && offset > 0 {
        if let Some(value) = response
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
        {
            let valid = parse_content_range(value).is_some_and(|(start, total)| {
                start == offset && total.map(|total| total == artifact.size).unwrap_or(true)
            });
            if !valid {
                let _ = fs::remove_file(part_path);
                return Err(NewEnvError::Network(format!(
                    "{} returned an unexpected Content-Range",
                    probe.url
                )));
            }
        }
    } else if status.is_success() {
        if let Some(length) = response.content_length() {
            if length != artifact.size {
                let _ = fs::remove_file(part_path);
                return Err(NewEnvError::Network(format!(
                    "{} reported {length} bytes, expected {}",
                    probe.url, artifact.size
                )));
            }
        }
    }

    let (mut file, mut downloaded) = if status == StatusCode::PARTIAL_CONTENT {
        (
            OpenOptions::new()
                .append(true)
                .create(true)
                .open(part_path)?,
            offset,
        )
    } else if status.is_success() {
        if offset > 0 {
            let _ = fs::remove_file(part_path);
        }
        (File::create(part_path)?, 0)
    } else {
        return Err(NewEnvError::HttpStatus(format!(
            "{} returned HTTP {status}",
            probe.url
        )));
    };

    let total = artifact.size;
    observer.download(downloaded, Some(total));
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        if observer.cancelled() {
            return Err(NewEnvError::Network("下载已暂停".into()));
        }
        let read = response
            .read(&mut buffer)
            .map_err(|err| NewEnvError::Network(format!("reading {}: {err}", probe.url)))?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])?;
        downloaded += read as u64;
        observer.download(downloaded, Some(total));
    }
    file.flush()?;
    if downloaded != artifact.size {
        return Err(NewEnvError::Network(format!(
            "incomplete download: {downloaded} of {} bytes",
            artifact.size
        )));
    }
    Ok(())
}

fn is_package_metadata(path: &Path) -> bool {
    let mut components = path.components();
    let first = components
        .next()
        .map(|component| component.as_os_str().to_string_lossy().to_ascii_lowercase());
    let is_root_file = components.next().is_none();
    match first.as_deref() {
        Some("_rels") | Some("package") | Some("[content_types].xml") | Some(".signature.p7s") => {
            true
        }
        Some(name) if is_root_file && name.ends_with(".nuspec") => true,
        _ => false,
    }
}

fn parse_content_range(value: &str) -> Option<(u64, Option<u64>)> {
    let rest = value.strip_prefix("bytes ")?;
    let (range, total) = rest.split_once('/')?;
    let start = range.split('-').next()?.parse::<u64>().ok()?;
    let total = if total == "*" {
        None
    } else {
        Some(total.parse::<u64>().ok()?)
    };
    Some((start, total))
}

fn extract_archive(
    archive_path: &Path,
    destination: &Path,
    archive_kind: &str,
    strip_prefix: &str,
    target: Option<&str>,
    file_name: &str,
) -> Result<()> {
    match archive_kind {
        "zip" => extract_zip(archive_path, destination, strip_prefix),
        "tar.gz" => extract_tar_gz(archive_path, destination, strip_prefix),
        "file" => extract_file(archive_path, destination, target.unwrap_or(file_name)),
        other => Err(NewEnvError::Unsupported(format!(
            "unsupported archive format: {other}"
        ))),
    }
}

fn extract_file(archive_path: &Path, destination: &Path, target: &str) -> Result<()> {
    let name = Path::new(target);
    if name.components().count() != 1
        || target.is_empty()
        || target == "."
        || target == ".."
    {
        return Err(NewEnvError::Archive(format!(
            "invalid file target name: {target}"
        )));
    }
    fs::create_dir_all(destination)?;
    fs::copy(archive_path, destination.join(name))?;
    Ok(())
}

fn sanitize_tar_entry_path(path: &Path) -> Result<PathBuf> {
    use std::path::Component;

    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            _ => {
                return Err(NewEnvError::Archive(format!(
                    "tar entry has an unsafe path: {}",
                    path.display()
                )));
            }
        }
    }
    Ok(clean)
}

fn extract_tar_gz(archive_path: &Path, destination: &Path, strip_prefix: &str) -> Result<()> {
    let file = File::open(archive_path)?;
    let decoder = flate2::read::GzDecoder::new(file);
    let mut archive = tar::Archive::new(decoder);
    let strip = Path::new(strip_prefix);

    let entries = archive
        .entries()
        .map_err(|err| NewEnvError::Archive(err.to_string()))?;
    for entry in entries {
        let mut entry = entry.map_err(|err| NewEnvError::Archive(err.to_string()))?;
        let raw_path = entry
            .path()
            .map_err(|err| NewEnvError::Archive(err.to_string()))?
            .to_path_buf();
        let enclosed = sanitize_tar_entry_path(&raw_path)?;
        let relative = if strip_prefix.is_empty() {
            enclosed.clone()
        } else if let Ok(relative) = enclosed.strip_prefix(strip) {
            relative.to_path_buf()
        } else {
            return Err(NewEnvError::Archive(format!(
                "tar entry {} does not match stripPrefix {strip_prefix}",
                enclosed.display()
            )));
        };
        if relative.as_os_str().is_empty() {
            continue;
        }

        let output = destination.join(relative);
        let entry_type = entry.header().entry_type();
        if entry_type.is_dir() {
            fs::create_dir_all(&output)?;
            continue;
        }
        if !entry_type.is_file() {
            return Err(NewEnvError::Archive(format!(
                "tar entry {} is not a regular file or directory",
                enclosed.display()
            )));
        }
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut output_file = File::create(&output)?;
        std::io::copy(&mut entry, &mut output_file)?;
    }

    Ok(())
}

fn extract_zip(archive_path: &Path, destination: &Path, strip_prefix: &str) -> Result<()> {
    let file = File::open(archive_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let strip = Path::new(strip_prefix);

    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let enclosed = entry
            .enclosed_name()
            .ok_or_else(|| NewEnvError::Archive("zip entry has an unsafe path".into()))?
            .to_path_buf();
        let relative = if strip_prefix.is_empty() {
            enclosed
        } else if let Ok(relative) = enclosed.strip_prefix(strip) {
            relative.to_path_buf()
        } else if is_package_metadata(&enclosed) {
            continue;
        } else {
            return Err(NewEnvError::Archive(format!(
                "zip entry {} does not match stripPrefix {strip_prefix}",
                enclosed.display()
            )));
        };

        if relative.as_os_str().is_empty() {
            continue;
        }

        let output = destination.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&output)?;
            continue;
        }

        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut output_file = File::create(&output)?;
        std::io::copy(&mut entry, &mut output_file)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn php_default_ini_enables_composer_extensions() {
        let root = std::env::temp_dir().join(format!("newenv-php-ini-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("php.ini-development"),
            ";extension_dir = \"ext\"\r\n;extension=openssl\r\n;extension=mbstring\r\n;extension=zip\r\n;extension=fileinfo\r\nmemory_limit = 128M\r\n",
        )
        .unwrap();

        PhpAdapter
            .post_install(&root, &["php-ini-development".to_string()])
            .unwrap();
        let php_ini = fs::read_to_string(root.join("php.ini")).unwrap();
        assert!(php_ini.contains("extension_dir = \"ext\""));
        assert!(php_ini.contains("extension=openssl"));
        assert!(php_ini.contains("extension=mbstring"));
        assert!(php_ini.contains("extension=zip"));
        assert!(php_ini.contains("extension=fileinfo"));
        assert!(php_ini.contains("memory_limit = 128M"));

        PhpAdapter
            .post_install(&root, &["php-ini-development".to_string()])
            .unwrap();
        let php_ini_again = fs::read_to_string(root.join("php.ini")).unwrap();
        assert_eq!(php_ini_again.matches("extension=openssl").count(), 1);

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn python_commands_include_python3_only_for_python3_runtime() {
        let root = std::env::temp_dir().join(format!(
            "newenv-python-commands-{}",
            std::process::id()
        ));
        let py2 = root.join("py2");
        let py3 = root.join("py3");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&py2).unwrap();
        fs::create_dir_all(&py3).unwrap();
        fs::write(py2.join("python27.dll"), b"").unwrap();
        fs::write(py3.join("python3.dll"), b"").unwrap();

        let py2_commands = PythonAdapter.commands(&py2);
        assert_eq!(py2_commands.len(), 1);
        assert_eq!(py2_commands.get("python").map(String::as_str), Some("python.exe"));
        assert!(!py2_commands.contains_key("python3"));
        assert!(!py2_commands.contains_key("pip"));

        fs::create_dir_all(py2.join("Lib").join("site-packages").join("pip")).unwrap();
        let py2_pip_commands = PythonAdapter.commands(&py2);
        assert_eq!(py2_pip_commands.len(), 2);
        assert_eq!(
            py2_pip_commands.get("pip").map(String::as_str),
            Some("python.exe")
        );
        assert!(!py2_pip_commands.contains_key("python3"));
        assert!(!py2_pip_commands.contains_key("pip3"));

        let py3_commands = PythonAdapter.commands(&py3);
        assert_eq!(py3_commands.len(), 2);
        assert_eq!(
            py3_commands.get("python3").map(String::as_str),
            Some("python.exe")
        );
        assert!(!py3_commands.contains_key("pip"));

        fs::create_dir_all(py3.join("Lib").join("site-packages").join("pip")).unwrap();
        let standalone_commands = PythonAdapter.commands(&py3);
        assert_eq!(standalone_commands.len(), 4);
        assert_eq!(
            standalone_commands.get("pip").map(String::as_str),
            Some("python.exe")
        );
        assert_eq!(
            standalone_commands.get("pip3").map(String::as_str),
            Some("python.exe")
        );

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn extract_file_copies_named_target_and_rejects_unsafe_names() {
        let root = std::env::temp_dir().join(format!(
            "newenv-python-file-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let source = root.join("composer-download.phar");
        let payload = b"#!/usr/bin/env php\n<?php\n";
        fs::write(&source, payload).unwrap();
        let destination = root.join("staging");

        extract_archive(
            &source,
            &destination,
            "file",
            "",
            Some("composer.phar"),
            "composer-download.phar",
        )
        .unwrap();
        assert_eq!(
            fs::read(destination.join("composer.phar")).unwrap(),
            payload
        );
        assert!(extract_archive(
            &source,
            &destination,
            "file",
            "",
            Some("../escape.phar"),
            "composer-download.phar",
        )
        .is_err());

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn extract_tar_gz_applies_strip_prefix_and_rejects_unsafe_entries() {
        let root = std::env::temp_dir().join(format!(
            "newenv-python-tar-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let archive_path = root.join("sample.tar.gz");

        {
            let file = File::create(&archive_path).unwrap();
            let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::default());
            let mut builder = tar::Builder::new(encoder);
            let mut header = tar::Header::new_gnu();
            header.set_size(5);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, "python/Scripts/tool.txt", &b"hello"[..])
                .unwrap();
            let encoder = builder.into_inner().unwrap();
            encoder.finish().unwrap();
        }

        let destination = root.join("out");
        fs::create_dir_all(&destination).unwrap();
        extract_tar_gz(&archive_path, &destination, "python/").unwrap();
        assert_eq!(
            fs::read_to_string(destination.join("Scripts").join("tool.txt")).unwrap(),
            "hello"
        );

        assert!(sanitize_tar_entry_path(Path::new("python/../escape.txt")).is_err());
        assert!(sanitize_tar_entry_path(Path::new("/absolute/escape.txt")).is_err());
        assert!(sanitize_tar_entry_path(Path::new("python/Scripts/../tool.txt")).is_err());
        assert_eq!(
            sanitize_tar_entry_path(Path::new("python/Scripts/tool.txt")).unwrap(),
            PathBuf::from("python").join("Scripts").join("tool.txt")
        );

        let bad_path = root.join("bad.tar.gz");
        {
            let file = File::create(&bad_path).unwrap();
            let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::default());
            let mut builder = tar::Builder::new(encoder);
            let mut header = tar::Header::new_gnu();
            header.set_size(4);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, "other/escape.txt", &b"evil"[..])
                .unwrap();
            let encoder = builder.into_inner().unwrap();
            encoder.finish().unwrap();
        }
        let bad_destination = root.join("bad-out");
        fs::create_dir_all(&bad_destination).unwrap();
        assert!(extract_tar_gz(&bad_path, &bad_destination, "python/").is_err());
        assert!(!bad_destination.join("escape.txt").exists());

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn nuget_metadata_entries_are_ignored_outside_strip_prefix() {
        for metadata in [
            "_rels/.rels",
            "python2.nuspec",
            "[Content_Types].xml",
            ".signature.p7s",
            "package/services/metadata/core-properties/test.psmdcp",
        ] {
            assert!(
                is_package_metadata(Path::new(metadata)),
                "{metadata} should be treated as package metadata"
            );
        }
        assert!(!is_package_metadata(Path::new("tools/python.exe")));
        assert!(!is_package_metadata(Path::new("tools/python2.nuspec")));
    }
}

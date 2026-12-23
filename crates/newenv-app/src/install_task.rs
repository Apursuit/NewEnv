use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use async_channel::Sender;
use newenv_core::{InstallObserver, JavaHomeChange, SourceProbe};

pub type CancelFlag = Arc<AtomicBool>;

pub fn new_cancel_flag() -> CancelFlag {
    Arc::new(AtomicBool::new(false))
}

pub enum InstallEvent {
    Source {
        id: u64,
        label: String,
        url: String,
    },
    Download {
        id: u64,
        downloaded: u64,
        total: Option<u64>,
        speed: u64,
    },
    Phase {
        id: u64,
        phase: String,
    },
    Finished {
        id: u64,
        result: Result<InstallOutcome, String>,
        /// The flag this run was started with. A paused job may be resumed
        /// before its worker exits, so the UI must ignore events from a
        /// superseded run.
        cancel: CancelFlag,
    },
}

pub enum UninstallEvent {
    Finished(Result<UninstallOutcome, String>),
}

pub struct UninstallOutcome {
    pub runtime: &'static str,
    pub version: String,
    pub was_active: bool,
    pub java_home: Option<JavaHomeChange>,
    pub warning: Option<String>,
}

pub struct InstallOutcome {
    pub runtime: &'static str,
    pub version: String,
    pub source_label: String,
    pub source_url: String,
    pub warnings: Vec<String>,
}

struct EventSink {
    id: u64,
    tx: Sender<InstallEvent>,
    cancel: CancelFlag,
    last_download: Instant,
    last_speed_at: Option<Instant>,
    last_bytes: u64,
}

impl EventSink {
    fn new(id: u64, tx: Sender<InstallEvent>, cancel: CancelFlag) -> Self {
        Self {
            id,
            tx,
            cancel,
            last_download: Instant::now(),
            last_speed_at: None,
            last_bytes: 0,
        }
    }

    fn send(&self, event: InstallEvent) {
        let _ = self.tx.send_blocking(event);
    }

    fn cancel_flag(&self) -> CancelFlag {
        self.cancel.clone()
    }

    fn reset_speed(&mut self) {
        self.last_speed_at = None;
        self.last_bytes = 0;
    }
}

impl InstallObserver for EventSink {
    fn download(&mut self, downloaded: u64, total: Option<u64>) {
        let now = Instant::now();
        let finished = total.map(|value| downloaded >= value).unwrap_or(false);
        let first_sample = self.last_speed_at.is_none();
        if !first_sample
            && !finished
            && now.duration_since(self.last_download) < Duration::from_millis(150)
        {
            return;
        }
        let speed = match self.last_speed_at {
            Some(at) if downloaded > self.last_bytes => {
                let elapsed = now.duration_since(at).as_secs_f64();
                if elapsed > 0.0 {
                    ((downloaded - self.last_bytes) as f64 / elapsed) as u64
                } else {
                    0
                }
            }
            _ => 0,
        };
        self.last_bytes = downloaded;
        self.last_speed_at = Some(now);
        self.last_download = now;
        self.send(InstallEvent::Download {
            id: self.id,
            downloaded,
            total,
            speed,
        });
    }

    fn phase(&mut self, phase: &str) {
        self.reset_speed();
        self.send(InstallEvent::Phase {
            id: self.id,
            phase: phase.to_string(),
        });
    }

    fn selected_source(&mut self, probe: &SourceProbe) {
        self.reset_speed();
        self.send(InstallEvent::Source {
            id: self.id,
            label: probe.id.clone(),
            url: probe.url.clone(),
        });
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

pub fn spawn(
    id: u64,
    runtime: &'static str,
    version: String,
    variant: String,
    install_root: PathBuf,
    cancel: CancelFlag,
    tx: Sender<InstallEvent>,
) {
    std::thread::spawn(move || {
        let mut sink = EventSink::new(id, tx.clone(), cancel);
        let result = match runtime {
            "php" => newenv_core::install_php_with_progress(&version, &variant, &mut sink),
            "python" => newenv_core::install_python_with_progress(&version, &variant, &mut sink),
            "go" => newenv_core::install_go_with_progress(&version, &variant, &mut sink),
            "java" => newenv_core::install_java_with_progress(&version, &variant, &mut sink),
            "nginx" => newenv_core::install_nginx_with_progress(&version, &variant, &mut sink),
            "tomcat" => newenv_core::install_tomcat_with_progress(&version, &variant, &mut sink),
            "caddy" => newenv_core::install_caddy_with_progress(&version, &variant, &mut sink),
            "mariadb" => {
                newenv_core::install_mariadb_with_progress(&version, &variant, &mut sink)
            }
            "postgresql" => {
                newenv_core::install_postgresql_with_progress(&version, &variant, &mut sink)
            }
            "sqlite" => newenv_core::install_sqlite_with_progress(&version, &variant, &mut sink),
            "nodejs" => {
                newenv_core::install_nodejs_with_progress(&version, &variant, &mut sink)
            }
            "mysql" => newenv_core::install_mysql_with_progress(&version, &variant, &mut sink),
            "llvm-mingw" => {
                newenv_core::install_llvm_mingw_with_progress(&version, &variant, &mut sink)
            }
            "maven" => newenv_core::install_maven_with_progress(&version, &variant, &mut sink),
            "composer" => {
                newenv_core::install_composer_with_progress(&version, &variant, &mut sink)
            }
            _ => unreachable!("runtime is validated by RuntimeTab"),
        };

        let result = result
            .map(|result| {
                let warnings = ensure_shims(runtime, &install_root);
                InstallOutcome {
                    runtime,
                    version: result.version,
                    source_label: result.source_label,
                    source_url: result.source_url,
                    warnings,
                }
            })
            .map_err(|err| err.to_string());

        let _ = tx.send_blocking(InstallEvent::Finished {
            id,
            result,
            cancel: sink.cancel_flag(),
        });
    });
}

pub fn spawn_uninstall(
    runtime: &'static str,
    version: String,
    variant: String,
    active: bool,
    tx: Sender<UninstallEvent>,
) {
    std::thread::spawn(move || {
        let result = match runtime {
            "php" => newenv_core::uninstall_php(&version, &variant, active),
            "python" => newenv_core::uninstall_python(&version, &variant, active),
            "go" => newenv_core::uninstall_go(&version, &variant, active),
            "java" => newenv_core::uninstall_java(&version, &variant, active),
            "nginx" => newenv_core::uninstall_nginx(&version, &variant, active),
            "tomcat" => newenv_core::uninstall_tomcat(&version, &variant, active),
            "caddy" => newenv_core::uninstall_caddy(&version, &variant, active),
            "mariadb" => newenv_core::uninstall_mariadb(&version, &variant, active),
            "postgresql" => newenv_core::uninstall_postgresql(&version, &variant, active),
            "sqlite" => newenv_core::uninstall_sqlite(&version, &variant, active),
            "nodejs" => newenv_core::uninstall_nodejs(&version, &variant, active),
            "mysql" => newenv_core::uninstall_mysql(&version, &variant, active),
            "llvm-mingw" => newenv_core::uninstall_llvm_mingw(&version, &variant, active),
            "maven" => newenv_core::uninstall_maven(&version, &variant, active),
            "composer" => newenv_core::uninstall_composer(&version, &variant, active),
            _ => unreachable!("runtime is validated by RuntimeTab"),
        };

        let result = result
            .map(|result| UninstallOutcome {
                runtime,
                version: result.version,
                was_active: result.was_active,
                java_home: result.java_home,
                warning: result.warning,
            })
            .map_err(|err| err.to_string());

        let _ = tx.send_blocking(UninstallEvent::Finished(result));
    });
}

pub fn ensure_shims(runtime: &str, install_root: &Path) -> Vec<String> {
    let Some(names) = newenv_core::command_names(runtime) else {
        return vec![format!("未知运行时 {runtime}，shim 未创建")];
    };

    let bin = install_root.join("bin");
    if names
        .iter()
        .all(|name| bin.join(format!("{name}.exe")).is_file())
    {
        return Vec::new();
    }

    let Some(source) = newenv_core::find_shim_source(install_root) else {
        return vec![
            "未找到 newenv.exe，shim 未创建；请先运行一次 CLI 安装或 `newenv init`".into(),
        ];
    };
    let source = newenv_core::ensure_binary(install_root, &source).unwrap_or(source);

    match newenv_core::ensure_shims(install_root, runtime, &source) {
        Ok(_) => {
            if runtime == "python" {
                if let Err(err) = newenv_core::refresh_python_script_shims(install_root) {
                    return vec![format!("Python 命令刷新失败：{err}")];
                }
            }
            Vec::new()
        }
        Err(err) => vec![format!("shim 创建失败：{err}")],
    }
}

use devhub_core::{
    SourceProbe, add_path_entry,
    config::{Config, InitOptions, PathMode, init},
    format_bytes,
    install::{
        InstallObserver, JavaHomeChange, install_go_with_progress, install_java_with_progress,
        install_llvm_mingw_with_progress, install_mariadb_with_progress,
        install_mysql_with_progress, install_nginx_with_progress, install_nodejs_with_progress,
        install_caddy_with_progress, install_php_with_progress, install_postgresql_with_progress,
        install_python_with_progress, install_sqlite_with_progress, install_tomcat_with_progress,
        uninstall_caddy, uninstall_go, uninstall_java, uninstall_llvm_mingw, uninstall_mariadb,
        uninstall_mysql, uninstall_nginx, uninstall_nodejs, uninstall_php, uninstall_postgresql,
        uninstall_python, uninstall_sqlite, uninstall_tomcat, use_caddy, use_go, use_java,
        use_llvm_mingw, use_mariadb, use_mysql, use_nginx, use_nodejs, use_php, use_postgresql,
        use_python, use_sqlite, use_tomcat,
    },
    read_java_home, remove_path_entry,
    state::State,
};
use std::{
    env,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    process::{self, Command},
    time::{Duration, Instant},
};

fn main() {
    if let Some((runtime, command_name)) = shim_target() {
        process::exit(run_shim(runtime, command_name));
    }

    let args: Vec<String> = env::args().skip(1).collect();
    process::exit(run(args));
}

fn run(args: Vec<String>) -> i32 {
    if args.is_empty() {
        print_help();
        return 0;
    }

    match args[0].as_str() {
        "init" => cmd_init(&args[1..]),
        "uninstall-cleanup" => cmd_uninstall_cleanup(),
        "installer-sync" => {
            let result = (|| -> devhub_core::error::Result<()> {
                let root = devhub_core::config::default_install_root()?;
                if !root.join("config/state.json").exists() && !root.join("config/state.json.bak").exists() {
                    return Ok(());
                }
                let state = State::load(&root)?;
                let source = devhub_core::ensure_binary(&root, &root.join("devhub.exe"))?;
                for runtime in state.active.keys() {
                    devhub_core::ensure_shims(&root, runtime, &source)?;
                }
                Ok(())
            })();
            match result { Ok(()) => 0, Err(e) => { eprintln!("{e}"); 1 } }
        },
        "installer-check" => {
            let Some(root) = args.get(1).map(PathBuf::from) else { return 2; };
            if !root.is_absolute() { return 2; }
            if !devhub_core::site_runtime::processes_using_executable_root(&root).is_empty() {
                eprintln!("请先停止运行时并正常退出 DevHub");
                return 1;
            }
            0
        },
        "install" => cmd_install(&args[1..]),
        "use" => cmd_use(&args[1..]),
        "unuse" | "deactivate" => cmd_unuse(&args[1..]),
        "caddy-site" => cmd_caddy_site(&args[1..]),
        "uninstall" => cmd_uninstall(&args[1..]),
        "config" => cmd_config(&args[1..]),
        "list" => cmd_list(),
        "doctor" => cmd_doctor(),
        "--help" | "-h" => {
            print_help();
            0
        }
        "--version" | "-V" => {
            println!("devhub {}", env!("CARGO_PKG_VERSION"));
            0
        }
        other => {
            eprintln!("unknown command: {other}");
            print_help();
            2
        }
    }
}

fn cmd_init(args: &[String]) -> i32 {
    let mut path_mode = PathMode::Skip;

    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--help" | "-h" => {
                print_help();
                return 0;
            }
            "--path" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("--path requires skip or add");
                    return 2;
                };
                path_mode = match value.as_str() {
                    "skip" => PathMode::Skip,
                    "add" => PathMode::Add,
                    other => {
                        eprintln!("unsupported --path value: {other}");
                        return 2;
                    }
                };
            }
            value if value.starts_with("--path=") => {
                path_mode = match &value["--path=".len()..] {
                    "skip" => PathMode::Skip,
                    "add" => PathMode::Add,
                    other => {
                        eprintln!("unsupported --path value: {other}");
                        return 2;
                    }
                };
            }
            other => {
                eprintln!("unknown init argument: {other}");
                return 2;
            }
        }
        index += 1;
    }

    match init(InitOptions {
        install_root: None,
        path_mode,
    }) {
        Ok(config) => {
            let cli = config.install_root.join("devhub.exe");
            let source = if cli.is_file() {
                cli
            } else {
                env::current_exe().unwrap_or_else(|_| config.install_root.join("devhub.exe"))
            };
            if let Err(err) = devhub_core::ensure_binary(&config.install_root, &source) {
                print_warning(&format!("devhub.exe 未能放入 bin：{err}"));
            }
            println!("initialized");
            println!("  install root: {}", config.install_root.display());
            println!("  bootstrap:    {}", config.bootstrap_path.display());
            println!(
                "  path:         {}",
                if path_mode == PathMode::Add {
                    "added to user PATH (open a new terminal)"
                } else {
                    "skipped"
                }
            );
            println!("next: devhub doctor");
            0
        }
        Err(err) => {
            eprintln!("init failed: {err}");
            1
        }
    }
}

fn cmd_uninstall_cleanup() -> i32 {
    let install_root = match devhub_core::config::default_install_root() {
        Ok(root) => root,
        Err(err) => {
            eprintln!("uninstall cleanup failed: {err}");
            return 1;
        }
    };
    if !devhub_core::site_runtime::processes_blocking_uninstall(&install_root).is_empty() {
        eprintln!("请先停止运行时并正常退出 DevHub");
        return 1;
    }
    match devhub_core::cleanup_environment_for_uninstall(&install_root) {
        Ok(()) => 0,
        Err(err) => {
            eprintln!("uninstall cleanup warning: {err}");
            1
        }
    }
}

fn cmd_install(args: &[String]) -> i32 {
    if args.first().map(String::as_str) == Some("--help") {
        println!("usage: devhub install <php|python|go|java|nginx|tomcat|caddy|mariadb|postgresql|sqlite|nodejs|mysql|llvm-mingw> <version> [--variant <id>]");
        return 0;
    }
    let Some(runtime) = args.first().map(String::as_str) else {
        eprintln!("usage: devhub install <php|python|go|java|nginx|tomcat|caddy|mariadb|postgresql|sqlite|nodejs|mysql|llvm-mingw> <version> [--variant <id>]");
        return 2;
    };
    let Some(fallback_variant) = default_variant(runtime) else {
        eprintln!("MVP only supports: php, python, go, java, nginx, tomcat, caddy, mariadb, postgresql, sqlite, nodejs, mysql, llvm-mingw");
        return 2;
    };
    let Some(version) = args.get(1) else {
        eprintln!("usage: devhub install {runtime} <version> [--variant {fallback_variant}]");
        return 2;
    };
    let default_variant = devhub_core::runtime_version_variant(runtime, version)
        .ok()
        .flatten()
        .unwrap_or_else(|| fallback_variant.to_string());
    let Some(variant) = parse_variant(&args[2..], &default_variant) else {
        return 2;
    };

    print_phase(&format!("installing {runtime} {version} ({variant})"));
    let artifact = match devhub_core::runtime_artifact(runtime, version, &variant) {
        Ok(artifact) => artifact,
        Err(err) => {
            eprintln!("install failed: {err}");
            return 1;
        }
    };
    if artifact.channel == "legacy" {
        let message = if runtime == "go" {
            format!(
                "go {version} is outside the two most recent Go releases and no longer receives fixes; use it only for projects that pin it"
            )
        } else {
            format!(
                "{runtime} {version} is a legacy/EOL build; use it only in an isolated VM or research environment"
            )
        };
        print_warning(&message);
        if runtime == "php" && matches!(version.as_str(), "5.5.38" | "5.6.40") {
            print_warning("PHP 5.5/5.6 requires the VC++ 2012 x64 runtime (msvcr110.dll)");
        }
        if runtime == "php" && matches!(version.as_str(), "7.0.33" | "7.1.33") {
            print_warning("PHP 7.0/7.1 requires the VC++ 2015 x64 runtime");
        }
        if runtime == "python" {
            if version.starts_with("2.7") {
                print_warning(
                    "Python 2.7 is EOL and requires the VC++ 2008 x64 runtime (MSVCR90.dll); it does not include pip/venv",
                );
            } else {
                print_warning("Python legacy builds are EOL and do not include pip/venv");
            }
        }
    }

    let mut observer = CliInstallObserver {
        bar: DownloadBar::new(),
    };
    let result = match runtime {
        "php" => install_php_with_progress(version, &variant, &mut observer),
        "python" => install_python_with_progress(version, &variant, &mut observer),
        "go" => install_go_with_progress(version, &variant, &mut observer),
        "java" => install_java_with_progress(version, &variant, &mut observer),
        "nginx" => install_nginx_with_progress(version, &variant, &mut observer),
        "tomcat" => install_tomcat_with_progress(version, &variant, &mut observer),
        "caddy" => install_caddy_with_progress(version, &variant, &mut observer),
        "mariadb" => install_mariadb_with_progress(version, &variant, &mut observer),
        "postgresql" => install_postgresql_with_progress(version, &variant, &mut observer),
        "sqlite" => install_sqlite_with_progress(version, &variant, &mut observer),
        "nodejs" => install_nodejs_with_progress(version, &variant, &mut observer),
        "mysql" => install_mysql_with_progress(version, &variant, &mut observer),
        "llvm-mingw" => install_llvm_mingw_with_progress(version, &variant, &mut observer),
        _ => unreachable!("runtime was checked above"),
    };
    observer.bar.finish();

    match result {
        Ok(result) => {
            print_success(&format!("installed {runtime} {}", result.version));
            println!("  variant: {}", result.variant);
            println!("  path:    {}", result.path.display());
            let source_text = devhub_core::format_source_label(
                &result.source_label,
                &result.source_url,
                Some(display_runtime(runtime)),
            );
            println!("  source:  {source_text}");
            println!("  state:   installed (inactive)");
            match ensure_runtime_shims(runtime) {
                Ok(shims) => {
                    for shim in shims {
                        println!("  shim:    {}", shim.display());
                    }
                }
                Err(err) => print_warning(&format!("{runtime} shim could not be installed: {err}")),
            }
            println!(
                "next: devhub use {runtime} {} --variant {}",
                result.version, result.variant
            );
            0
        }
        Err(err) => {
            print_error(&format!("install failed: {err}"));
            1
        }
    }
}

fn cmd_use(args: &[String]) -> i32 {
    if args.first().map(String::as_str) == Some("--help") {
        println!("usage: devhub use <php|python|go|java|nginx|tomcat|caddy|mariadb|postgresql|sqlite|nodejs|mysql|llvm-mingw> <version> [--variant <id>]");
        return 0;
    }
    let Some(runtime) = args.first().map(String::as_str) else {
        eprintln!("usage: devhub use <php|python|go|java|nginx|tomcat|caddy|mariadb|postgresql|sqlite|nodejs|mysql|llvm-mingw> <version> [--variant <id>]");
        return 2;
    };
    let Some(fallback_variant) = default_variant(runtime) else {
        eprintln!("MVP only supports: php, python, go, java, nginx, tomcat, caddy, mariadb, postgresql, sqlite, nodejs, mysql, llvm-mingw");
        return 2;
    };
    let Some(version) = args.get(1) else {
        eprintln!("usage: devhub use {runtime} <version> [--variant {fallback_variant}]");
        return 2;
    };
    let default_variant = devhub_core::runtime_version_variant(runtime, version)
        .ok()
        .flatten()
        .unwrap_or_else(|| fallback_variant.to_string());
    let Some(variant) = parse_variant(&args[2..], &default_variant) else {
        return 2;
    };

    if runtime == "java" {
        return match use_java(version, &variant) {
            Ok(result) => print_use_success(
                runtime,
                version,
                &variant,
                &result.config,
                Some(&result.java_home),
            ),
            Err(err) => {
                eprintln!("use failed: {err}");
                1
            }
        };
    }

    let result = match runtime {
        "php" => use_php(version, &variant),
        "python" => use_python(version, &variant),
        "go" => use_go(version, &variant),
        "nginx" => use_nginx(version, &variant),
        "tomcat" => use_tomcat(version, &variant),
        "caddy" => use_caddy(version, &variant),
        "mariadb" => use_mariadb(version, &variant),
        "postgresql" => use_postgresql(version, &variant),
        "sqlite" => use_sqlite(version, &variant),
        "nodejs" => use_nodejs(version, &variant),
        "mysql" => use_mysql(version, &variant),
        "llvm-mingw" => use_llvm_mingw(version, &variant),
        _ => unreachable!("runtime was checked above"),
    };

    match result {
        Ok(config) => print_use_success(runtime, version, &variant, &config, None),
        Err(err) => {
            eprintln!("use failed: {err}");
            1
        }
    }
}

/// Stop using a runtime's active version. Shims stay in place and report
/// "installed but not active" until a version is enabled again.
fn cmd_unuse(args: &[String]) -> i32 {
    let usage = "usage: devhub unuse <php|python|go|java|nginx|tomcat|caddy|mariadb|postgresql|sqlite|nodejs|mysql|llvm-mingw>";
    if args.first().map(String::as_str) == Some("--help") {
        println!("{usage}");
        return 0;
    }
    let Some(runtime) = args.first().map(String::as_str) else {
        eprintln!("{usage}");
        return 2;
    };
    if default_variant(runtime).is_none() {
        eprintln!("{usage}");
        return 2;
    }

    match devhub_core::deactivate_runtime(runtime) {
        Ok(config) => {
            println!("stopped {runtime}");
            println!("  bin:   {}", config.bin_dir().display());
            0
        }
        Err(err) => {
            eprintln!("unuse failed: {err}");
            1
        }
    }
}

fn print_use_success(    runtime: &str,
    version: &str,
    variant: &str,
    config: &Config,
    java_home: Option<&JavaHomeChange>,
) -> i32 {
    println!("active: {runtime} {version} ({variant})");
    println!("  install root: {}", config.install_root.display());
    if let Some(change) = java_home {
        if change.adopted {
            match change.previous.as_deref() {
                Some(value) => print_warning(&format!(
                    "JAVA_HOME 已被接管：{value} → {}；原值已备份，停用或卸载 Java 时恢复。",
                    change.managed_path.display()
                )),
                None => print_warning(&format!(
                    "JAVA_HOME 此前未设置，已设为 {}；停用或卸载 Java 时会清除。",
                    change.managed_path.display()
                )),
            }
        } else {
            println!("  JAVA_HOME:   {}", change.managed_path.display());
        }
    }
    match ensure_runtime_shims(runtime) {
        Ok(shims) => {
            for shim in shims {
                println!("  shim:        {}", shim.display());
            }
        }
        Err(err) => {
            eprintln!("shim failed: {err}");
            return 1;
        }
    }
    0
}

fn cmd_uninstall(args: &[String]) -> i32 {
    if args.first().map(String::as_str) == Some("--help") {
        println!(
            "usage: devhub uninstall <php|python|go|java|nginx|tomcat|caddy|mariadb|postgresql|sqlite|nodejs|mysql|llvm-mingw> <version> [--variant <id>] [--deactivate]"
        );
        return 0;
    }
    let Some(runtime) = args.first().map(String::as_str) else {
        eprintln!(
            "usage: devhub uninstall <php|python|go|java|nginx|tomcat|caddy|mariadb|postgresql|sqlite|nodejs|mysql|llvm-mingw> <version> [--variant <id>] [--deactivate]"
        );
        return 2;
    };
    let Some(fallback_variant) = default_variant(runtime) else {
        eprintln!("MVP only supports: php, python, go, java, nginx, tomcat, caddy, mariadb, postgresql, sqlite, nodejs, mysql, llvm-mingw");
        return 2;
    };
    let Some(version) = args.get(1) else {
        eprintln!(
            "usage: devhub uninstall {runtime} <version> [--variant {fallback_variant}] [--deactivate]"
        );
        return 2;
    };

    let mut variant = devhub_core::runtime_version_variant(runtime, version)
        .ok()
        .flatten()
        .unwrap_or_else(|| fallback_variant.to_string());
    let mut deactivate = false;
    let mut index = 2;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--variant" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("--variant requires a value");
                    return 2;
                };
                variant = value.clone();
            }
            "--deactivate" => deactivate = true,
            "--help" | "-h" => {
                println!(
                    "usage: devhub uninstall {runtime} <version> [--variant {variant}] [--deactivate]"
                );
                return 0;
            }
            value if value.starts_with("--variant=") => {
                variant = value["--variant=".len()..].to_string();
            }
            other => {
                eprintln!("unknown uninstall argument: {other}");
                return 2;
            }
        }
        index += 1;
    }

    let result = match runtime {
        "php" => uninstall_php(version, &variant, deactivate),
        "python" => uninstall_python(version, &variant, deactivate),
        "go" => uninstall_go(version, &variant, deactivate),
        "java" => uninstall_java(version, &variant, deactivate),
        "nginx" => uninstall_nginx(version, &variant, deactivate),
        "tomcat" => uninstall_tomcat(version, &variant, deactivate),
        "caddy" => uninstall_caddy(version, &variant, deactivate),
        "mariadb" => uninstall_mariadb(version, &variant, deactivate),
        "postgresql" => uninstall_postgresql(version, &variant, deactivate),
        "sqlite" => uninstall_sqlite(version, &variant, deactivate),
        "nodejs" => uninstall_nodejs(version, &variant, deactivate),
        "mysql" => uninstall_mysql(version, &variant, deactivate),
        "llvm-mingw" => uninstall_llvm_mingw(version, &variant, deactivate),
        _ => unreachable!("runtime was checked above"),
    };

    match result {
        Ok(result) => {
            println!(
                "uninstalled {runtime} {} ({})",
                result.version, result.variant
            );
            if result.was_active {
                println!("  active:      cleared (deactivated)");
            }
            if let Some(change) = &result.java_home {
                if change.restored {
                    match &change.previous {
                        Some(value) => println!("  JAVA_HOME:   restored to {value}"),
                        None => println!("  JAVA_HOME:   removed (was unset before DevHub)"),
                    }
                } else if change.left_unchanged {
                    println!("  JAVA_HOME:   left unchanged (modified outside DevHub)");
                }
            }
            if result.last_runtime
                && devhub_core::command_names(runtime)
                    .is_some_and(|names| !names.is_empty())
            {
                println!(
                    "  {runtime} shim: {}",
                    if result.shim_removed {
                        "removed"
                    } else {
                        "still present"
                    }
                );
            }
            if let Some(warning) = result.warning {
                eprintln!("warning: {warning}");
            }
            0
        }
        Err(err) => {
            eprintln!("uninstall failed: {err}");
            1
        }
    }
}

fn cmd_config(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("show") => cmd_config_show(),
        Some("path") => cmd_config_path(&args[1..]),
        _ => {
            eprintln!("usage: devhub config show | devhub config path add|remove");
            2
        }
    }
}

fn cmd_config_show() -> i32 {
    match Config::load() {
        Ok(config) => {
            println!("install root: {}", config.install_root.display());
            println!("bootstrap:    {}", config.bootstrap_path.display());
            println!("bin:          {}", config.bin_dir().display());
            println!(
                "user PATH contains bin: {}",
                if config.path_contains_bin() {
                    "yes"
                } else {
                    "no"
                }
            );
            println!(
                "JAVA_HOME:    {}",
                read_java_home()
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "(unset)".into())
            );
            0
        }
        Err(err) => {
            eprintln!("config failed: {err}");
            1
        }
    }
}

fn cmd_config_path(args: &[String]) -> i32 {
    let Some(action) = args.first().map(String::as_str) else {
        eprintln!("usage: devhub config path add|remove");
        return 2;
    };

    let config = match Config::load() {
        Ok(config) => config,
        Err(err) => {
            eprintln!("config path failed: {err}");
            return 1;
        }
    };

    let result = match action {
        "add" => add_path_entry(&config.bin_dir()),
        "remove" => remove_path_entry(&config.bin_dir()),
        other => {
            eprintln!("unknown config path action: {other}");
            return 2;
        }
    };

    match result {
        Ok(changed) => {
            let present = config.path_contains_bin();
            println!(
                "user PATH: {} ({})",
                if present {
                    "contains bin"
                } else {
                    "does not contain bin"
                },
                if changed {
                    "updated; open a new terminal"
                } else {
                    "unchanged"
                }
            );
            println!("entry:     {}", config.path_entry());
            0
        }
        Err(err) => {
            eprintln!("config path failed: {err}");
            1
        }
    }
}

fn cmd_list() -> i32 {
    let config = match Config::load() {
        Ok(config) => config,
        Err(err) => {
            eprintln!("list failed: {err}");
            return 1;
        }
    };

    let state = match State::load(&config.install_root) {
        Ok(state) => state,
        Err(err) => {
            eprintln!("list failed: {err}");
            return 1;
        }
    };

    println!("install root: {}", config.install_root.display());
    println!();

    for runtime in [
        "php", "python", "go", "java", "nginx", "tomcat", "caddy", "mariadb", "postgresql",
        "sqlite", "nodejs", "mysql", "llvm-mingw",
    ] {
        let entries: Vec<_> = state
            .installed
            .iter()
            .filter(|entry| entry.runtime == runtime)
            .collect();

        println!(
            "{} ({} installed):",
            display_runtime(runtime),
            entries.len()
        );
        if entries.is_empty() {
            println!("  (none)");
        } else {
            for entry in entries {
                let is_active = state
                    .active
                    .get(runtime)
                    .map(|key| key.version == entry.version && key.variant == entry.variant)
                    .unwrap_or(false);
                println!(
                    "  {}-{}{}",
                    entry.version,
                    entry.variant,
                    if is_active { "  [active]" } else { "" }
                );
            }
        }
        println!();
    }

    println!("available:");
    print_available(
        "PHP",
        devhub_core::php_version_channels().unwrap_or_default(),
        "nts-x64",
    );
    print_available(
        "Python",
        devhub_core::python_version_channels().unwrap_or_default(),
        "embeddable-x64",
    );
    print_available(
        "Go",
        devhub_core::go_version_channels().unwrap_or_default(),
        "amd64",
    );
    print_available(
        "Java",
        devhub_core::java_version_channels().unwrap_or_default(),
        "temurin-x64",
    );
    print_available(
        "Nginx",
        devhub_core::nginx_version_channels().unwrap_or_default(),
        "windows-x64",
    );
    print_available(
        "MariaDB",
        devhub_core::mariadb_version_channels().unwrap_or_default(),
        "windows-x64",
    );
    print_available(
        "PostgreSQL",
        devhub_core::postgresql_version_channels().unwrap_or_default(),
        "windows-x64",
    );
    print_available(
        "Node.js",
        devhub_core::nodejs_version_channels().unwrap_or_default(),
        "windows-x64",
    );
    print_available(
        "MySQL",
        devhub_core::mysql_version_channels().unwrap_or_default(),
        "windows-x64",
    );
    print_available(
        "LLVM MinGW",
        devhub_core::llvm_mingw_version_channels().unwrap_or_default(),
        "windows-x64",
    );
    0
}

fn print_available(runtime: &str, versions: Vec<(String, String)>, variant: &str) {
    let available = versions
        .iter()
        .map(|(version, channel)| {
            if channel == "legacy" {
                format!("{version} (legacy)")
            } else {
                version.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    println!("  {runtime}: {available} ({variant})");
}

fn cmd_doctor() -> i32 {
    let config = match Config::load() {
        Ok(config) => config,
        Err(err) => {
            eprintln!("doctor failed: {err}");
            return 1;
        }
    };

    println!("bootstrap:    {}", config.bootstrap_path.display());
    println!(
        "bootstrap:    {}",
        if config.bootstrap_path.exists() {
            "ok"
        } else {
            "missing"
        }
    );
    println!("install root: {}", config.install_root.display());
    println!(
        "install root: {}",
        if config.install_root.is_dir() {
            "ok"
        } else {
            "missing"
        }
    );
    println!("state:        {}", config.state_path().display());
    match State::load(&config.install_root) {
        Ok(state) => {
            println!(
                "state:        ok ({} installed, {} active)",
                state.installed.len(),
                state.active.len()
            );
            for runtime in [
                "php", "python", "go", "java", "nginx", "tomcat", "caddy", "mariadb",
                "postgresql", "sqlite", "nodejs", "mysql", "llvm-mingw",
            ] {
                if let Some(key) = state.active.get(runtime) {
                    println!("active {runtime}:   {} ({})", key.version, key.variant);
                } else {
                    println!("active {runtime}:   none");
                }
            }
        }
        Err(err) => {
            println!("state:        error: {err}");
        }
    }
    for shim in [
        "php.exe",
        "python.exe",
        "python3.exe",
        "go.exe",
        "gofmt.exe",
        "nginx.exe",
        "caddy.exe",
        "mariadb.exe",
        "mysql.exe",
        "psql.exe",
        "pg_dump.exe",
        "sqlite3.exe",
        "node.exe",
        "npm.exe",
        "npx.exe",
        "mysql.exe",
        "mysqldump.exe",
        "mysqladmin.exe",
    ] {
        let path = config.bin_dir().join(shim);
        println!(
            "shim {shim}: {} ({})",
            path.display(),
            if path.exists() { "present" } else { "missing" }
        );
    }
    let java_shims = devhub_core::command_names("java").unwrap_or_default();
    let missing_java = java_shims
        .iter()
        .filter(|name| !config.bin_dir().join(format!("{name}.exe")).is_file())
        .copied()
        .collect::<Vec<_>>();
    if missing_java.is_empty() {
        println!("Java shims:   all {} present", java_shims.len());
    } else {
        println!("Java shims:   missing {}", missing_java.join(", "));
    }
    println!(
        "JAVA_HOME:    {}",
        read_java_home()
            .ok()
            .flatten()
            .unwrap_or_else(|| "(unset)".into())
    );
    println!(
        "PATH:         {}",
        if config.path_contains_bin() {
            "contains bin"
        } else {
            "does not contain bin (run `devhub config path add`)"
        }
    );
    println!("PATH entry:   {}", config.path_entry());

    0
}

fn default_variant(runtime: &str) -> Option<&'static str> {
    devhub_core::runtime_capabilities(runtime).map(|capabilities| capabilities.default_variant)
}

fn parse_variant(args: &[String], default: &str) -> Option<String> {
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--variant" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("--variant requires a value");
                    return None;
                };
                return Some(value.clone());
            }
            value if value.starts_with("--variant=") => {
                return Some(value["--variant=".len()..].to_string());
            }
            other => {
                eprintln!("unknown argument: {other}");
                return None;
            }
        }
    }
    Some(default.into())
}

fn ensure_runtime_shims(runtime: &str) -> Result<Vec<PathBuf>, String> {
    let config = Config::load().map_err(|err| err.to_string())?;
    let current = env::current_exe().map_err(|err| err.to_string())?;
    let source = devhub_core::ensure_binary(&config.install_root, &current).unwrap_or(current);
    devhub_core::ensure_shims(&config.install_root, runtime, &source).map_err(|err| err.to_string())
}

fn shim_target() -> Option<(&'static str, &'static str)> {
    let exe = env::current_exe().ok()?;
    let name = exe
        .file_stem()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())?;

    let mut candidates = Vec::new();
    for runtime in devhub_core::shim::RUNTIMES {
        let Some(commands) = devhub_core::command_names(runtime) else {
            continue;
        };
        if let Some(command) = commands.iter().find(|command| **command == name.as_str()) {
            candidates.push((*runtime, *command));
        }
    }

    match candidates.len() {
        0 => None,
        1 => candidates.first().copied(),
        // `mysql` / `mysqldump` / `mysqladmin` are shipped by both MariaDB and
        // MySQL. Resolve by the declared owner table, not by list order: pick
        // the highest-ranked owner that is actually active. If neither is
        // active, fall back to the highest-ranked owner so the error message
        // points at the expected runtime.
        _ => {
            let state = exe
                .parent()
                .and_then(Path::parent)
                .and_then(|root| State::load(root).ok());
            if let Some(state) = &state {
                if let Some(owner) =
                    devhub_core::shim::contested_owner(&name, |runtime| {
                        state.active.contains_key(runtime)
                    })
                {
                    if let Some(hit) = candidates.iter().find(|(runtime, _)| *runtime == owner) {
                        return Some(*hit);
                    }
                }
            }
            candidates
                .iter()
                .min_by_key(|(runtime, command)| {
                    devhub_core::shim::command_owner_rank(command, runtime).unwrap_or(usize::MAX)
                })
                .copied()
        }
    }
}

fn run_shim(runtime: &str, command_name: &str) -> i32 {
    let label = display_runtime(runtime);
    let exe = match env::current_exe() {
        Ok(path) => path,
        Err(err) => {
            eprintln!("{label} shim failed: cannot locate itself: {err}");
            return 1;
        }
    };
    let Some(install_root) = exe.parent().and_then(Path::parent) else {
        eprintln!("{label} shim failed: cannot derive install root");
        return 1;
    };

    let state = match State::load(install_root) {
        Ok(state) => state,
        Err(err) => {
            eprintln!("{label} shim failed: {err}");
            return 1;
        }
    };

    let Some(active) = state.active.get(runtime) else {
        eprintln!("{label} is installed but not active. Run `devhub use {runtime} <version>`.");
        return 1;
    };

    let Some(installed) = state.installed.iter().find(|entry| {
        entry.runtime == runtime
            && entry.version == active.version
            && entry.variant == active.variant
    }) else {
        eprintln!(
            "{label} active version {} ({}) is not installed.",
            active.version, active.variant
        );
        return 1;
    };

    let relative = installed
        .commands
        .get(command_name)
        .cloned()
        .or_else(|| {
            let candidate = format!("bin\\{command_name}.exe");
            installed
                .path
                .join(&candidate)
                .is_file()
                .then_some(candidate)
        })
        .or_else(|| {
            let candidate = format!("{command_name}.exe");
            (runtime != "java" && installed.path.join(&candidate).is_file()).then_some(candidate)
        });
    let Some(relative) = relative else {
        eprintln!(
            "{label} {} ({}) does not provide command {command_name}.",
            active.version, active.variant
        );
        return 1;
    };
    let executable = installed.path.join(relative);

    if !executable.exists() {
        eprintln!("{label} executable not found: {}", executable.display());
        return 1;
    }

    // npm / npx 的入口是 JS 脚本，由同目录 node.exe 执行，避免依赖 .cmd。
    let mut command = if executable
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("js"))
    {
        let mut command = Command::new(installed.path.join("node.exe"));
        command.arg(&executable);
        command
    } else {
        Command::new(&executable)
    };
    command.args(env::args_os().skip(1));
    if let Some(capabilities) = devhub_core::runtime_capabilities(runtime) {
        for var in capabilities.shim_env {
            command.env(var, &installed.path);
        }
    }
    match command.status() {
        Ok(status) => status.code().unwrap_or(1),
        Err(err) => {
            eprintln!("failed to start {}: {err}", executable.display());
            1
        }
    }
}

fn display_runtime(runtime: &str) -> &'static str {
    match runtime {
        "php" => "PHP",
        "python" => "Python",
        "go" => "Go",
        "java" => "Java",
        "nginx" => "Nginx",
        "tomcat" => "Tomcat",
        "caddy" => "Caddy",
        "mariadb" => "MariaDB",
        "postgresql" => "PostgreSQL",
        "sqlite" => "SQLite",
        "nodejs" => "Node.js",
        "mysql" => "MySQL",
        "llvm-mingw" => "LLVM MinGW",
        _ => "Runtime",
    }
}

fn print_phase(message: &str) {
    if io::stdout().is_terminal() && colors_enabled() {
        enable_ansi_for(STD_OUTPUT_HANDLE);
        println!("\x1b[36m[devhub]\x1b[0m {message}");
    } else {
        println!("[devhub] {message}");
    }
}

fn print_success(message: &str) {
    if io::stdout().is_terminal() && colors_enabled() {
        enable_ansi_for(STD_OUTPUT_HANDLE);
        println!("\x1b[32m[ ok ]\x1b[0m {message}");
    } else {
        println!("[ ok ] {message}");
    }
}

fn print_warning(message: &str) {
    if io::stderr().is_terminal() && colors_enabled() {
        enable_ansi_for(STD_ERROR_HANDLE);
        eprintln!("\x1b[33m[warn]\x1b[0m {message}");
    } else {
        eprintln!("[warn] {message}");
    }
}

fn print_error(message: &str) {
    if io::stderr().is_terminal() && colors_enabled() {
        enable_ansi_for(STD_ERROR_HANDLE);
        eprintln!("\x1b[31m[fail]\x1b[0m {message}");
    } else {
        eprintln!("[fail] {message}");
    }
}

fn colors_enabled() -> bool {
    env::var_os("NO_COLOR").is_none()
}

struct DownloadBar {
    enabled: bool,
    started: bool,
    total: Option<u64>,
    downloaded: u64,
    started_at: Instant,
    last_render: Instant,
}

impl DownloadBar {
    fn new() -> Self {
        let enabled = io::stdout().is_terminal() && colors_enabled();
        if enabled {
            enable_ansi_for(STD_OUTPUT_HANDLE);
        }
        let now = Instant::now();
        Self {
            enabled,
            started: false,
            total: None,
            downloaded: 0,
            started_at: now,
            last_render: now,
        }
    }

    fn update(&mut self, downloaded: u64, total: Option<u64>) {
        if !self.enabled {
            return;
        }
        if !self.started || downloaded == 0 {
            self.started = true;
            self.started_at = Instant::now();
        }
        self.downloaded = downloaded;
        self.total = total;

        let finished = total.map(|value| downloaded >= value).unwrap_or(false);
        if !finished && self.last_render.elapsed() < Duration::from_millis(100) {
            return;
        }
        self.render();
        self.last_render = Instant::now();
    }

    fn render(&self) {
        let (bar, percent) = match self.total {
            Some(total) if total > 0 => {
                let ratio = (self.downloaded as f64 / total as f64).clamp(0.0, 1.0);
                let filled = (ratio * 28.0).round() as usize;
                (
                    format!("{}{}", "=".repeat(filled), " ".repeat(28 - filled)),
                    format!("{:>3.0}%", ratio * 100.0),
                )
            }
            _ => (format!("{:<28}", ""), " --".into()),
        };

        let size = match self.total {
            Some(total) => format!("{}/{}", format_bytes(self.downloaded), format_bytes(total)),
            None => format_bytes(self.downloaded),
        };
        let elapsed = self.started_at.elapsed().as_secs_f64().max(0.001);
        let speed = format_bytes((self.downloaded as f64 / elapsed) as u64);
        print!("\r\x1b[2K\x1b[36m[download]\x1b[0m [{bar}] {percent} {size} {speed}/s");
        let _ = io::stdout().flush();
    }

    fn finish(&mut self) {
        if self.enabled && self.started {
            print!("\r\x1b[2K");
            let _ = io::stdout().flush();
        }
    }
}

struct CliInstallObserver {
    bar: DownloadBar,
}

impl InstallObserver for CliInstallObserver {
    fn download(&mut self, downloaded: u64, total: Option<u64>) {
        self.bar.update(downloaded, total);
    }

    fn phase(&mut self, phase: &str) {
        self.bar.finish();
        print_phase(phase);
    }

    fn probing(&mut self, sources: usize) {
        self.bar.finish();
        print_phase(&format!("probing {sources} download sources"));
    }

    fn probes(&mut self, probes: &[SourceProbe]) {
        self.bar.finish();
        for probe in probes {
            let detail = match (probe.bytes_per_sec, probe.error.as_deref()) {
                (Some(speed), _) => format!("{}/s", format_bytes(speed)),
                (None, Some(err)) => format!("unavailable: {err}"),
                (None, None) => "not probed".into(),
            };
            println!("  {:<12} {detail}", probe.id);
        }
    }

    fn selected_source(&mut self, probe: &SourceProbe) {
        self.bar.finish();
        match probe.bytes_per_sec {
            Some(speed) => println!("  source: {} ({}/s)", probe.url, format_bytes(speed)),
            None => println!("  source: {}", probe.url),
        }
    }
}

const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5;
const STD_ERROR_HANDLE: u32 = 0xFFFF_FFF4;

#[cfg(target_os = "windows")]
fn enable_ansi_for(handle_id: u32) {
    use std::ffi::c_void;

    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(n_std_handle: u32) -> *mut c_void;
        fn GetConsoleMode(console_handle: *mut c_void, mode: *mut u32) -> i32;
        fn SetConsoleMode(console_handle: *mut c_void, mode: u32) -> i32;
    }

    unsafe {
        let handle = GetStdHandle(handle_id);
        if handle.is_null() || handle == (-1_isize as *mut c_void) {
            return;
        }
        let mut mode = 0;
        if GetConsoleMode(handle, &mut mode) != 0 {
            let _ = SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn enable_ansi_for(_handle_id: u32) {}

/// Manage static sites served by the globally enabled Caddy version.
///
/// Stage 1 supports only static sites. Port conflicts are detected before a
/// site is saved; configuration changes use `caddy reload` when running.
fn cmd_caddy_site(args: &[String]) -> i32 {
    const USAGE: &str = "usage: devhub caddy-site <list|add|edit|remove|enable|disable|start|reload|stop|status> [options]\n  add/edit options: --name <n> --address <127.0.0.1|0.0.0.0> --port <p> --root <abs-path> [--domain <d>]... [--index <f>]... [--php <version>] [--no-php]";

    let config = match Config::load() {
        Ok(config) => config,
        Err(err) => {
            eprintln!("caddy-site: {err}");
            return 1;
        }
    };
    let state = match State::load(&config.install_root) {
        Ok(state) => state,
        Err(err) => {
            eprintln!("caddy-site: state.json 读取失败：{err}");
            return 1;
        }
    };

    let action = match args.first().map(String::as_str) {
        Some("--help") | Some("-h") | None => {
            println!("{USAGE}");
            return 0;
        }
        Some(value) => value,
    };

    let store = match devhub_core::load_caddy_sites(&config.install_root) {
        Ok(store) => store,
        Err(err) => {
            eprintln!("caddy-site: {err}");
            return 1;
        }
    };

    match action {
        "list" => {
            if store.sites.is_empty() {
                println!("暂无 Caddy 站点");
            } else {
                for site in &store.sites {
                    let php = if site.php.enabled {
                        format!(
                            "PHP{}:{}",
                            site.php.version.as_deref().unwrap_or("?"),
                            site.php.fastcgi_port
                                .map(|port| port.to_string())
                                .unwrap_or_else(|| "-".into())
                        )
                    } else {
                        "静态".to_string()
                    };
                    println!(
                        "{}  {}  {}  {}:{}  {}  {}  [{}]",
                        site.id,
                        if site.enabled { "启用" } else { "停用" },
                        site.name,
                        site.address,
                        site.port,
                        php,
                        site.root,
                        site.index.join(", ")
                    );
                }
            }
            0
        }
        "status" => {
            let status = devhub_core::caddy_cli_status(&config.install_root);
            let label = match status.state {
                devhub_core::CaddyProcessState::Running => "运行中",
                devhub_core::CaddyProcessState::Stopped => "已停止",
                devhub_core::CaddyProcessState::Error => "异常",
            };
            println!("Caddy 状态：{label}");
            if let Some(err) = status.last_error {
                println!("错误：{err}");
            }
            0
        }
        "start" | "stop" | "reload" => {
            let result = match action {
                "start" => devhub_core::caddy_cli_start(&config.install_root, &state),
                "stop" => devhub_core::caddy_cli_stop(&config.install_root, &state),
                _ => devhub_core::caddy_cli_reload(&config.install_root, &state),
            };
            match result {
                Ok(()) => {
                    println!("caddy {action} 已完成");
                    0
                }
                Err(err) => {
                    eprintln!("caddy {action} 失败：{err}");
                    1
                }
            }
        }
        "add" | "edit" => {
            let mut name: Option<String> = None;
            let mut address = "127.0.0.1".to_string();
            let mut port: Option<u16> = None;
            let mut root: Option<String> = None;
            let mut domains: Vec<String> = Vec::new();
            let mut index: Vec<String> = vec!["index.html".to_string()];
            let mut id: Option<String> = None;
            let mut php_version: Option<String> = None;
            let mut no_php = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--id" if action == "edit" => {
                        id = args.get(i + 1).cloned();
                        i += 2;
                    }
                    "--name" => {
                        name = args.get(i + 1).cloned();
                        i += 2;
                    }
                    "--address" => {
                        address = args.get(i + 1).cloned().unwrap_or(address);
                        i += 2;
                    }
                    "--port" => {
                        port = args.get(i + 1).and_then(|v| v.parse().ok());
                        i += 2;
                    }
                    "--root" => {
                        root = args.get(i + 1).cloned();
                        i += 2;
                    }
                    "--domain" => {
                        if let Some(value) = args.get(i + 1) {
                            domains.push(value.clone());
                        }
                        i += 2;
                    }
                    "--index" => {
                        if let Some(value) = args.get(i + 1) {
                            index.push(value.clone());
                        }
                        i += 2;
                    }
                    "--php" => {
                        php_version = args.get(i + 1).cloned();
                        i += 2;
                    }
                    "--no-php" => {
                        php_version = None;
                        no_php = true;
                        i += 1;
                    }
                    other => {
                        eprintln!("caddy-site {action}: 未知参数 {other}");
                        eprintln!("{USAGE}");
                        return 2;
                    }
                }
            }

            let existing_id = id.clone();
            let candidate_id = if action == "add" {
                devhub_core::generate_site_id(&store)
            } else {
                match existing_id {
                    Some(value) => value,
                    None => {
                        eprintln!("caddy-site edit: 缺少 --id");
                        return 2;
                    }
                }
            };
            let enabled = if action == "edit" {
                store.site(&candidate_id).map(|site| site.enabled).unwrap_or(true)
            } else {
                false
            };
            // Inherit the existing PHP config when editing, unless overridden.
            let existing_php = if action == "edit" {
                store.site(&candidate_id).map(|site| site.php.clone())
            } else {
                None
            };
            let php = if no_php {
                let mut disabled = existing_php.clone().unwrap_or_default();
                disabled.enabled = false;
                disabled.version = None;
                disabled.fastcgi_port = None;
                disabled
            } else {
                match php_version {
                    Some(version) => {
                        let port = existing_php
                            .as_ref()
                            .and_then(|php| if php.enabled { php.fastcgi_port } else { None })
                            .or_else(|| devhub_core::caddy_allocate_fastcgi_port(&store).ok());
                        devhub_core::CaddySitePhp {
                            enabled: true,
                            version: Some(version),
                            fastcgi_address: "127.0.0.1".to_string(),
                            fastcgi_port: port,
                            config: existing_php
                                .as_ref()
                                .map(|php| php.config.clone())
                                .unwrap_or_default(),
                        }
                    }
                    None => existing_php.unwrap_or_default(),
                }
            };
            let candidate = devhub_core::CaddySite {
                id: candidate_id.clone(),
                name: name.unwrap_or_else(|| format!("站点 {candidate_id}")),
                enabled,
                address,
                port: match port {
                    Some(port) => port,
                    None => {
                        eprintln!("caddy-site {action}: 缺少 --port");
                        return 2;
                    }
                },
                domains,
                root: match root {
                    Some(root) => root,
                    None => {
                        eprintln!("caddy-site {action}: 缺少 --root");
                        return 2;
                    }
                },
                index,
                php,
            };

            if action == "edit" && store.site(&candidate_id).is_none() {
                eprintln!("caddy-site edit: 未找到站点 {candidate_id}");
                return 1;
            }
            match devhub_core::caddy_save_site(
                &config.install_root,
                &state,
                &devhub_core::CaddyRuntime::new(),
                &candidate,
            ) {
                Ok(()) => {
                    println!("caddy-site {action} 已保存 {}", candidate_id);
                    0
                }
                Err(errors) => {
                    for error in errors {
                        eprintln!("caddy-site {action}: {error}");
                    }
                    1
                }
            }
        }
        "enable" | "disable" => {
            let Some(id) = args.get(1) else {
                eprintln!("caddy-site {action}: 缺少站点 id");
                return 2;
            };
            match devhub_core::caddy_set_site_enabled(
                &config.install_root,
                &state,
                &devhub_core::CaddyRuntime::new(),
                id,
                action == "enable",
            ) {
                Ok(()) => {
                    println!("站点 {id} 已{}", if action == "enable" { "启用" } else { "停用" });
                    0
                }
                Err(err) => {
                    eprintln!("caddy-site {action} 失败：{err}");
                    1
                }
            }
        }
        "remove" => {
            let Some(id) = args.get(1) else {
                eprintln!("caddy-site remove: 缺少站点 id");
                return 2;
            };
            match devhub_core::caddy_remove_site(
                &config.install_root,
                &state,
                &devhub_core::CaddyRuntime::new(),
                id,
            ) {
                Ok(()) => {
                    println!("站点 {id} 已删除");
                    0
                }
                Err(err) => {
                    eprintln!("caddy-site remove 失败：{err}");
                    1
                }
            }
        }
        other => {
            eprintln!("caddy-site: 未知操作 {other}");
            eprintln!("{USAGE}");
            2
        }
    }
}

fn print_help() {
    println!("devhub {} - Windows runtime manager", env!("CARGO_PKG_VERSION"));
    println!();
    println!("Usage:");
    println!("  devhub init [--path=skip|add]");
    println!("  devhub install php <version> [--variant nts-x64]");
    println!("  devhub install python <version> [--variant embeddable-x64]");
    println!("  devhub install go <version> [--variant amd64]");
    println!("  devhub install java <version> [--variant temurin-x64]");
    println!("  devhub install nginx <version> [--variant windows-x64]");
    println!("  devhub install tomcat <version> [--variant windows-x64]");
    println!("  devhub install caddy <version> [--variant windows-x64]");
    println!("  devhub install mariadb <version> [--variant windows-x64]");
    println!("  devhub install postgresql <version> [--variant windows-x64]");
    println!("  devhub install sqlite <version> [--variant windows-x64]");
    println!("  devhub install nodejs <version> [--variant windows-x64]");
    println!("  devhub install mysql <version> [--variant windows-x64]");
    println!("  devhub install llvm-mingw <version> [--variant windows-x64]");
    println!("  devhub use php <version> [--variant nts-x64]");
    println!("  devhub use python <version> [--variant embeddable-x64]");
    println!("  devhub use go <version> [--variant amd64]");
    println!("  devhub use java <version> [--variant temurin-x64]");
    println!("  devhub use nginx <version> [--variant windows-x64]");
    println!("  devhub use tomcat <version> [--variant windows-x64]");
    println!("  devhub use caddy <version> [--variant windows-x64]");
    println!("  devhub use mariadb <version> [--variant windows-x64]");
    println!("  devhub use postgresql <version> [--variant windows-x64]");
    println!("  devhub use sqlite <version> [--variant windows-x64]");
    println!("  devhub use nodejs <version> [--variant windows-x64]");
    println!("  devhub use mysql <version> [--variant windows-x64]");
    println!("  devhub use llvm-mingw <version> [--variant windows-x64]");
    println!("  devhub uninstall php <version> [--variant nts-x64] [--deactivate]");
    println!("  devhub uninstall python <version> [--variant embeddable-x64] [--deactivate]");
    println!("  devhub uninstall go <version> [--variant amd64] [--deactivate]");
    println!("  devhub uninstall java <version> [--variant temurin-x64] [--deactivate]");
    println!("  devhub uninstall nginx <version> [--variant windows-x64] [--deactivate]");
    println!("  devhub uninstall tomcat <version> [--variant windows-x64] [--deactivate]");
    println!("  devhub uninstall caddy <version> [--variant windows-x64] [--deactivate]");
    println!("  devhub uninstall mariadb <version> [--variant windows-x64] [--deactivate]");
    println!("  devhub uninstall postgresql <version> [--variant windows-x64] [--deactivate]");
    println!("  devhub uninstall sqlite <version> [--variant windows-x64] [--deactivate]");
    println!("  devhub uninstall nodejs <version> [--variant windows-x64] [--deactivate]");
    println!("  devhub uninstall mysql <version> [--variant windows-x64] [--deactivate]");
    println!("  devhub uninstall llvm-mingw <version> [--variant windows-x64] [--deactivate]");
    println!("  devhub unuse <runtime>");
    println!("  devhub caddy-site <list|add|edit|remove|enable|disable|start|reload|stop|status> [options]");
    println!("  devhub config show");
    println!("  devhub config path add|remove");
    println!("  devhub list");
    println!("  devhub doctor");
    println!("  devhub --version");
    println!();
    println!(
        "Scope: runtime files only; pip/venv, Composer, npm, Maven/Gradle and service management are user-managed."
    );
}

mod util;

pub mod apply;
pub mod cache;
pub mod caddy_sites;
pub mod capabilities;
pub mod config;
pub mod downloads;
pub mod env;
pub mod error;
pub mod install;
pub mod logging;
pub mod manifest;
pub mod mirrors;
pub mod php_site;
pub mod runtime_libs;
pub mod settings;
pub mod shim;
pub mod site_runtime;
pub mod sites;
pub mod source;
pub mod mariadb_runtime;
pub mod mysql_runtime;
pub use mariadb_runtime::postgresql_runtime;
pub mod tomcat_runtime;
pub mod state;
pub mod state_writer;

pub use cache::{CacheCleanup, cache_size, clear_cache};
pub use caddy_sites::{
    CaddyRuntime, CaddySite, CaddySitePhp, CaddySiteStore, CaddyStatus,
    ProcessState as CaddyProcessState, allocate_fastcgi_port as caddy_allocate_fastcgi_port,
    active_caddy_version, apply_site_change, caddy_log_path, caddy_pidfile_path, caddy_sites_path,
    CADDY_FASTCGI_PORT_START, CADDY_FASTCGI_PORT_END,
    caddyfile_path, cli_reload as caddy_cli_reload, cli_start as caddy_cli_start,
    cli_status as caddy_cli_status, cli_stop as caddy_cli_stop,
    cli_start_php as caddy_cli_start_php, cli_stop_php as caddy_cli_stop_php,
    caddy_site_log_dir, generate_caddyfile,
    generate_site_id, installed_caddy_root, load_sites as load_caddy_sites,
    port_available as caddy_port_available, save_sites as save_caddy_sites,
    save_site as caddy_save_site, set_site_enabled as caddy_set_site_enabled,
    remove_site as caddy_remove_site,
    validate_caddyfile as validate_caddyfile_config, validate_site as validate_caddy_site,
};
pub use config::{
    Config, InitOptions, PathMode, cleanup_environment_for_uninstall, init,
};
pub use downloads::{
    DownloadHistory, DownloadHistoryJob, DownloadRecord, DownloadSnapshot, read_history,
    read_snapshot, refresh_snapshot, write_history,
};
pub use apply::{ApplyReport, EnvChange, ReconcileOptions, reconcile};
pub use capabilities::{RuntimeCapabilities, runtime_capabilities};
pub use env::{
    add_path_entry, clear_java_home, delete_env_var, path_matches, read_env_var, read_java_home,
    remove_path_entry, restore_env_var, restore_java_home, set_env_var, set_java_home,
    user_path_contains_bin,
};
pub use error::{NewEnvError, Result};
pub use install::{
    InstallObserver, InstallResult, JavaHomeChange, UninstallResult, UseJavaResult,
    deactivate_runtime, install_go,
    install_go_with_progress, install_java, install_java_with_progress, install_llvm_mingw,
    install_llvm_mingw_with_progress, install_mariadb, install_mariadb_with_progress, install_maven,
    install_maven_with_progress, install_mysql,
    install_mysql_with_progress, install_nginx,
    install_nginx_with_progress, install_nodejs, install_nodejs_with_progress, install_php,
    install_php_with_progress, install_postgresql, install_postgresql_with_progress,
    install_python, install_python_with_progress, install_caddy, install_caddy_with_progress,
    install_sqlite, install_sqlite_with_progress, install_tomcat, install_tomcat_with_progress,
    install_composer, install_composer_with_progress,
    uninstall_caddy, uninstall_go, uninstall_java, uninstall_llvm_mingw, uninstall_mariadb,
    uninstall_maven, uninstall_composer,
    uninstall_mysql, uninstall_nginx, uninstall_nodejs, uninstall_php, uninstall_postgresql,
    uninstall_python, uninstall_sqlite, uninstall_tomcat, use_caddy, use_go, use_java,
    use_llvm_mingw, use_mariadb, use_maven, use_composer, use_mysql, use_nginx, use_nodejs, use_php, use_postgresql,
    use_python, use_sqlite, use_tomcat,
};
pub use logging::{Logs, clear_log, clear_logs, log_error, log_info, read_logs};
pub use mirrors::{
    MIRROR_MANAGERS, MirrorManager, MirrorPreset, MirrorSettings, composer_config_path,
    composer_home_path, maven_settings_path, mirror_manager, mirror_preset, mirrors_dir,
    mirrors_settings_path, npm_config_path, pip_config_path,
};
pub use runtime_libs::{
    LibraryStatus, RUNTIME_LIBRARIES, RuntimeLibrary, is_library_installed, library_statuses,
};
pub use php_site::SitePhpConfig;
pub use manifest::{
    ArtifactSpec, SourceSpec, go_artifact, go_version_channels, java_artifact,
    java_version_channels, llvm_mingw_artifact, llvm_mingw_version_channels,
    composer_artifact, composer_version_channels,
    maven_artifact, maven_version_channels,
    mariadb_artifact,
    mariadb_version_channels, mysql_artifact,
    mysql_version_channels, nginx_artifact, nginx_version_channels, nodejs_artifact,
    nodejs_version_channels, php_artifact, php_version_channels, postgresql_artifact,
    postgresql_version_channels, python_artifact, python_version_channels, runtime_artifact,
    runtime_version_variant, sqlite_artifact, sqlite_version_channels, tomcat_artifact,
    tomcat_version_channels,
    caddy_artifact, caddy_version_channels,
};
pub use settings::Settings;
pub use shim::{
    PythonScriptRefresh, command_names, ensure_binary, ensure_shims, find_shim_source,
    is_python_script_shim, python_script_shims_path, refresh_python_script_shims,
};
pub use source::{
    SourceDescriptor, SourceDisplayParts, SourceProbe, format_source_label, source_descriptor,
    source_display_parts, source_host,
};
pub use state_writer::{StateWriter, state_writer};
pub use state::{EnvOwnership, InstalledRuntime, JavaHomeBackup, RuntimeKey, State};
pub use util::{format_bytes, format_duration_ms, format_unix_local, unix_now_seconds};

/// Static capabilities of a runtime. These are facts that do not depend on
/// user state: what commands the runtime exposes, what environment it needs,
/// and what system side effects selecting it may have.
///
/// Install-only details (artifact layout, post-install steps, smoke checks)
/// stay with the install adapters; this table is the single source of truth
/// for selection and system integration.
#[derive(Debug, Clone, Copy)]
pub struct RuntimeCapabilities {
    pub id: &'static str,
    pub default_variant: &'static str,
    /// Command names exposed in NewEnv's shim directory.
    pub shim_names: &'static [&'static str],
    /// Command used to verify the installation before it can be selected.
    pub use_command: Option<&'static str>,
    /// Fallback relative path for `use_command` when the installed command map
    /// has no entry for it.
    pub use_command_path: &'static str,
    /// Environment variables set to the selected version root when running a
    /// shim for this runtime.
    pub shim_env: &'static [&'static str],
    /// User-level environment variables managed when this runtime is selected.
    pub user_env: &'static [&'static str],
    /// Selecting this runtime stages its runtime DLLs into the shared bin.
    pub stage_dlls: bool,
    /// Whether the runtime can be chosen as the global default version.
    pub selectable: bool,
}

pub const JAVA_COMMANDS: &[&str] = &[
    "java",
    "javac",
    "jar",
    "javadoc",
    "javap",
    "jshell",
    "jlink",
    "jmod",
    "keytool",
    "jdeps",
    "jcmd",
    "jconsole",
    "jdb",
    "jfr",
    "jmap",
    "jps",
    "jstack",
    "jstat",
    "jarsigner",
    "rmiregistry",
    "serialver",
];

const LLVM_MINGW_COMMANDS: &[&str] = &[
    "clang",
    "clang++",
    "gcc",
    "g++",
    "cc",
    "c++",
    "c99",
    "c11",
    "mingw32-make",
];

/// Runtime ids in stable order, used when scanning for shim sources and when
/// resolving contested command names.
pub const RUNTIME_IDS: &[&str] = &[
    "php",
    "python",
    "go",
    "java",
    "nginx",
    "tomcat",
    "caddy",
    "mariadb",
    "postgresql",
    "sqlite",
    "nodejs",
    "mysql",
    "llvm-mingw",
    "maven",
    "composer",
];

pub const RUNTIMES: &[RuntimeCapabilities] = &[
    RuntimeCapabilities {
        id: "php",
        default_variant: "nts-x64",
        shim_names: &["php"],
        use_command: Some("php"),
        use_command_path: "php.exe",
        shim_env: &["PHPRC"],
        user_env: &[],
        stage_dlls: false,
        selectable: true,
    },
    RuntimeCapabilities {
        id: "python",
        default_variant: "standalone-x64",
        shim_names: &["python", "python3", "pip", "pip3"],
        use_command: Some("python"),
        use_command_path: "python.exe",
        shim_env: &[],
        user_env: &[],
        stage_dlls: false,
        selectable: true,
    },
    RuntimeCapabilities {
        id: "go",
        default_variant: "amd64",
        shim_names: &["go", "gofmt"],
        use_command: Some("go"),
        use_command_path: "bin\\go.exe",
        shim_env: &["GOROOT"],
        user_env: &[],
        stage_dlls: false,
        selectable: true,
    },
    RuntimeCapabilities {
        id: "java",
        default_variant: "temurin-x64",
        shim_names: JAVA_COMMANDS,
        use_command: Some("java"),
        use_command_path: "bin\\java.exe",
        shim_env: &["JAVA_HOME"],
        user_env: &["JAVA_HOME"],
        stage_dlls: false,
        selectable: true,
    },
    RuntimeCapabilities {
        id: "nginx",
        default_variant: "windows-x64",
        shim_names: &["nginx"],
        use_command: Some("nginx"),
        use_command_path: "nginx.exe",
        shim_env: &[],
        user_env: &[],
        stage_dlls: false,
        selectable: true,
    },
    RuntimeCapabilities {
        id: "tomcat",
        default_variant: "windows-x64",
        shim_names: &[],
        use_command: None,
        use_command_path: "",
        shim_env: &[],
        user_env: &[],
        stage_dlls: false,
        selectable: true,
    },
    RuntimeCapabilities {
        id: "caddy",
        default_variant: "windows-x64",
        shim_names: &["caddy"],
        use_command: Some("caddy"),
        use_command_path: "caddy.exe",
        shim_env: &[],
        user_env: &[],
        stage_dlls: false,
        selectable: true,
    },
    RuntimeCapabilities {
        id: "mariadb",
        default_variant: "windows-x64",
        shim_names: &["mariadb", "mysql", "mysqldump", "mysqladmin"],
        use_command: Some("mariadb"),
        use_command_path: "bin\\mariadb.exe",
        shim_env: &[],
        user_env: &[],
        stage_dlls: false,
        selectable: true,
    },
    RuntimeCapabilities {
        id: "postgresql",
        default_variant: "windows-x64",
        shim_names: &["psql", "pg_dump"],
        use_command: Some("psql"),
        use_command_path: "bin\\psql.exe",
        shim_env: &[],
        user_env: &[],
        stage_dlls: false,
        selectable: true,
    },
    RuntimeCapabilities {
        id: "sqlite",
        default_variant: "windows-x64",
        shim_names: &["sqlite3"],
        use_command: Some("sqlite3"),
        use_command_path: "sqlite3.exe",
        shim_env: &[],
        user_env: &[],
        stage_dlls: false,
        selectable: true,
    },
    RuntimeCapabilities {
        id: "nodejs",
        default_variant: "windows-x64",
        shim_names: &["node", "npm", "npx"],
        use_command: Some("node"),
        use_command_path: "node.exe",
        shim_env: &[],
        user_env: &[],
        stage_dlls: false,
        selectable: true,
    },
    RuntimeCapabilities {
        id: "mysql",
        default_variant: "windows-x64",
        shim_names: &["mysql", "mysqldump", "mysqladmin"],
        use_command: Some("mysql"),
        use_command_path: "bin\\mysql.exe",
        shim_env: &[],
        user_env: &[],
        stage_dlls: false,
        selectable: true,
    },
    RuntimeCapabilities {
        id: "llvm-mingw",
        default_variant: "windows-x64",
        shim_names: LLVM_MINGW_COMMANDS,
        use_command: Some("clang"),
        use_command_path: "bin\\clang.exe",
        shim_env: &[],
        user_env: &[],
        stage_dlls: true,
        selectable: true,
    },
    RuntimeCapabilities {
        id: "maven",
        default_variant: "windows-x64",
        shim_names: &["mvn"],
        use_command: Some("mvn"),
        use_command_path: "bin\\mvn.cmd",
        shim_env: &[],
        user_env: &[],
        stage_dlls: false,
        selectable: true,
    },
    RuntimeCapabilities {
        id: "composer",
        default_variant: "phar",
        shim_names: &["composer"],
        use_command: Some("composer"),
        use_command_path: "composer.phar",
        shim_env: &[],
        user_env: &[],
        stage_dlls: false,
        selectable: true,
    },
];

pub fn runtime_capabilities(runtime: &str) -> Option<&'static RuntimeCapabilities> {
    RUNTIMES.iter().find(|capabilities| capabilities.id == runtime)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_table_matches_stable_ids() {
        let ids = RUNTIMES.iter().map(|item| item.id).collect::<Vec<_>>();
        assert_eq!(ids, RUNTIME_IDS);
    }

    #[test]
    fn use_commands_are_exported_shims() {
        for capabilities in RUNTIMES {
            if let Some(command) = capabilities.use_command {
                assert!(
                    capabilities.shim_names.contains(&command),
                    "{} use_command {command} is not a declared shim",
                    capabilities.id
                );
            }
            assert!(capabilities.selectable, "{} should be selectable", capabilities.id);
        }
    }

    #[test]
    fn side_effect_capabilities_are_declared() {
        let java = runtime_capabilities("java").unwrap();
        assert_eq!(java.shim_env, &["JAVA_HOME"]);
        assert_eq!(java.user_env, &["JAVA_HOME"]);
        assert!(!java.stage_dlls);

        let llvm = runtime_capabilities("llvm-mingw").unwrap();
        assert!(llvm.stage_dlls);
        assert!(llvm.shim_names.contains(&"clang"));
        assert_eq!(llvm.shim_names.len(), 9);

        let tomcat = runtime_capabilities("tomcat").unwrap();
        assert!(tomcat.selectable);
        assert!(tomcat.use_command.is_none());
        assert!(tomcat.shim_names.is_empty());
    }
}

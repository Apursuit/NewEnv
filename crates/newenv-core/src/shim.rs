use crate::error::{NewEnvError, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

pub use crate::capabilities::JAVA_COMMANDS;

/// Runtime ids in stable order, used when scanning for shim sources and when
/// resolving contested command names.
pub const RUNTIMES: &[&str] = crate::capabilities::RUNTIME_IDS;

/// Who owns a contested command name, most preferred first.
///
/// `mysql`/`mysqldump`/`mysqladmin` are shipped by both MariaDB and MySQL.
/// The order here is the single source of truth: it replaces the previous
/// behaviour where the winner was whichever runtime happened to sit earlier
/// in a hard-coded list. MySQL wins because the command names originate
/// there; MariaDB keeps its native `mariadb` prefix available either way.
const COMMAND_OWNERS: &[(&str, &[&str])] = &[
    ("mysql", &["mysql", "mariadb"]),
    ("mysqldump", &["mysql", "mariadb"]),
    ("mysqladmin", &["mysql", "mariadb"]),
];

/// Rank of `runtime` among the declared owners of `command`, if contested.
/// `None` means the command is not contested or this runtime is not an owner.
pub fn command_owner_rank(command: &str, runtime: &str) -> Option<usize> {
    COMMAND_OWNERS
        .iter()
        .find(|(name, _)| *name == command)
        .and_then(|(_, owners)| owners.iter().position(|owner| *owner == runtime))
}

/// Which runtime currently owns a contested command, given the active set.
/// Returns the highest-ranked runtime that is both an owner and active.
pub fn contested_owner(command: &str, is_active: impl Fn(&str) -> bool) -> Option<&'static str> {
    let (_, owners) = COMMAND_OWNERS
        .iter()
        .find(|(name, _)| *name == command)?;
    owners
        .iter()
        .copied()
        .find(|runtime| is_active(runtime))
}

pub fn command_names(runtime: &str) -> Option<&'static [&'static str]> {
    crate::capabilities::runtime_capabilities(runtime).map(|cap| cap.shim_names)
}

/// Owners of a contested command name, most preferred first.
pub fn command_owners(command: &str) -> Option<&'static [&'static str]> {
    COMMAND_OWNERS
        .iter()
        .find(|(name, _)| *name == command)
        .map(|(_, owners)| *owners)
}

pub(crate) fn java_command_files(root: &Path) -> BTreeMap<String, String> {
    let bin = root.join("bin");
    JAVA_COMMANDS
        .iter()
        .filter(|name| bin.join(format!("{name}.exe")).is_file())
        .map(|name| ((*name).to_string(), format!("bin\\{name}.exe")))
        .collect()
}

pub fn find_shim_source(install_root: &Path) -> Option<PathBuf> {
    let bin = install_root.join("bin");
    let newenv = bin.join("newenv.exe");
    if newenv.is_file() {
        return Some(newenv);
    }

    for runtime in RUNTIMES {
        let Some(names) = command_names(runtime) else {
            continue;
        };
        for name in names {
            let candidate = bin.join(format!("{name}.exe"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let sibling = std::env::current_exe().ok()?.parent()?.join("newenv.exe");
    sibling.is_file().then_some(sibling)
}

pub fn ensure_binary(install_root: &Path, source: &Path) -> Result<PathBuf> {
    let target = install_root.join("bin").join("newenv.exe");
    copy_if_different(source, &target)?;
    Ok(target)
}

/// DLL names that belong to the toolchain's own programs rather than to code
/// built with it. Everything else in `bin` is a runtime library that user
/// executables may link against and must stay reachable at run time.
///
/// `libLLVM-*.dll` carries a version suffix, so a prefix match is required;
/// `libclang-cpp.dll` is matched exactly so the runtime `libclang_rt.*.dll`
/// libraries are not accidentally excluded.
pub fn is_toolchain_private_dll(file_name: &str) -> bool {
    let name = file_name.to_ascii_lowercase();
    name.starts_with("libllvm-")
        || name == "libclang-cpp.dll"
        || name == "liblldb.dll"
        || name.starts_with("libpython")
        || name.starts_with("libffi-")
}

/// Runtime DLLs shipped by a toolchain: every `*.dll` in `bin` except the
/// toolchain-private ones. Read from disk so a future release adding a new
/// runtime library is covered without editing a hard-coded list.
pub fn runtime_dlls(bin: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(bin) else {
        return Vec::new();
    };
    let mut dlls: Vec<PathBuf> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_file() {
                return None;
            }
            let name = path.file_name()?.to_str()?;
            let lowered = name.to_ascii_lowercase();
            (lowered.ends_with(".dll") && !is_toolchain_private_dll(name)).then_some(path)
        })
        .collect();
    dlls.sort();
    dlls
}

/// Point the shared `bin` at one toolchain's runtime DLLs.
///
/// The target set is recomputed from disk, so the result depends only on
/// `active_bin` — never on whichever version was staged last. `managed_bins`
/// lists every installed toolchain, and is used to decide which DLLs in the
/// shared `bin` belong to NewEnv. Files the user dropped there under other
/// names are left alone.
pub fn stage_runtime_dlls(
    shared_bin: &Path,
    active_bin: &Path,
    managed_bins: &[PathBuf],
) -> Result<Vec<String>> {
    fs::create_dir_all(shared_bin)?;

    let managed: BTreeMap<String, PathBuf> = managed_bins
        .iter()
        .flat_map(|bin| runtime_dlls(bin))
        .filter_map(|dll| {
            let name = dll.file_name()?.to_str()?.to_string();
            Some((name, dll))
        })
        .collect();

    // Drop stale copies first: switching versions must not leave DLLs from the
    // previous toolchain behind, since they would be found before the new ones.
    if let Ok(entries) = fs::read_dir(shared_bin) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
                continue;
            };
            if managed.contains_key(name) {
                let _ = fs::remove_file(&path);
            }
        }
    }

    let mut staged = Vec::new();
    for dll in runtime_dlls(active_bin) {
        let Some(name) = dll.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        link_or_copy(&dll, &shared_bin.join(name))?;
        staged.push(name.to_string());
    }
    Ok(staged)
}

/// Remove every DLL in the shared `bin` that NewEnv staged for a toolchain.
/// Used when the last llvm-mingw version goes away; DLLs the user placed under
/// other names are untouched.
pub fn clear_runtime_dlls(shared_bin: &Path, managed_bins: &[PathBuf]) -> Result<Vec<String>> {
    let names: BTreeMap<String, PathBuf> = managed_bins
        .iter()
        .flat_map(|bin| runtime_dlls(bin))
        .filter_map(|dll| {
            let name = dll.file_name()?.to_str()?.to_string();
            Some((name, dll))
        })
        .collect();

    let mut removed = Vec::new();
    for (name, _) in names {
        let path = shared_bin.join(&name);
        if path.is_file() && fs::remove_file(&path).is_ok() {
            removed.push(name);
        }
    }
    Ok(removed)
}

pub fn ensure_shims(install_root: &Path, runtime: &str, source: &Path) -> Result<Vec<PathBuf>> {
    let names = command_names(runtime).ok_or_else(|| {
        NewEnvError::Unsupported(format!("no shim mapping for runtime {runtime}"))
    })?;
    let bin = install_root.join("bin");
    fs::create_dir_all(&bin)?;

    let mut shims = Vec::with_capacity(names.len());
    for name in names {
        let shim = bin.join(format!("{name}.exe"));
        link_or_copy(source, &shim)?;
        shims.push(shim);
    }
    Ok(shims)
}

const PYTHON_SCRIPT_SHIMS_SCHEMA: u32 = 1;
const PYTHON_SCRIPT_SHIMS_FILE: &str = "python-script-shims.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct PythonScriptShimRegistry {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    commands: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PythonScriptRefresh {
    pub commands: Vec<String>,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub skipped_conflicts: Vec<String>,
}

pub fn python_script_shims_path(install_root: &Path) -> PathBuf {
    install_root
        .join("config")
        .join(PYTHON_SCRIPT_SHIMS_FILE)
}

fn valid_script_command_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.len() <= 120
        && !name.starts_with('.')
        && !name
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace() || matches!(ch, '/' | '\\' | ':'))
}

fn normalize_script_command_name(stem: &str) -> Option<String> {
    let lowered = stem.to_lowercase();
    valid_script_command_name(&lowered).then_some(lowered)
}

fn reserved_shim_names() -> BTreeSet<String> {
    let mut names = BTreeSet::from(["newenv".to_string()]);
    for capabilities in crate::capabilities::RUNTIMES {
        for command in capabilities.shim_names {
            names.insert((*command).to_string());
        }
    }
    names
}

fn load_python_script_shims(install_root: &Path) -> Result<Vec<String>> {
    let path = python_script_shims_path(install_root);
    let Some(registry) =
        crate::util::optional(crate::util::read_protected::<PythonScriptShimRegistry>(
            &path,
            PYTHON_SCRIPT_SHIMS_SCHEMA,
        ))?
    else {
        return Ok(Vec::new());
    };
    let mut commands = registry
        .commands
        .into_iter()
        .filter(|name| valid_script_command_name(name))
        .collect::<Vec<_>>();
    commands.sort();
    commands.dedup();
    Ok(commands)
}

pub fn is_python_script_shim(install_root: &Path, command_name: &str) -> bool {
    let name = command_name.to_lowercase();
    if !valid_script_command_name(&name) || reserved_shim_names().contains(&name) {
        return false;
    }
    load_python_script_shims(install_root)
        .map(|commands| commands.iter().any(|command| command == &name))
        .unwrap_or(false)
}

fn python_script_commands(install_root: &Path) -> Result<BTreeSet<String>> {
    let state = crate::state::State::load(install_root)?;
    let reserved = reserved_shim_names();
    let mut commands = BTreeSet::new();

    for entry in state
        .installed
        .iter()
        .filter(|entry| entry.runtime == "python")
    {
        let scripts = entry.path.join("Scripts");
        let Ok(entries) = fs::read_dir(&scripts) else {
            continue;
        };
        for item in entries.flatten() {
            let path = item.path();
            if !path.is_file() {
                continue;
            }
            let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if file_name.len() <= 4
                || !file_name[file_name.len() - 4..].eq_ignore_ascii_case(".exe")
            {
                continue;
            }
            let stem = &file_name[..file_name.len() - 4];
            let Some(command) = normalize_script_command_name(stem) else {
                continue;
            };
            if !reserved.contains(&command) {
                commands.insert(command);
            }
        }
    }

    Ok(commands)
}

/// Reconcile `<install_root>\bin` with third-party `.exe` console scripts
/// installed into every Python runtime's `Scripts` directory.
///
/// Only names recorded in `config/python-script-shims.json` are treated as
/// NewEnv-owned dynamic shims. Static runtime commands and unknown files in
/// `bin` are never overwritten or removed.
pub fn refresh_python_script_shims(install_root: &Path) -> Result<PythonScriptRefresh> {
    let registry_path = python_script_shims_path(install_root);
    let _guard = crate::util::lock(&registry_path)?;
    let previous = load_python_script_shims(install_root)?.into_iter().collect::<BTreeSet<_>>();
    let desired = python_script_commands(install_root)?;
    let reserved = reserved_shim_names();
    let bin = install_root.join("bin");
    fs::create_dir_all(&bin)?;

    let mut source: Option<PathBuf> = None;
    let mut managed = BTreeSet::new();
    let mut added = Vec::new();
    let mut skipped_conflicts = Vec::new();

    for command in &desired {
        if reserved.contains(command) {
            continue;
        }
        let target = bin.join(format!("{command}.exe"));
        if previous.contains(command) {
            if !target.is_file() {
                let shim_source = match source.as_ref() {
                    Some(path) => path.clone(),
                    None => {
                        let found = find_shim_source(install_root).ok_or_else(|| {
                            NewEnvError::NotFound(
                                "NewEnv shim source (bin\\newenv.exe) is missing".into(),
                            )
                        })?;
                        source = Some(found.clone());
                        found
                    }
                };
                link_or_copy(&shim_source, &target)?;
                added.push(command.clone());
            }
            managed.insert(command.clone());
            continue;
        }
        if target.exists() {
            skipped_conflicts.push(command.clone());
            continue;
        }
        let shim_source = match source.as_ref() {
            Some(path) => path.clone(),
            None => {
                let found = find_shim_source(install_root).ok_or_else(|| {
                    NewEnvError::NotFound("NewEnv shim source (bin\\newenv.exe) is missing".into())
                })?;
                source = Some(found.clone());
                found
            }
        };
        link_or_copy(&shim_source, &target)?;
        managed.insert(command.clone());
        added.push(command.clone());
    }

    let mut removed = Vec::new();
    for command in &previous {
        if reserved.contains(command) || desired.contains(command) {
            continue;
        }
        let target = bin.join(format!("{command}.exe"));
        if target.is_file() {
            fs::remove_file(&target)?;
            removed.push(command.clone());
        }
    }

    let registry = PythonScriptShimRegistry {
        schema_version: PYTHON_SCRIPT_SHIMS_SCHEMA,
        commands: managed.iter().cloned().collect(),
    };
    crate::util::write_protected(&registry_path, &registry, PYTHON_SCRIPT_SHIMS_SCHEMA)?;

    added.sort();
    removed.sort();
    skipped_conflicts.sort();
    Ok(PythonScriptRefresh {
        commands: managed.into_iter().collect(),
        added,
        removed,
        skipped_conflicts,
    })
}

fn copy_if_different(source: &Path, target: &Path) -> Result<()> {
    if source
        .to_string_lossy()
        .eq_ignore_ascii_case(&target.to_string_lossy())
    {
        return Ok(());
    }

    let temp = target.with_extension("tmp");
    if temp.exists() {
        let _ = fs::remove_file(&temp);
    }
    fs::copy(source, &temp)?;

    if target.exists() {
        fs::remove_file(target)?;
    }
    fs::rename(&temp, target)?;
    Ok(())
}

fn link_or_copy(source: &Path, target: &Path) -> Result<()> {
    if source
        .to_string_lossy()
        .eq_ignore_ascii_case(&target.to_string_lossy())
    {
        return Ok(());
    }

    let temp = target.with_extension("tmp");
    if temp.exists() {
        let _ = fs::remove_file(&temp);
    }

    // Java exposes about twenty commands. A hard link keeps every shim
    // without duplicating the multi-megabyte newenv binary. Copying remains
    // the fallback for filesystems that do not support hard links.
    if fs::hard_link(source, &temp).is_err() {
        fs::copy(source, &temp)?;
    }

    if target.exists() {
        fs::remove_file(target)?;
    }
    fs::rename(&temp, target)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolchain_private_dlls_are_excluded_but_runtime_ones_are_kept() {
        // Toolchain binaries depend on these; user programs do not link them.
        for name in [
            "libLLVM-23.dll",
            "libclang-cpp.dll",
            "liblldb.dll",
            "libpython3.14.dll",
            "libffi-8.dll",
        ] {
            assert!(
                is_toolchain_private_dll(name),
                "{name} should stay out of the shared bin"
            );
        }

        // User programs do link these, including the sanitizer runtime, which
        // must not be caught by a broad `libclang*` rule.
        for name in [
            "libc++.dll",
            "libunwind.dll",
            "libwinpthread-1.dll",
            "libomp.dll",
            "libclang_rt.asan_dynamic-x86_64.dll",
        ] {
            assert!(
                !is_toolchain_private_dll(name),
                "{name} should be staged into the shared bin"
            );
        }
    }

    fn make_toolchain(root: &Path, dlls: &[&str]) -> PathBuf {
        let bin = root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        for name in dlls {
            fs::write(bin.join(name), name.as_bytes()).unwrap();
        }
        bin
    }

    #[test]
    fn stage_replaces_previous_version_dlls() {
        let root = std::env::temp_dir().join(format!("newenv-dll-stage-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let old_bin = make_toolchain(&root.join("old"), &["libc++.dll", "libunwind.dll"]);
        let new_bin = make_toolchain(
            &root.join("new"),
            &["libc++.dll", "libunwind.dll", "libomp.dll"],
        );
        let shared = root.join("shared");
        fs::create_dir_all(&shared).unwrap();

        let staged = stage_runtime_dlls(&shared, &old_bin, &[old_bin.clone()]).unwrap();
        assert_eq!(staged.len(), 2);

        // Switching versions must not leave the old set behind.
        let staged = stage_runtime_dlls(&shared, &new_bin, &[old_bin.clone(), new_bin.clone()]).unwrap();
        assert_eq!(staged.len(), 3);
        assert!(shared.join("libomp.dll").is_file());
        assert!(shared.join("libc++.dll").is_file());

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn stage_leaves_unmanaged_files_alone() {
        let root = std::env::temp_dir().join(format!("newenv-dll-keep-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let bin = make_toolchain(&root.join("tc"), &["libc++.dll"]);
        let shared = root.join("shared");
        fs::create_dir_all(&shared).unwrap();
        fs::write(shared.join("user-note.txt"), b"keep me").unwrap();

        stage_runtime_dlls(&shared, &bin, &[bin.clone()]).unwrap();
        assert!(shared.join("user-note.txt").is_file());

        clear_runtime_dlls(&shared, &[bin.clone()]).unwrap();
        assert!(!shared.join("libc++.dll").exists());
        assert!(shared.join("user-note.txt").is_file());

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn mysql_commands_prefer_mysql_then_mariadb() {
        // Both runtimes ship these names; the table decides who wins.
        for command in ["mysql", "mysqldump", "mysqladmin"] {
            assert_eq!(
                command_owner_rank(command, "mysql"),
                Some(0),
                "{command} should rank MySQL first"
            );
            assert_eq!(
                command_owner_rank(command, "mariadb"),
                Some(1),
                "{command} should rank MariaDB second"
            );
        }
    }

    #[test]
    fn mariadb_keeps_its_own_command_out_of_contention() {
        // `mariadb` is exclusive, so it must not appear in the owner table.
        assert_eq!(command_owner_rank("mariadb", "mariadb"), None);
        assert_eq!(contested_owner("mariadb", |_| true), None);
    }

    #[test]
    fn contested_owner_respects_active_set() {
        let only_mariadb = contested_owner("mysql", |runtime| runtime == "mariadb");
        assert_eq!(only_mariadb, Some("mariadb"));

        let only_mysql = contested_owner("mysql", |runtime| runtime == "mysql");
        assert_eq!(only_mysql, Some("mysql"));

        // Both active: MySQL wins because it ranks first.
        let both = contested_owner("mysql", |_| true);
        assert_eq!(both, Some("mysql"));

        let neither = contested_owner("mysql", |_| false);
        assert_eq!(neither, None);
    }

    #[test]
    fn uncontested_commands_have_no_owner_rule() {
        for command in ["php", "node", "psql", "clang"] {
            assert_eq!(command_owner_rank(command, "php"), None);
            assert_eq!(contested_owner(command, |_| true), None);
        }
    }

    #[test]
    fn mysql_commands_are_declared_by_both_runtimes() {
        let mariadb = command_names("mariadb").unwrap();
        let mysql = command_names("mysql").unwrap();
        for command in ["mysql", "mysqldump", "mysqladmin"] {
            assert!(mariadb.contains(&command), "mariadb should declare {command}");
            assert!(mysql.contains(&command), "mysql should declare {command}");
        }
        assert!(mariadb.contains(&"mariadb"));
        assert!(!mysql.contains(&"mariadb"));
    }

    #[test]
    fn java_shim_commands_are_unique() {
        let names = command_names("java").unwrap();
        assert_eq!(names.len(), 21);
        assert!(names.contains(&"java"));
        assert!(names.contains(&"javac"));
        assert!(names.contains(&"keytool"));
        assert!(!names.contains(&"javaw"));

        let mut sorted = names.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len());
    }

    #[test]
    fn python_script_shims_are_reconciled_without_overwriting_user_files() {
        let root = std::env::temp_dir().join(format!(
            "newenv-python-script-shims-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let bin = root.join("bin");
        let python_root = root.join("versions/python/3.15.3-standalone-x64");
        let scripts = python_root.join("Scripts");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&scripts).unwrap();
        fs::write(bin.join("newenv.exe"), b"newenv-shim").unwrap();
        fs::write(bin.join("conflicting.exe"), b"user-file").unwrap();
        fs::write(scripts.join("pytest.exe"), b"pytest-launcher").unwrap();
        fs::write(scripts.join("conflicting.exe"), b"package-launcher").unwrap();
        fs::write(scripts.join("PIP.exe"), b"reserved-launcher").unwrap();
        fs::write(scripts.join("my tool.exe"), b"spaced-launcher").unwrap();

        let mut state = crate::state::State::empty();
        state.installed.push(crate::state::InstalledRuntime {
            runtime: "python".into(),
            version: "3.15.3".into(),
            variant: "standalone-x64".into(),
            path: python_root.clone(),
            source_url: "local".into(),
            sha256: "0".repeat(64),
            installed_at: "2026-12-23T00:00:00Z".into(),
            status: "ok".into(),
            commands: BTreeMap::new(),
        });
        state.save(&root).unwrap();

        let report = refresh_python_script_shims(&root).unwrap();
        assert_eq!(report.commands, vec!["pytest"]);
        assert_eq!(report.added, vec!["pytest"]);
        assert_eq!(report.skipped_conflicts, vec!["conflicting"]);
        assert!(bin.join("pytest.exe").is_file());
        assert!(!bin.join("pip.exe").exists());
        assert!(!bin.join("my tool.exe").exists());
        assert_eq!(fs::read(bin.join("conflicting.exe")).unwrap(), b"user-file");
        assert!(is_python_script_shim(&root, "pytest"));
        assert!(!is_python_script_shim(&root, "pip"));
        assert!(!is_python_script_shim(&root, "conflicting"));

        fs::remove_file(scripts.join("pytest.exe")).unwrap();
        let report = refresh_python_script_shims(&root).unwrap();
        assert!(report.commands.is_empty());
        assert_eq!(report.removed, vec!["pytest"]);
        assert!(!bin.join("pytest.exe").exists());
        assert_eq!(fs::read(bin.join("conflicting.exe")).unwrap(), b"user-file");

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn java_command_files_only_include_existing_binaries() {
        let root =
            std::env::temp_dir().join(format!("newenv-java-command-files-{}", std::process::id()));
        let bin = root.join("bin");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("java.exe"), b"").unwrap();
        fs::write(bin.join("javac.exe"), b"").unwrap();

        let commands = java_command_files(&root);
        assert_eq!(commands.len(), 2);
        assert_eq!(
            commands.get("java").map(String::as_str),
            Some("bin\\java.exe")
        );
        assert_eq!(
            commands.get("javac").map(String::as_str),
            Some("bin\\javac.exe")
        );
        assert!(!commands.contains_key("jshell"));

        fs::remove_dir_all(&root).unwrap();
    }
}

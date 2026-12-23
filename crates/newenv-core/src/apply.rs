use crate::{
    capabilities,
    config::Config,
    env,
    error::Result,
    shim,
    state::State,
    state_writer::state_writer,
};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

/// A user environment variable changed (or deliberately left alone) while
/// applying the current selection.
#[derive(Debug, Clone, Default)]
pub struct EnvChange {
    pub var: String,
    pub previous: Option<String>,
    pub managed_value: String,
    pub adopted: bool,
    pub restored: bool,
    pub left_unchanged: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ApplyReport {
    pub env_changes: Vec<EnvChange>,
    pub warnings: Vec<String>,
    pub staged_dlls: Vec<String>,
    pub cleared_dlls: Vec<String>,
    pub shims_removed: Vec<String>,
    pub shim_remove_errors: Vec<(String, String)>,
    /// File-level staging/clearing error; callers decide whether to surface it
    /// as a failed operation or as a warning.
    pub dll_error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ReconcileOptions {
    /// Restrict environment/DLL reconciliation to one runtime. `None` applies
    /// all declared bindings (useful for a future explicit repair action).
    pub runtime: Option<String>,
    /// Extra bin directories whose managed files still need cleanup (e.g. a
    /// version that has just been moved to the trash directory).
    pub cleanup_dll_bins: Vec<PathBuf>,
    /// Remove shims for commands no installed runtime provides anymore.
    pub remove_stale_shims: bool,
    /// Apply an explicit selection even when the variable was changed outside
    /// NewEnv while the same selection was already recorded.
    pub force_env: bool,
}

enum EnvAction {
    Set { var: String, value: String },
    Restore { var: String, previous: Option<String> },
}

/// Bring derived system state (user environment variables, staged runtime
/// DLLs, stale shims) in line with installed versions and selections.
pub fn reconcile(config: &Config, options: &ReconcileOptions) -> Result<ApplyReport> {
    let mut report = ApplyReport::default();

    let (actions, changes) = plan_env(config, options)?;
    report.env_changes = changes;
    for action in actions {
        match action {
            EnvAction::Set { var, value } => {
                env::set_env_var(&var, &value)?;
            }
            EnvAction::Restore { var, previous } => {
                if let Err(err) = env::restore_env_var(&var, previous.as_deref()) {
                    report
                        .warnings
                        .push(format!("{var} could not be restored: {err}"));
                }
            }
        }
    }

    let state = State::load(&config.install_root)?;
    reconcile_dlls(config, &state, options, &mut report);
    if options.remove_stale_shims {
        reconcile_shims(config, &state, &mut report);
    }
    if let Err(err) = shim::refresh_python_script_shims(&config.install_root) {
        report
            .warnings
            .push(format!("Python Scripts shims could not be refreshed: {err}"));
    }
    Ok(report)
}

fn plan_env(
    config: &Config,
    options: &ReconcileOptions,
) -> Result<(Vec<EnvAction>, Vec<EnvChange>)> {
    let config = config.clone();
    let runtime = options.runtime.clone();
    let force_env = options.force_env;
    state_writer().mutate_with(config.install_root.clone(), move |state| {
        plan_env_in_state(&config, state, runtime.as_deref(), force_env)
    })
}

fn plan_env_in_state(
    config: &Config,
    state: &mut State,
    only_runtime: Option<&str>,
    force_env: bool,
) -> Result<(Vec<EnvAction>, Vec<EnvChange>)> {
    let mut actions = Vec::new();
    let mut changes = Vec::new();

    for capabilities in capabilities::RUNTIMES {
        if let Some(runtime) = only_runtime {
            if capabilities.id != runtime {
                continue;
            }
        }
        for var in capabilities.user_env {
            let selected_target = state.active.get(capabilities.id).and_then(|key| {
                state
                    .installed
                    .iter()
                    .find(|entry| {
                        entry.runtime == capabilities.id
                            && entry.version == key.version
                            && entry.variant == key.variant
                    })
                    .map(|entry| entry.path.clone())
            });
            let current = env::read_env_var(var)?.filter(|value| !value.trim().is_empty());
            match selected_target {
                Some(target) => plan_env_select(
                    config,
                    state,
                    capabilities.id,
                    var,
                    &target,
                    current.as_deref(),
                    force_env,
                    &mut actions,
                    &mut changes,
                ),
                None => plan_env_unselect(
                    state,
                    capabilities.id,
                    var,
                    current.as_deref(),
                    &mut actions,
                    &mut changes,
                ),
            }
        }
    }

    Ok((actions, changes))
}

#[allow(clippy::too_many_arguments)]
fn plan_env_select(
    config: &Config,
    state: &mut State,
    runtime: &str,
    var: &str,
    target: &Path,
    current: Option<&str>,
    force_env: bool,
    actions: &mut Vec<EnvAction>,
    changes: &mut Vec<EnvChange>,
) {
    let target_string = target.to_string_lossy().into_owned();
    let matches_target = current.is_some_and(|value| env::path_matches(value, target));
    let existing = state.env_ownership.get(var).cloned();
    let same_managed = existing
        .as_ref()
        .and_then(|record| record.managed_value.as_deref())
        .is_some_and(|value| env::path_matches(value, target));
    let mut record = existing.unwrap_or_default();
    record.runtime = runtime.to_string();

    if matches_target {
        record.managed_value = Some(target_string.clone());
        state.env_ownership.insert(var.to_string(), record);
        changes.push(EnvChange {
            var: var.to_string(),
            previous: None,
            managed_value: target_string,
            adopted: false,
            restored: false,
            left_unchanged: false,
        });
        return;
    }

    if same_managed && !force_env {
        // The selection already points at this target and the variable was
        // changed outside NewEnv. Leave it alone until an explicit selection
        // or restore happens.
        changes.push(EnvChange {
            var: var.to_string(),
            previous: None,
            managed_value: target_string,
            adopted: false,
            restored: false,
            left_unchanged: true,
        });
        return;
    }

    let mut adopted = false;
    match current {
        Some(value) if !is_newenv_runtime_path(config, runtime, value) => {
            // External value set before the first takeover, or changed while
            // active: keep the latest external value as the one to restore.
            record.original = Some(value.to_string());
            record.taken_over = true;
            adopted = true;
        }
        Some(_) if !record.taken_over => {
            // Variable already points into NewEnv's tree but the backup record
            // is missing (e.g. state was recreated).
            record.original = None;
            record.taken_over = true;
        }
        Some(_) => {}
        None => {
            if !record.taken_over {
                record.taken_over = true;
                record.original = None;
            }
        }
    }
    record.managed_value = Some(target_string.clone());
    state.env_ownership.insert(var.to_string(), record);
    actions.push(EnvAction::Set {
        var: var.to_string(),
        value: target_string.clone(),
    });
    changes.push(EnvChange {
        var: var.to_string(),
        previous: if adopted {
            current.map(str::to_string)
        } else {
            None
        },
        managed_value: target_string,
        adopted,
        restored: false,
        left_unchanged: false,
    });
}

fn plan_env_unselect(
    state: &mut State,
    runtime: &str,
    var: &str,
    current: Option<&str>,
    actions: &mut Vec<EnvAction>,
    changes: &mut Vec<EnvChange>,
) {
    let Some(record) = state.env_ownership.get(var).cloned() else {
        return;
    };
    let record_runtime = if record.runtime.is_empty() {
        runtime
    } else {
        record.runtime.as_str()
    };
    if record_runtime != runtime {
        return;
    }

    let managed = record.managed_value.clone();
    let owns_current = match (current, managed.as_deref()) {
        (Some(value), Some(target)) => env::path_matches(value, Path::new(target)),
        _ => false,
    };
    let previous = if record.taken_over {
        record.original.clone()
    } else {
        None
    };

    if owns_current {
        let managed_value = managed.unwrap_or_default();
        state.env_ownership.remove(var);
        actions.push(EnvAction::Restore {
            var: var.to_string(),
            previous: previous.clone(),
        });
        changes.push(EnvChange {
            var: var.to_string(),
            previous,
            managed_value,
            adopted: false,
            restored: true,
            left_unchanged: false,
        });
    } else {
        // External modification: never overwrite it. Drop the backup record
        // once the last version of the runtime is gone.
        let still_installed = state
            .installed
            .iter()
            .any(|entry| entry.runtime == runtime);
        if !still_installed {
            state.env_ownership.remove(var);
        }
        changes.push(EnvChange {
            var: var.to_string(),
            previous,
            managed_value: managed.unwrap_or_default(),
            adopted: false,
            restored: false,
            left_unchanged: true,
        });
    }
}

fn is_newenv_runtime_path(config: &Config, runtime: &str, value: &str) -> bool {
    let root = env::normalize_path(
        &config
            .install_root
            .join("versions")
            .join(runtime)
            .to_string_lossy(),
    );
    let value = env::normalize_path(value);
    value == root || value.starts_with(&format!("{root}\\"))
}

fn reconcile_dlls(
    config: &Config,
    state: &State,
    options: &ReconcileOptions,
    report: &mut ApplyReport,
) {
    for capabilities in capabilities::RUNTIMES {
        if !capabilities.stage_dlls {
            continue;
        }
        if let Some(runtime) = options.runtime.as_deref() {
            if runtime != capabilities.id {
                continue;
            }
        }
        let mut managed_bins: Vec<PathBuf> = state
            .installed
            .iter()
            .filter(|entry| entry.runtime == capabilities.id)
            .map(|entry| entry.path.join("bin"))
            .collect();
        if options.runtime.as_deref() == Some(capabilities.id) {
            managed_bins.extend(options.cleanup_dll_bins.iter().cloned());
        }

        let selected = state.active.get(capabilities.id).and_then(|key| {
            state.installed.iter().find(|entry| {
                entry.runtime == capabilities.id
                    && entry.version == key.version
                    && entry.variant == key.variant
            })
        });
        if let Some(entry) = selected {
            match shim::stage_runtime_dlls(
                &config.bin_dir(),
                &entry.path.join("bin"),
                &managed_bins,
            ) {
                Ok(staged) => report.staged_dlls.extend(staged),
                Err(err) => report.dll_error = Some(err.to_string()),
            }
        } else if !managed_bins.is_empty() {
            match shim::clear_runtime_dlls(&config.bin_dir(), &managed_bins) {
                Ok(removed) => report.cleared_dlls.extend(removed),
                Err(err) => report.dll_error = Some(err.to_string()),
            }
        }
    }
}

fn reconcile_shims(config: &Config, state: &State, report: &mut ApplyReport) {
    let desired: BTreeSet<&'static str> = state
        .installed
        .iter()
        .filter_map(|entry| capabilities::runtime_capabilities(&entry.runtime))
        .flat_map(|capabilities| capabilities.shim_names.iter().copied())
        .collect();
    let bin = config.bin_dir();
    for capabilities in capabilities::RUNTIMES {
        for command in capabilities.shim_names {
            if desired.contains(command) {
                continue;
            }
            let shim = bin.join(format!("{command}.exe"));
            if !shim.exists() {
                continue;
            }
            match std::fs::remove_file(&shim) {
                Ok(_) => report.shims_removed.push((*command).to_string()),
                Err(err) => report
                    .shim_remove_errors
                    .push(((*command).to_string(), err.to_string())),
            }
        }
    }
}

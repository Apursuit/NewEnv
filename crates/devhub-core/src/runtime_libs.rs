//! Detection of Microsoft Visual C++ runtime libraries required by the
//! downloaded runtimes. Detection is read-only: it checks the sentinel DLLs in
//! `System32` first, falling back to the registry keys written by the official
//! redistributable installers. Nothing is installed automatically; the UI
//! opens the official download page on user request.

use std::path::PathBuf;

use winreg::{
    RegKey,
    enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY},
};

/// A VC++ redistributable that some DevHub runtimes depend on.
#[derive(Clone, Copy, Debug)]
pub struct RuntimeLibrary {
    /// Short id used as a stable UI key.
    pub id: &'static str,
    /// Display name shown in the settings page.
    pub name: &'static str,
    /// Official page or direct download opened with `cx.open_url`.
    pub download_url: &'static str,
    /// Sentinel DLLs in System32. All must be present for a positive DLL check.
    pub dlls: &'static [&'static str],
    /// Registry subkey under `HKLM\SOFTWARE\Microsoft\VisualStudio`.
    pub registry_subkey: &'static str,
}

/// The three redistributables that cover every runtime currently in the
/// manifest. 2015/2017/2019/2022 share a single installer and registry key.
pub const RUNTIME_LIBRARIES: [RuntimeLibrary; 3] = [
    RuntimeLibrary {
        id: "vc2015-2022",
        name: "Visual C++ 2015-2022 x64",
        download_url: "https://aka.ms/vs/17/release/vc_redist.x64.exe",
        dlls: &["vcruntime140.dll", "msvcp140.dll"],
        registry_subkey: "SOFTWARE\\Microsoft\\VisualStudio\\14.0\\VC\\Runtimes\\X64",
    },
    RuntimeLibrary {
        id: "vc2013",
        name: "Visual C++ 2013 x64",
        // Microsoft retired the direct link; the official page lists a live
        // download and documents the redistributable.
        download_url: "https://www.microsoft.com/en-US/download/details.aspx?id=40784",
        dlls: &["msvcr120.dll", "msvcp120.dll"],
        registry_subkey: "SOFTWARE\\Microsoft\\VisualStudio\\12.0\\VC\\Runtimes\\X64",
    },
    RuntimeLibrary {
        id: "vc2012",
        name: "Visual C++ 2012 x64",
        download_url:
            "https://download.microsoft.com/download/1/6/B/16B06F60-3B20-4FF2-B699-5E9B7962F9AE/VSU_4/vcredist_x64.exe",
        dlls: &["msvcr110.dll", "msvcp110.dll"],
        registry_subkey: "SOFTWARE\\Microsoft\\VisualStudio\\11.0\\VC\\Runtimes\\X64",
    },
];

fn system32_dir() -> PathBuf {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Windows"));
    root.join("System32")
}

/// DLL presence is the primary signal: a runtime can load as long as the DLLs
/// exist, even if the registry key was removed by a cleanup tool.
fn dlls_present(lib: &RuntimeLibrary) -> bool {
    let dir = system32_dir();
    lib.dlls.iter().all(|dll| dir.join(dll).is_file())
}

/// Registry is a fallback only. Accept both REG_DWORD and REG_SZ because the
/// installers are inconsistent across years. Missing or unreadable keys are
/// reported as "not installed" rather than an error.
fn registry_reports_installed(lib: &RuntimeLibrary) -> bool {
    let Ok(local_machine) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(
        lib.registry_subkey,
        KEY_READ | KEY_WOW64_64KEY,
    ) else {
        return false;
    };
    if let Ok(value) = local_machine.get_value::<u32, _>("Installed") {
        return value == 1;
    }
    matches!(
        local_machine.get_value::<String, _>("Installed"),
        Ok(value) if value == "1"
    )
}

/// Whether this redistributable is usable on the current machine.
/// DLL presence wins; the registry is only consulted when a DLL is missing.
pub fn is_library_installed(lib: &RuntimeLibrary) -> bool {
    dlls_present(lib) || registry_reports_installed(lib)
}

/// Snapshot of all tracked runtime libraries for the settings page.
#[derive(Clone, Copy, Debug)]
pub struct LibraryStatus {
    pub id: &'static str,
    pub name: &'static str,
    pub download_url: &'static str,
    pub installed: bool,
}

pub fn library_statuses() -> Vec<LibraryStatus> {
    RUNTIME_LIBRARIES
        .iter()
        .map(|lib| LibraryStatus {
            id: lib.id,
            name: lib.name,
            download_url: lib.download_url,
            installed: is_library_installed(lib),
        })
        .collect()
}

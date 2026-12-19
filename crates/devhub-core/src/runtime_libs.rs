//! Detection of Microsoft Visual C++ runtime libraries required by the
//! downloaded runtimes. Detection is read-only: it checks the sentinel DLLs in
//! `System32` first, falling back to the registry keys written by the official
//! redistributable installers. Nothing is installed automatically; the UI
//! opens the official download page on user request.

use std::path::{Path, PathBuf};

use winreg::{
    RegKey,
    enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY},
};

/// PHP 8.6+ is built with Visual Studio 2026 (VS18) and requires the
/// Visual C++ v14 runtime 14.51 or newer. The redistributable version must be
/// at least as new as the toolset used to build the runtime.
pub const VC14_MIN_VERSION: (u16, u16) = (14, 51);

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
    /// Minimum required `major.minor` DLL version, when known.
    pub min_version: Option<(u16, u16)>,
}

/// The three redistributables that cover every runtime currently in the
/// manifest. 2015/2017/2019/2022/2026 share the v14 redistributable; the
/// latest supported installer is available through `aka.ms/vc14`.
pub const RUNTIME_LIBRARIES: [RuntimeLibrary; 3] = [
    RuntimeLibrary {
        id: "vc2015-2026",
        name: "Visual C++ 2015-2026 x64",
        download_url: "https://aka.ms/vc14/vc_redist.x64.exe",
        dlls: &["vcruntime140.dll", "msvcp140.dll"],
        registry_subkey: "SOFTWARE\\Microsoft\\VisualStudio\\14.0\\VC\\Runtimes\\X64",
        min_version: Some(VC14_MIN_VERSION),
    },
    RuntimeLibrary {
        id: "vc2013",
        name: "Visual C++ 2013 x64",
        // Microsoft retired the direct link; the official page lists a live
        // download and documents the redistributable.
        download_url: "https://www.microsoft.com/en-US/download/details.aspx?id=40784",
        dlls: &["msvcr120.dll", "msvcp120.dll"],
        registry_subkey: "SOFTWARE\\Microsoft\\VisualStudio\\12.0\\VC\\Runtimes\\X64",
        min_version: None,
    },
    RuntimeLibrary {
        id: "vc2012",
        name: "Visual C++ 2012 x64",
        download_url:
            "https://download.microsoft.com/download/1/6/B/16B06F60-3B20-4FF2-B699-5E9B7962F9AE/VSU_4/vcredist_x64.exe",
        dlls: &["msvcr110.dll", "msvcp110.dll"],
        registry_subkey: "SOFTWARE\\Microsoft\\VisualStudio\\11.0\\VC\\Runtimes\\X64",
        min_version: None,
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

#[cfg(windows)]
fn file_version(path: &Path) -> Option<(u16, u16, u16, u16)> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
    };

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut handle = 0_u32;
    let size = unsafe { GetFileVersionInfoSizeW(wide.as_ptr(), &mut handle) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0_u8; size as usize];
    if unsafe {
        GetFileVersionInfoW(
            wide.as_ptr(),
            0,
            size,
            data.as_mut_ptr() as *mut core::ffi::c_void,
        )
    } == 0
    {
        return None;
    }
    let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
    let mut len = 0_u32;
    let query: Vec<u16> = "\\".encode_utf16().chain(std::iter::once(0)).collect();
    if unsafe {
        VerQueryValueW(
            data.as_ptr() as *const core::ffi::c_void,
            query.as_ptr(),
            &mut ptr,
            &mut len,
        )
    } == 0
        || ptr.is_null()
        || (len as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>()
    {
        return None;
    }
    let info = unsafe { *(ptr as *const VS_FIXEDFILEINFO) };
    Some((
        (info.dwFileVersionMS >> 16) as u16,
        (info.dwFileVersionMS & 0xffff) as u16,
        (info.dwFileVersionLS >> 16) as u16,
        (info.dwFileVersionLS & 0xffff) as u16,
    ))
}

#[cfg(not(windows))]
fn file_version(_path: &Path) -> Option<(u16, u16, u16, u16)> {
    None
}

fn vc14_version_full() -> Option<(u16, u16, u16, u16)> {
    file_version(&system32_dir().join("vcruntime140.dll"))
}

/// Installed Visual C++ v14 runtime version, e.g. `"14.40.33810.0"`.
pub fn vc14_runtime_version() -> Option<String> {
    vc14_version_full().map(|(a, b, c, d)| format!("{a}.{b}.{c}.{d}"))
}

fn vc14_version_satisfies_minimum() -> Option<bool> {
    let (major, minor, _, _) = vc14_version_full()?;
    Some((major, minor) >= VC14_MIN_VERSION)
}

/// Whether this redistributable is usable on the current machine.
/// DLL presence is required; for v14 the DLL file version must also satisfy
/// the minimum runtime version required by the bundled runtimes.
pub fn is_library_installed(lib: &RuntimeLibrary) -> bool {
    if dlls_present(lib) {
        if lib.min_version.is_some() {
            return vc14_version_satisfies_minimum().unwrap_or(true);
        }
        return true;
    }
    registry_reports_installed(lib)
}

/// Snapshot of all tracked runtime libraries for the settings page.
#[derive(Clone, Debug)]
pub struct LibraryStatus {
    pub id: &'static str,
    pub name: &'static str,
    pub download_url: &'static str,
    pub installed: bool,
    pub outdated: bool,
}

pub fn library_statuses() -> Vec<LibraryStatus> {
    RUNTIME_LIBRARIES
        .iter()
        .map(|lib| {
            let present = dlls_present(lib);
            let version_ok = if lib.min_version.is_some() && present {
                vc14_version_satisfies_minimum()
            } else {
                None
            };
            let outdated = matches!(version_ok, Some(false));
            let installed = if present {
                !outdated
            } else {
                registry_reports_installed(lib)
            };
            LibraryStatus {
                id: lib.id,
                name: lib.name,
                download_url: lib.download_url,
                installed,
                outdated,
            }
        })
        .collect()
}

//! Registry and shell integration: toast identity, start at login, "Send to" menu.

use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RegDeleteKeyValueW, RegOpenKeyExW, RegCloseKey, HKEY,
    RegSetKeyValueW,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface, PCWSTR};

fn set_string(subkey: &str, name: &str, value: &str) -> bool {
    let data: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(subkey),
            &HSTRING::from(name),
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            (data.len() * 2) as u32,
        )
        .is_ok()
    }
}

fn delete_value(subkey: &str, name: &str) {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(subkey), &HSTRING::from(name));
    }
}

#[allow(dead_code)]
fn key_exists(subkey: &str) -> bool {
    let mut h = HKEY::default();
    unsafe {
        let ok = RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(subkey), None, KEY_SET_VALUE, &mut h).is_ok();
        if ok {
            let _ = RegCloseKey(h);
        }
        ok
    }
}

/// Name and icon shown on toasts for an unpackaged app.
pub fn register_aumid(aumid: &str, display_name: &str, icon: &Path) {
    let k = format!(r"Software\Classes\AppUserModelId\{aumid}");
    set_string(&k, "DisplayName", display_name);
    set_string(&k, "IconUri", &icon.to_string_lossy());
    set_string(&k, "IconBackgroundColor", "FF2F5BEA");
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

pub fn set_start_at_login(name: &str, on: bool) {
    if on {
        if let Ok(exe) = std::env::current_exe() {
            set_string(RUN_KEY, name, &format!("\"{}\" --background", exe.display()));
        }
    } else {
        delete_value(RUN_KEY, name);
    }
}

fn sendto_path(app_name: &str) -> Option<PathBuf> {
    Some(dirs::data_dir()?.join(r"Microsoft\Windows\SendTo").join(format!("{app_name} (send to phone).lnk")))
}

/// Explorer right-click → Send to → "<App> (send to phone)". Runs on its own STA thread.
pub fn install_send_to(app_name: &str) {
    let Some(path) = sendto_path(app_name) else { return };
    let Ok(exe) = std::env::current_exe() else { return };
    std::thread::spawn(move || unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return;
        }
        let r: windows::core::Result<()> = (|| {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))?;
            link.SetArguments(&HSTRING::from("--send"))?;
            link.SetDescription(&HSTRING::from("Send these files to your phone"))?;
            link.SetIconLocation(&HSTRING::from(exe.as_os_str()), 0)?;
            let pf: IPersistFile = link.cast()?;
            pf.Save(PCWSTR(HSTRING::from(path.as_os_str()).as_ptr()), true)
        })();
        let _ = r;
        CoUninitialize();
    });
}

#[allow(dead_code)] // used by the uninstaller hook later
pub fn remove_send_to(app_name: &str) {
    if let Some(p) = sendto_path(app_name) {
        let _ = std::fs::remove_file(p);
    }
}

/// Open a file with its default app / show it selected in Explorer.
pub fn open_path(p: &str) {
    let _ = std::process::Command::new("explorer").arg(p).spawn();
}

pub fn reveal_path(p: &str) {
    let _ = std::process::Command::new("explorer").arg(format!("/select,{p}")).spawn();
}

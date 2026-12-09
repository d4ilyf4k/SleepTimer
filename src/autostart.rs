use std::env;

pub fn is_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        return windows::is_enabled();
    }
    #[cfg(target_os = "linux")]
    {
        return linux::is_enabled();
    }
    #[cfg(target_os = "macos")]
    {
        return macos::is_enabled();
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    false
}

pub fn set_enabled(enable: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        return windows::set_enabled(enable);
    }
    #[cfg(target_os = "linux")]
    {
        return linux::set_enabled(enable);
    }
    #[cfg(target_os = "macos")]
    {
        return macos::set_enabled(enable);
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = enable;
        Err("Autostart is not supported on this OS".to_string())
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    const HKEY_CURRENT_USER: isize = -2147483647; // 0x80000001
    const KEY_READ: u32 = 0x20019;
    const KEY_WRITE: u32 = 0x20006;
    const REG_SZ: u32 = 1;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            hkey: isize,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut isize,
        ) -> i32;
        fn RegQueryValueExW(
            hkey: isize,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            hkey: isize,
            lp_value_name: *const u16,
            reserved: u32,
            dw_type: u32,
            lp_data: *const u8,
            cb_data: u32,
        ) -> i32;
        fn RegDeleteValueW(hkey: isize, lp_value_name: *const u16) -> i32;
        fn RegCloseKey(hkey: isize) -> i32;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub fn is_enabled() -> bool {
        let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        let name = to_wide("SleepTimer");
        let mut hkey: isize = 0;

        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
                return false;
            }
            let mut size: u32 = 0;
            let res = RegQueryValueExW(
                hkey,
                name.as_ptr(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut size,
            );
            RegCloseKey(hkey);
            res == 0
        }
    }

    pub fn set_enabled(enable: bool) -> Result<(), String> {
        let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        let name = to_wide("SleepTimer");
        let mut hkey: isize = 0;

        unsafe {
            let open_res =
                RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_WRITE, &mut hkey);
            if open_res != 0 {
                return Err(format!("RegOpenKeyExW error: {open_res}"));
            }

            let res = if enable {
                let exe = env::current_exe().map_err(|e| e.to_string())?;
                let cmd = format!("\"{}\" --daemon", exe.display());
                let wide_cmd = to_wide(&cmd);
                let bytes_len = (wide_cmd.len() * 2) as u32;
                RegSetValueExW(
                    hkey,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    wide_cmd.as_ptr() as *const u8,
                    bytes_len,
                )
            } else {
                let del = RegDeleteValueW(hkey, name.as_ptr());
                if del == 2 {
                    0 // ERROR_FILE_NOT_FOUND — уже удалено
                } else {
                    del
                }
            };

            RegCloseKey(hkey);
            if res == 0 {
                Ok(())
            } else {
                Err(format!("Registry operation failed: {res}"))
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn desktop_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("autostart").join("SleepTimer.desktop"))
    }

    pub fn is_enabled() -> bool {
        desktop_path().map(|p| p.exists()).unwrap_or(false)
    }

    pub fn set_enabled(enable: bool) -> Result<(), String> {
        let path = desktop_path().ok_or("Cannot locate ~/.config/autostart")?;
        if enable {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let exe = env::current_exe().map_err(|e| e.to_string())?;
            let content = format!(
                "[Desktop Entry]\nType=Application\nName=Sleep Timer\nExec=\"{}\" --daemon\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
                exe.display()
            );
            fs::write(path, content).map_err(|e| e.to_string())?;
        } else if path.exists() {
            fs::remove_file(path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn plist_path() -> Option<PathBuf> {
        dirs::home_dir().map(|h| {
            h.join("Library")
                .join("LaunchAgents")
                .join("com.d4ilyf4k.sleeptimer.plist")
        })
    }

    pub fn is_enabled() -> bool {
        plist_path().map(|p| p.exists()).unwrap_or(false)
    }

    pub fn set_enabled(enable: bool) -> Result<(), String> {
        let path = plist_path().ok_or("Cannot locate ~/Library/LaunchAgents")?;
        if enable {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let exe = env::current_exe().map_err(|e| e.to_string())?;
            let content = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://apple.com">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>com.d4ilyf4k.sleeptimer</string>
    <key>ProgramArguments</key>
    <array>
        <string>{}</string>
        <string>--daemon</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
</dict>
</plist>
"#,
                exe.display()
            );
            fs::write(path, content).map_err(|e| e.to_string())?;
        } else if path.exists() {
            fs::remove_file(path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

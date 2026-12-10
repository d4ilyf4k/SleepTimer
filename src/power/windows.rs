use super::{PowerManager, SleepMode};

#[repr(C)]
struct SystemPowerCapabilities {
    power_button_present: u8,
    sleep_button_present: u8,
    lid_present: u8,
    system_s1: u8,
    system_s2: u8,
    system_s3: u8,
    system_s4: u8, // <--- Флаг поддержки гибернации (S4) и наличия hiberfil.sys
    system_s5: u8,
    hiber_file_present: u8,
    // Остальные поля структуры (запас байт под полную структуру Win32)
    _padding: [u8; 64],
}

impl Default for SystemPowerCapabilities {
    fn default() -> Self {
        Self {
            power_button_present: 0,
            sleep_button_present: 0,
            lid_present: 0,
            system_s1: 0,
            system_s2: 0,
            system_s3: 0,
            system_s4: 0,
            system_s5: 0,
            hiber_file_present: 0,
            _padding: [0u8; 64],
        }
    }
}

#[link(name = "powrprof")]
extern "system" {
    fn SetSuspendState(hibernate: u8, force: u8, wakeup_events_disabled: u8) -> u8;
    fn GetPwrCapabilities(lpspc: *mut SystemPowerCapabilities) -> u8;
}

pub struct OsPowerManager;

#[repr(C)]
struct Luid {
    low_part: u32,
    high_part: i32,
}

#[repr(C)]
struct LuidAndAttributes {
    luid: Luid,
    attributes: u32,
}

#[repr(C)]
struct TokenPrivileges {
    privilege_count: u32,
    privileges: [LuidAndAttributes; 1],
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> isize;
    fn CloseHandle(h_object: isize) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(
        process_handle: isize,
        desired_access: u32,
        token_handle: *mut isize,
    ) -> i32;
    fn LookupPrivilegeValueW(
        lp_system_name: *const u16,
        lp_name: *const u16,
        lp_luid: *mut Luid,
    ) -> i32;
    fn AdjustTokenPrivileges(
        token_handle: isize,
        disable_all_privileges: i32,
        new_state: *const TokenPrivileges,
        buffer_length: u32,
        previous_state: *mut TokenPrivileges,
        return_length: *mut u32,
    ) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn ExitWindowsEx(u_flags: u32, dw_reason: u32) -> i32;
}

fn enable_shutdown_privilege() -> Result<(), String> {
    const TOKEN_ADJUST_PRIVILEGES: u32 = 0x0020;
    const TOKEN_QUERY: u32 = 0x0008;
    const SE_PRIVILEGE_ENABLED: u32 = 0x00000002;

    unsafe {
        let mut token: isize = 0;
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        ) == 0
        {
            return Err("OpenProcessToken failed".to_string());
        }

        let priv_name: Vec<u16> = "SeShutdownPrivilege\0".encode_utf16().collect();
        let mut luid = Luid {
            low_part: 0,
            high_part: 0,
        };
        if LookupPrivilegeValueW(std::ptr::null(), priv_name.as_ptr(), &mut luid) == 0 {
            CloseHandle(token);
            return Err("LookupPrivilegeValueW failed".to_string());
        }

        let tp = TokenPrivileges {
            privilege_count: 1,
            privileges: [LuidAndAttributes {
                luid,
                attributes: SE_PRIVILEGE_ENABLED,
            }],
        };

        let ok =
            AdjustTokenPrivileges(token, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut());
        CloseHandle(token);

        if ok == 0 {
            return Err("AdjustTokenPrivileges failed".to_string());
        }
        Ok(())
    }
}

impl PowerManager for OsPowerManager {
    fn execute(&self, mode: SleepMode) -> Result<(), String> {
        match mode {
            SleepMode::Suspend => {
                let result = unsafe { SetSuspendState(0, 0, 0) };
                if result != 0 {
                    Ok(())
                } else {
                    Err("WinAPI SetSuspendState (Suspend) failed".to_string())
                }
            }
            SleepMode::Hibernate => {
                let result = unsafe { SetSuspendState(1, 0, 0) };
                if result != 0 {
                    Ok(())
                } else {
                    Err("WinAPI SetSuspendState (Hibernate) failed".to_string())
                }
            }
            SleepMode::Shutdown => {
                enable_shutdown_privilege()?;
                // 0x00000008 (EWX_POWEROFF) | 0x00000001 (EWX_SHUTDOWN)
                let result = unsafe { ExitWindowsEx(0x00000008 | 0x00000001, 0) };
                if result != 0 {
                    Ok(())
                } else {
                    Err("WinAPI ExitWindowsEx (Shutdown) failed".to_string())
                }
            }
        }
    }

    fn is_hibernate_supported(&self) -> bool {
        let mut caps = SystemPowerCapabilities::default();
        let ok = unsafe { GetPwrCapabilities(&mut caps) };
        ok != 0 && caps.system_s4 != 0 && caps.hiber_file_present != 0
    }
}

#[repr(C)]
struct Msg {
    hwnd: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt_x: i32,
    pt_y: i32,
}

#[link(name = "user32")]
extern "system" {
    fn PeekMessageW(
        lp_msg: *mut Msg,
        hwnd: isize,
        w_msg_filter_min: u32,
        w_msg_filter_max: u32,
        w_remove_msg: u32,
    ) -> i32;
    fn TranslateMessage(lp_msg: *const Msg) -> i32;
    fn DispatchMessageW(lp_msg: *const Msg) -> isize;
}

pub fn pump_windows_messages() {
    unsafe {
        let mut msg = std::mem::zeroed::<Msg>();
        while PeekMessageW(&mut msg, 0, 0, 0, 1) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

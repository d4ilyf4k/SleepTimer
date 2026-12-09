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

impl PowerManager for OsPowerManager {
    fn execute(&self, mode: SleepMode) -> Result<(), String> {
        let hibernate_flag: u8 = match mode {
            SleepMode::Suspend => 0,
            SleepMode::Hibernate => 1,
        };

        let result = unsafe { SetSuspendState(hibernate_flag, 0, 0) };

        if result != 0 {
            Ok(())
        } else {
            Err(
                "WinAPI SetSuspendState вернул ошибку (проверь, включена ли гибернация)"
                    .to_string(),
            )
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

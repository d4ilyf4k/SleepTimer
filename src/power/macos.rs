use super::{PowerManager, SleepMode};
use std::ffi::{c_char, c_void, CString};

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPMFindPowerManagement(master_device_port: u32) -> u32;
    fn IOPMSleepSystem(fb: u32) -> i32;
    fn IOServiceClose(connect: u32) -> i32;
}

#[link(name = "AppKit", kind = "framework")]
extern "C" {}

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> *mut c_void;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn objc_msgSend();
}

unsafe fn sel(name: &str) -> *mut c_void {
    let cstr = CString::new(name).unwrap();
    sel_registerName(cstr.as_ptr())
}

unsafe fn cls(name: &str) -> *mut c_void {
    let cstr = CString::new(name).unwrap();
    objc_getClass(cstr.as_ptr())
}

/// Инициализируем NSApplication для трея в режиме Accessory (без иконки в Dock)
pub fn init_macos_app() {
    unsafe {
        let ns_app_cls = cls("NSApplication");
        let shared_app: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let app = shared_app(ns_app_cls, sel("sharedApplication"));

        // NSApplicationActivationPolicyAccessory = 1 (трей есть, иконки в Dock нет)
        let set_policy: extern "C" fn(*mut c_void, *mut c_void, isize) -> bool =
            std::mem::transmute(objc_msgSend as *const ());
        set_policy(app, sel("setActivationPolicy:"), 1);

        let finish: extern "C" fn(*mut c_void, *mut c_void) =
            std::mem::transmute(objc_msgSend as *const ());
        finish(app, sel("finishLaunching"));
    }
}

/// Прокачиваем события Cocoa/AppKit, чтобы работали клики по иконке и меню трея
pub fn pump_macos_events() {
    unsafe {
        let ns_app_cls = cls("NSApplication");
        let shared_app: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let app = shared_app(ns_app_cls, sel("sharedApplication"));

        let ns_string_cls = cls("NSString");
        let str_with_utf8: extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let mode_cstr = CString::new("kCFRunLoopDefaultMode").unwrap();
        let default_mode = str_with_utf8(
            ns_string_cls,
            sel("stringWithUTF8String:"),
            mode_cstr.as_ptr(),
        );

        let next_event: extern "C" fn(
            *mut c_void,
            *mut c_void,
            usize,
            *mut c_void,
            *mut c_void,
            bool,
        ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());

        let send_event: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
            std::mem::transmute(objc_msgSend as *const ());

        loop {
            // NSEventMaskAny = usize::MAX, expiration = null (неблокирующий опрос)
            let event = next_event(
                app,
                sel("nextEventMatchingMask:untilDate:inMode:dequeue:"),
                usize::MAX,
                std::ptr::null_mut(),
                default_mode,
                true,
            );
            if event.is_null() {
                break;
            }
            send_event(app, sel("sendEvent:"), event);
        }
    }
}

pub struct OsPowerManager;

impl PowerManager for OsPowerManager {
    fn execute(&self, mode: SleepMode) -> Result<(), String> {
        match mode {
            SleepMode::Suspend => unsafe {
                let fb = IOPMFindPowerManagement(0);
                if fb == 0 {
                    return Err("Не удалось получить доступ к IOPMFindPowerManagement".to_string());
                }

                let res = IOPMSleepSystem(fb);
                IOServiceClose(fb);

                if res == 0 {
                    Ok(())
                } else {
                    Err(format!("IOKit IOPMSleepSystem вернул код ошибки: {res}"))
                }
            },
            SleepMode::Hibernate => Err(
                "Классическая гибернация недоступна на macOS через IOKit (используйте Сон)"
                    .to_string(),
            ),
            SleepMode::Shutdown => {
                let status = std::process::Command::new("osascript")
                    .args(["-e", "tell application \"System Events\" to shut down"])
                    .status()
                    .map_err(|e| format!("Failed to invoke System Events shutdown: {e}"))?;
                if status.success() {
                    Ok(())
                } else {
                    Err("macOS shutdown request was cancelled or denied".to_string())
                }
            }
        }
    }

    fn is_hibernate_supported(&self) -> bool {
        false
    }
}

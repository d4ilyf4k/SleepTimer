#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepMode {
    Suspend,
    Hibernate,
    Shutdown,
}

pub trait PowerManager {
    fn execute(&self, mode: SleepMode) -> Result<(), String>;
    fn is_hibernate_supported(&self) -> bool;
}

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::OsPowerManager;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::OsPowerManager;

/// Инициализация графической подсистемы ОС перед созданием трея/окна
pub fn init_platform_gui() {
    #[cfg(target_os = "linux")]
    gtk::init().expect("Не удалось инициализировать GTK для системного трея");

    #[cfg(target_os = "macos")]
    macos::init_macos_app();
}

/// Прокачка системных событий трея в цикле отрисовки
pub fn pump_platform_events() {
    #[cfg(target_os = "linux")]
    while gtk::events_pending() {
        gtk::main_iteration_do(false);
    }

    #[cfg(target_os = "windows")]
    windows::pump_windows_messages();

    #[cfg(target_os = "macos")]
    macos::pump_macos_events();
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::OsPowerManager;

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
pub struct OsPowerManager;

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
impl PowerManager for OsPowerManager {
    fn execute(&self, _mode: SleepMode) -> Result<(), String> {
        Err("ОС пока не поддерживается".to_string())
    }
    fn is_hibernate_supported(&self) -> bool {
        false
    }
}

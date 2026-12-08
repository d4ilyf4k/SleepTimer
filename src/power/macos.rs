use super::{PowerManager, SleepMode};

// Подключаем системный фреймворк IOKit на macOS
#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPMFindPowerManagement(master_device_port: u32) -> u32;
    fn IOPMSleepSystem(fb: u32) -> i32;
    fn IOServiceClose(connect: u32) -> i32;
}

pub struct OsPowerManager;

impl PowerManager for OsPowerManager {
    fn execute(&self, mode: SleepMode) -> Result<(), String> {
        match mode {
            SleepMode::Suspend => unsafe {
                // Подключаемся к системному контроллеру питания ядра XNU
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
            SleepMode::Hibernate => {
                // На современных Mac (Apple Silicon) классическая гибернация управляемо
                // не вызывается из user-space — система сама переводит сон в глубокий Standby
                Err(
                    "Классическая гибернация недоступна на macOS через IOKit (используйте Сон)"
                        .to_string(),
                )
            }
        }
    }

    fn is_hibernate_supported(&self) -> bool {
        false // На macOS управляется самой ОС через Standby
    }
}

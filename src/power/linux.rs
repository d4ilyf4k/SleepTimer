use super::{PowerManager, SleepMode};
use zbus::blocking::Connection;

pub struct OsPowerManager;

impl PowerManager for OsPowerManager {
    fn execute(&self, mode: SleepMode) -> Result<(), String> {
        let conn = Connection::system()
            .map_err(|e| format!("Ошибка подключения к системной шине D-Bus: {e}"))?;

        let method = match mode {
            SleepMode::Suspend => "Suspend",
            SleepMode::Hibernate => "Hibernate",
            SleepMode::Shutdown => "PowerOff",
        };

        conn.call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            method,
            &(true), // interactive = true (разрешить Polkit при необходимости)
        )
        .map_err(|e| format!("Ошибка вызова D-Bus {method}: {e}"))?;

        Ok(())
    }

    fn is_hibernate_supported(&self) -> bool {
        let Ok(conn) = Connection::system() else {
            return false;
        };

        let reply = conn.call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            "CanHibernate",
            &(),
        );

        match reply {
            Ok(msg) => {
                let res: String = msg.body().deserialize().unwrap_or_default();
                res == "yes" || res == "challenge"
            }
            Err(_) => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Ru,
    En,
}

impl Lang {
    /// Автоматическое определение языка системы через нативные механизмы ОС
    pub fn detect_os() -> Self {
        #[cfg(target_os = "windows")]
        {
            #[link(name = "kernel32")]
            extern "system" {
                fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
            }
            let mut buf = [0u16; 85];
            let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
            if len > 0 {
                let locale = String::from_utf16_lossy(&buf[..(len as usize - 1)]).to_lowercase();
                if locale.starts_with("ru") {
                    return Lang::Ru;
                }
            }
            return Lang::En;
        }

        #[cfg(not(target_os = "windows"))]
        {
            for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
                if let Ok(val) = std::env::var(var) {
                    let lower = val.to_lowercase();
                    if !lower.is_empty() && lower != "c" && lower != "posix" {
                        return if lower.starts_with("ru") {
                            Lang::Ru
                        } else {
                            Lang::En
                        };
                    }
                }
            }

            // Запасной вариант для macOS при запуске .app из Finder (где ENV пустой)
            #[cfg(target_os = "macos")]
            if let Ok(out) = std::process::Command::new("defaults")
                .args(["read", "-g", "AppleLocale"])
                .output()
            {
                let locale = String::from_utf8_lossy(&out.stdout).trim().to_lowercase();
                if locale.starts_with("ru") {
                    return Lang::Ru;
                }
            }

            Lang::En
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Lang::Ru => "RU",
            Lang::En => "EN",
        }
    }

    pub fn from_code(s: &str) -> Self {
        if s.eq_ignore_ascii_case("RU") {
            Lang::Ru
        } else {
            Lang::En
        }
    }

    pub fn toggle(&self) -> Self {
        match self {
            Lang::Ru => Lang::En,
            Lang::En => Lang::Ru,
        }
    }
}

pub struct Texts {
    pub app_title: &'static str,
    pub scheduled_hibernate: &'static str,
    pub scheduled_suspend: &'static str,
    pub timer_inactive: &'static str,
    pub timer_bg_hint: &'static str,
    pub power_mode: &'static str,
    pub mode_sleep: &'static str,
    pub mode_hibernate: &'static str,
    pub quick_start: &'static str,
    pub min_short: &'static str,
    pub custom_time: &'static str,
    pub start_btn: &'static str,
    pub cancel_btn: &'static str,
    pub reset_close_btn: &'static str,
    pub quit_daemon_btn: &'static str,
    pub daemon_err: &'static str,
    pub close_dialog_title: &'static str,
    pub close_dialog_question: &'static str,
    pub close_dialog_desc: &'static str,
    pub remember_choice: &'static str,
    pub to_tray_btn: &'static str,
    pub quit_full_btn: &'static str,
    pub cancel_dialog_btn: &'static str,
    pub tray_open: &'static str,
    pub tray_cancel: &'static str,
    pub tray_quit: &'static str,
    pub tray_ready: &'static str,
    pub tray_idle: &'static str,
    pub tray_sleep_in: &'static str,
    pub tray_hib_in: &'static str,
}

pub fn tr(lang: Lang) -> Texts {
    match lang {
        Lang::Ru => Texts {
            app_title: "Управление питанием",
            scheduled_hibernate: "Запланирована ГИБЕРНАЦИЯ",
            scheduled_suspend: "Запланирован СОН",
            timer_inactive: "Таймер не активен",
            timer_bg_hint: "Закрытие окна не останавливает фоновый таймер",
            power_mode: "Режим питания:",
            mode_sleep: "🌙 Сон",
            mode_hibernate: "❄ Гибернация",
            quick_start: "Быстрый старт:",
            min_short: "мин",
            custom_time: "Своё время (в минутах):",
            start_btn: "Запустить",
            cancel_btn: "Отменить таймер",
            reset_close_btn: "Сбросить «Запомнить выбор» при закрытии",
            quit_daemon_btn: "Остановить фоновый процесс и выйти",
            daemon_err: "Ошибка демона",
            close_dialog_title: "Закрытие программы",
            close_dialog_question: "Что сделать при закрытии окна?",
            close_dialog_desc: "Если свернуть в трей, окно закроется, а таймер и иконка в трее продолжат работать.",
            remember_choice: "Запомнить выбор на эту сессию",
            to_tray_btn: "Свернуть в трей",
            quit_full_btn: "Выйти полностью",
            cancel_dialog_btn: "Отмена",
            tray_open: "Открыть Sleep Timer",
            tray_cancel: "Отменить таймер",
            tray_quit: "Полный выход",
            tray_ready: "Sleep Timer: готов",
            tray_idle: "Sleep Timer: не активен",
            tray_sleep_in: "Сон через",
            tray_hib_in: "Гибернация через",
        },
        Lang::En => Texts {
            app_title: "Power Management",
            scheduled_hibernate: "HIBERNATION Scheduled",
            scheduled_suspend: "SLEEP Scheduled",
            timer_inactive: "Timer is inactive",
            timer_bg_hint: "Closing the window keeps the background timer running",
            power_mode: "Power Mode:",
            mode_sleep: "🌙 Sleep",
            mode_hibernate: "❄ Hibernate",
            quick_start: "Quick Start:",
            min_short: "min",
            custom_time: "Custom Time (minutes):",
            start_btn: "Start",
            cancel_btn: "Cancel Timer",
            reset_close_btn: "Reset \"Remember choice\" on close",
            quit_daemon_btn: "Stop background daemon and quit",
            daemon_err: "Daemon error",
            close_dialog_title: "Close Application",
            close_dialog_question: "What should happen when closing the window?",
            close_dialog_desc: "Minimizing to tray closes the window while the timer and tray icon stay active.",
            remember_choice: "Remember my choice for this session",
            to_tray_btn: "Minimize to Tray",
            quit_full_btn: "Quit Completely",
            cancel_dialog_btn: "Cancel",
            tray_open: "Open Sleep Timer",
            tray_cancel: "Cancel Timer",
            tray_quit: "Quit Completely",
            tray_ready: "Sleep Timer: ready",
            tray_idle: "Sleep Timer: inactive",
            tray_sleep_in: "Sleep in",
            tray_hib_in: "Hibernate in",
        },
    }
}

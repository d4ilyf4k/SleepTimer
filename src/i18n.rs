#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Ru,
    Zh,
    Ja,
    Ko,
    Es,
    De,
}

impl Lang {
    pub const ALL: [Lang; 7] = [
        Lang::En,
        Lang::Ru,
        Lang::Zh,
        Lang::Ja,
        Lang::Ko,
        Lang::Es,
        Lang::De,
    ];

    pub fn from_locale_str(locale: &str) -> Self {
        let l = locale.trim().to_lowercase();
        if l.starts_with("ru") {
            Lang::Ru
        } else if l.starts_with("zh") {
            Lang::Zh
        } else if l.starts_with("ja") {
            Lang::Ja
        } else if l.starts_with("ko") {
            Lang::Ko
        } else if l.starts_with("es") {
            Lang::Es
        } else if l.starts_with("de") {
            Lang::De
        } else {
            Lang::En
        }
    }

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
                let locale = String::from_utf16_lossy(&buf[..(len as usize - 1)]);
                return Self::from_locale_str(&locale);
            }
            return Lang::En;
        }

        #[cfg(not(target_os = "windows"))]
        {
            for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
                if let Ok(val) = std::env::var(var) {
                    let lower = val.to_lowercase();
                    if !lower.is_empty() && lower != "c" && lower != "posix" {
                        return Self::from_locale_str(&lower);
                    }
                }
            }

            #[cfg(target_os = "macos")]
            if let Ok(out) = std::process::Command::new("defaults")
                .args(["read", "-g", "AppleLocale"])
                .output()
            {
                let locale = String::from_utf8_lossy(&out.stdout);
                return Self::from_locale_str(&locale);
            }

            Lang::En
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Lang::En => "EN",
            Lang::Ru => "RU",
            Lang::Zh => "ZH",
            Lang::Ja => "JA",
            Lang::Ko => "KO",
            Lang::Es => "ES",
            Lang::De => "DE",
        }
    }

    pub fn native_name(&self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Ru => "Русский",
            Lang::Zh => "中文",
            Lang::Ja => "日本語",
            Lang::Ko => "한국어",
            Lang::Es => "Español",
            Lang::De => "Deutsch",
        }
    }

    pub fn from_code(s: &str) -> Self {
        match s.trim().to_uppercase().as_str() {
            "RU" => Lang::Ru,
            "ZH" => Lang::Zh,
            "JA" => Lang::Ja,
            "KO" => Lang::Ko,
            "ES" => Lang::Es,
            "DE" => Lang::De,
            _ => Lang::En,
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
    pub autostart_label: &'static str,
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
    pub scheduled_shutdown: &'static str,
    pub mode_shutdown: &'static str,
    pub tray_shutdown_in: &'static str,
    pub triggers_at: &'static str,
    pub update_available: &'static str,
    pub update_btn: &'static str,
    pub updating_btn: &'static str,
    pub after_video_btn: &'static str,
    pub waiting_video_end: &'static str,
    pub waiting_video_hint: &'static str,
    pub pause_media_label: &'static str,
}

pub fn tr(lang: Lang) -> Texts {
    match lang {
        Lang::En => Texts {
            app_title: "Sleep Timer",
            scheduled_hibernate: "HIBERNATION Scheduled",
            scheduled_suspend: "SLEEP Scheduled",
            triggers_at: "Triggers at",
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
            autostart_label: "Launch background daemon at OS startup",
            reset_close_btn: "Reset \"Remember choice\" on close",
            quit_daemon_btn: "Stop background daemon and quit",
            daemon_err: "Daemon error",
            close_dialog_title: "Close Application",
            close_dialog_question: "What should happen when closing the window?",
            close_dialog_desc:
                "Minimizing to tray closes the window while the timer and tray icon stay active.",
            remember_choice: "Remember my choice",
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
            scheduled_shutdown: "SHUTDOWN Scheduled",
            mode_shutdown: "🔴 Shutdown",
            tray_shutdown_in: "Shutdown in",
            update_available: "Update available:",
            update_btn: "Update & Restart",
            updating_btn: "Updating...",
            after_video_btn: "After video ends",
            waiting_video_end: "Waiting for video to finish...",
            waiting_video_hint: "Will pause autoplay & put PC to sleep",
            pause_media_label: "Pause media before sleep",
        },
        Lang::Ru => Texts {
            app_title: "Таймер Сна",
            scheduled_hibernate: "Запланирована ГИБЕРНАЦИЯ",
            scheduled_suspend: "Запланирован СОН",
            triggers_at: "Сработает в",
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
            autostart_label: "Запускать фоновый процесс при старте ОС",
            reset_close_btn: "Сбросить «Запомнить выбор» при закрытии",
            quit_daemon_btn: "Остановить фоновый процесс и выйти",
            daemon_err: "Ошибка демона",
            close_dialog_title: "Закрытие программы",
            close_dialog_question: "Что сделать при закрытии окна?",
            close_dialog_desc:
                "Если свернуть в трей, окно закроется, а таймер и иконка в трее продолжат работать.",
            remember_choice: "Запомнить выбор",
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
            scheduled_shutdown: "Запланировано ВЫКЛЮЧЕНИЕ",
            mode_shutdown: "🔴 Выключение",
            tray_shutdown_in: "Выключение через",
            update_available: "Доступно обновление:",
            update_btn: "Обновить и перезапустить",
            updating_btn: "Обновление...",
            after_video_btn: "После окончания видео",
            waiting_video_end: "Ожидание конца видео...",
            waiting_video_hint: "Поставит автоплей на паузу и усыпит ПК",
            pause_media_label: "Ставить видео на паузу перед сном",
        },
        Lang::Zh => Texts {
            app_title: "睡眠定时器",
            scheduled_hibernate: "已计划休眠 (Hibernate)",
            scheduled_suspend: "已计划睡眠 (Sleep)",
            triggers_at: "预计触发时间",
            timer_inactive: "定时器未激活",
            timer_bg_hint: "关闭窗口不会停止后台定时器",
            power_mode: "电源模式：",
            mode_sleep: "🌙 睡眠",
            mode_hibernate: "❄ 休眠",
            quick_start: "快速启动：",
            min_short: "分钟",
            custom_time: "自定义时间（分钟）：",
            start_btn: "启动",
            cancel_btn: "取消定时器",
            autostart_label: "开机自动启动后台服务",
            reset_close_btn: "重置关闭窗口时的“记住选择”",
            quit_daemon_btn: "停止后台进程并退出",
            daemon_err: "后台服务错误",
            close_dialog_title: "关闭程序",
            close_dialog_question: "关闭窗口时执行什么操作？",
            close_dialog_desc: "最小化到托盘将关闭窗口，但定时器和托盘图标仍会在后台运行。",
            remember_choice: "记住我的选择",
            to_tray_btn: "最小化到托盘",
            quit_full_btn: "完全退出",
            cancel_dialog_btn: "取消",
            tray_open: "打开 Sleep Timer",
            tray_cancel: "取消定时器",
            tray_quit: "完全退出",
            tray_ready: "Sleep Timer：就绪",
            tray_idle: "Sleep Timer：未激活",
            tray_sleep_in: "睡眠倒计时",
            tray_hib_in: "休眠倒计时",
            scheduled_shutdown: "计划关机",
            mode_shutdown: "🔴 关机",
            tray_shutdown_in: "关机倒计时",
            update_available: "发现新版本：",
            update_btn: "更新并重启",
            updating_btn: "正在更新...",
            after_video_btn: "视频播放结束后",
            waiting_video_end: "等待视频播放结束...",
            waiting_video_hint: "将暂停下一集并休眠",
            pause_media_label: "休眠前暂停媒体播放",
        },
        Lang::Ja => Texts {
            app_title: "スリープタイマー",
            scheduled_hibernate: "休止状態 (Hibernate) を予約中",
            scheduled_suspend: "スリープ (Sleep) を予約中",
            triggers_at: "実行予定時刻",
            timer_inactive: "タイマーは停止中です",
            timer_bg_hint: "ウィンドウを閉じてもバックグラウンドで動作します",
            power_mode: "電源モード：",
            mode_sleep: "🌙 スリープ",
            mode_hibernate: "❄ 休止状態",
            quick_start: "クイック開始：",
            min_short: "分",
            custom_time: "カスタム時間（分）：",
            start_btn: "開始",
            cancel_btn: "タイマーをキャンセル",
            autostart_label: "OS起動時にバックグラウンドサービスを開始",
            reset_close_btn: "終了時の「選択を記憶」をリセット",
            quit_daemon_btn: "バックグラウンドを停止して終了",
            daemon_err: "デーモンエラー",
            close_dialog_title: "アプリを閉じる",
            close_dialog_question: "ウィンドウを閉じたときの動作は？",
            close_dialog_desc: "トレイに最小化すると、ウィンドウを閉じた後もタイマーは継続します。",
            remember_choice: "選択を記憶する",
            to_tray_btn: "トレイに最小化",
            quit_full_btn: "完全に終了",
            cancel_dialog_btn: "キャンセル",
            tray_open: "Sleep Timer を開く",
            tray_cancel: "タイマーをキャンセル",
            tray_quit: "完全に終了",
            tray_ready: "Sleep Timer: 待機中",
            tray_idle: "Sleep Timer: 停止中",
            tray_sleep_in: "スリープまで",
            tray_hib_in: "休止状態まで",
            scheduled_shutdown: "计划关机",
            mode_shutdown: "🔴 シャットダウン",
            tray_shutdown_in: "シャットダウンまで",
            update_available: "アップデート利用可能:",
            update_btn: "更新して再起動",
            updating_btn: "更新中...",
            after_video_btn: "视频播放结束后",
            waiting_video_end: "等待视频播放结束...",
            waiting_video_hint: "将暂停下一集并休眠",
            pause_media_label: "休眠前暂停媒体播放",
        },
        Lang::Ko => Texts {
            app_title: "취침 타이머",
            scheduled_hibernate: "최대 절전 모드 예약됨",
            scheduled_suspend: "절전 모드 예약됨",
            triggers_at: "실행 예정 시간",
            timer_inactive: "타이머가 비활성화됨",
            timer_bg_hint: "창을 닫아도 백그라운드 타이머는 계속 실행됩니다",
            power_mode: "전원 모드:",
            mode_sleep: "🌙 절전",
            mode_hibernate: "❄ 최대 절전",
            quick_start: "빠른 시작:",
            min_short: "분",
            custom_time: "사용자 지정 시간 (분):",
            start_btn: "시작",
            cancel_btn: "타이머 취소",
            autostart_label: "OS 시작 시 백그라운드 데몬 자동 실행",
            reset_close_btn: "창 닫기 시 '선택 기억' 초기화",
            quit_daemon_btn: "백그라운드 프로세스 중지 및 종료",
            daemon_err: "데몬 오류",
            close_dialog_title: "프로그램 닫기",
            close_dialog_question: "창을 닫을 때 어떻게 할까요?",
            close_dialog_desc:
                "트레이로 최소화하면 창은 닫히지만 타이머와 트레이 아이콘은 유지됩니다.",
            remember_choice: "내 선택 기억하기",
            to_tray_btn: "트레이로 최소화",
            quit_full_btn: "완전히 종료",
            cancel_dialog_btn: "취소",
            tray_open: "Sleep Timer 열기",
            tray_cancel: "타이머 취소",
            tray_quit: "완전히 종료",
            tray_ready: "Sleep Timer: 준비됨",
            tray_idle: "Sleep Timer: 비활성",
            tray_sleep_in: "절전까지",
            tray_hib_in: "최대 절전까지",
            scheduled_shutdown: "计划关机",
            mode_shutdown: "🔴 종료",
            tray_shutdown_in: "シャットダウンまで",
            update_available: "업데이트 가능:",
            update_btn: "업데이트 및 재시작",
            updating_btn: "업데이트 중...",
            after_video_btn: "영상 재생 종료 후",
            waiting_video_end: "영상 종료 대기 중...",
            waiting_video_hint: "다음 회차를 일시정지하고 절전합니다",
            pause_media_label: "절전 전 미디어 일시정지",
        },
        Lang::Es => Texts {
            app_title: "Temporizador de apagado",
            scheduled_hibernate: "HIBERNACIÓN Programada",
            scheduled_suspend: "SUSPENSIÓN Programada",
            triggers_at: "Se activará a las",
            timer_inactive: "Temporizador inactivo",
            timer_bg_hint: "Cerrar la ventana mantiene el temporizador activo en segundo plano",
            power_mode: "Modo de energía:",
            mode_sleep: "🌙 Suspender",
            mode_hibernate: "❄ Hibernar",
            quick_start: "Inicio rápido:",
            min_short: "min",
            custom_time: "Tiempo personalizado (minutos):",
            start_btn: "Iniciar",
            cancel_btn: "Cancelar temporizador",
            autostart_label: "Iniciar demonio en segundo plano al arrancar el SO",
            reset_close_btn: "Restablecer \"Recordar elección\" al cerrar",
            quit_daemon_btn: "Detener proceso en segundo plano y salir",
            daemon_err: "Error del demonio",
            close_dialog_title: "Cerrar aplicación",
            close_dialog_question: "¿Qué hacer al cerrar la ventana?",
            close_dialog_desc:
                "Minimizar a la bandeja cierra la ventana pero mantiene activo el temporizador.",
            remember_choice: "Recordar mi elección",
            to_tray_btn: "Minimizar a la bandeja",
            quit_full_btn: "Salir por completo",
            cancel_dialog_btn: "Cancelar",
            tray_open: "Abrir Sleep Timer",
            tray_cancel: "Cancelar temporizador",
            tray_quit: "Salir por completo",
            tray_ready: "Sleep Timer: listo",
            tray_idle: "Sleep Timer: inactivo",
            tray_sleep_in: "Suspensión en",
            tray_hib_in: "Hibernación en",
            scheduled_shutdown: "APAGADO Programado",
            mode_shutdown: "🔴 Apagar",
            tray_shutdown_in: "Apagado en",
            update_available: "Actualización disponible:",
            update_btn: "Actualizar y reiniciar",
            updating_btn: "Actualizando...",
            after_video_btn: "영상 재생 종료 후",
            waiting_video_end: "영상 종료 대기 중...",
            waiting_video_hint: "다음 회차를 일시정지하고 절전합니다",
            pause_media_label: "절전 전 미디어 일시정지",
        },
        Lang::De => Texts {
            app_title: "Sleep-Timer",
            scheduled_hibernate: "RUHEZUSTAND geplant",
            scheduled_suspend: "ENERGIESPARMODUS geplant",
            triggers_at: "Auslösung um",
            timer_inactive: "Timer ist inaktiv",
            timer_bg_hint: "Das Schließen des Fensters stoppt den Hintergrund-Timer nicht",
            power_mode: "Energiemodus:",
            mode_sleep: "🌙 Energie sparen",
            mode_hibernate: "❄ Ruhezustand",
            quick_start: "Schnellstart:",
            min_short: "Min.",
            custom_time: "Eigene Zeit (Minuten):",
            start_btn: "Starten",
            cancel_btn: "Timer abbrechen",
            autostart_label: "Hintergrunddienst beim Systemstart ausführen",
            reset_close_btn: "„Auswahl merken“ beim Schließen zurücksetzen",
            quit_daemon_btn: "Hintergrundprozess stoppen und beenden",
            daemon_err: "Daemon-Fehler",
            close_dialog_title: "Anwendung schließen",
            close_dialog_question: "Was soll beim Schließen des Fensters passieren?",
            close_dialog_desc: "Beim Minimieren in den Tray läuft der Timer im Hintergrund weiter.",
            remember_choice: "Auswahl merken",
            to_tray_btn: "In Tray minimieren",
            quit_full_btn: "Vollständig beenden",
            cancel_dialog_btn: "Abbrechen",
            tray_open: "Sleep Timer öffnen",
            tray_cancel: "Timer abbrechen",
            tray_quit: "Vollständig beenden",
            tray_ready: "Sleep Timer: bereit",
            tray_idle: "Sleep Timer: inaktiv",
            tray_sleep_in: "Energiesparen in",
            tray_hib_in: "Ruhezustand in",
            scheduled_shutdown: "HERUNTERFAHREN geplant",
            mode_shutdown: "🔴 Herunterfahren",
            tray_shutdown_in: "Herunterfahren in",
            update_available: "Update verfügbar:",
            update_btn: "Aktualisieren & Neustart",
            updating_btn: "Wird aktualisiert...",
            after_video_btn: "Nach Videoende",
            waiting_video_end: "Warte auf Videoende...",
            waiting_video_hint: "Pausiert nächste Folge & aktiviert Ruhemodus",
            pause_media_label: "Medien vor Ruhemodus pausieren",
        },
    }
}

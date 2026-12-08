use crate::power::{OsPowerManager, PowerManager, SleepMode};
use interprocess::local_socket::{
    prelude::*, GenericFilePath, GenericNamespaced, ListenerOptions, Stream,
};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct DaemonStatus {
    pub active: bool,
    pub mode: Option<SleepMode>,
    pub remaining_secs: u64,
    pub total_secs: u64,
    pub last_error: Option<String>,
}

struct TimerTask {
    start_time: Instant,
    target_time: Instant,
    mode: SleepMode,
}

fn socket_name() -> interprocess::local_socket::Name<'static> {
    if GenericNamespaced::is_supported() {
        "sleep_util_ipc.sock"
            .to_ns_name::<GenericNamespaced>()
            .unwrap()
    } else {
        "/tmp/sleep_util_ipc.sock"
            .to_fs_name::<GenericFilePath>()
            .unwrap()
    }
}

/// Отправка текстовой команды демону и получение ответа
pub fn send_command(cmd: &str) -> Result<String, String> {
    let name = socket_name();
    let conn = Stream::connect(name).map_err(|e| format!("Нет связи с демоном: {e}"))?;
    let mut reader = BufReader::new(conn);

    reader
        .get_mut()
        .write_all(format!("{}\n", cmd).as_bytes())
        .map_err(|e| format!("Ошибка записи в сокет: {e}"))?;

    let mut response = String::new();
    reader
        .read_line(&mut response)
        .map_err(|e| format!("Ошибка чтения из сокета: {e}"))?;

    Ok(response.trim().to_string())
}

/// Гарантирует, что фоновый демон запущен (если нет — запускает отвязанный процесс)
pub fn ensure_daemon_running() {
    if send_command("PING").is_ok() {
        return;
    }

    #[cfg(unix)]
    let _ = std::fs::remove_file("/tmp/sleep_util_ipc.sock");

    let exe = std::env::current_exe().expect("Не удалось определить путь к бинарнику");
    let mut cmd = Command::new(exe);
    cmd.arg("--daemon")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x00000008;
        cmd.creation_flags(DETACHED_PROCESS);
    }

    let _ = cmd.spawn();

    for _ in 0..20 {
        thread::sleep(Duration::from_millis(50));
        if send_command("PING").is_ok() {
            break;
        }
    }
}

/// Запрос распарсенного статуса у демона
pub fn get_status() -> Result<DaemonStatus, String> {
    let resp = send_command("STATUS")?;
    let parts: Vec<&str> = resp.split('|').collect();

    match parts.as_slice() {
        ["IDLE", err] => Ok(DaemonStatus {
            active: false,
            mode: None,
            remaining_secs: 0,
            total_secs: 0,
            last_error: if err.is_empty() {
                None
            } else {
                Some(err.to_string())
            },
        }),
        ["ACTIVE", mode_str, rem_str, total_str] => {
            let mode = match *mode_str {
                "HIBERNATE" => Some(SleepMode::Hibernate),
                _ => Some(SleepMode::Suspend),
            };
            Ok(DaemonStatus {
                active: true,
                mode,
                remaining_secs: rem_str.parse().unwrap_or(0),
                total_secs: total_str.parse().unwrap_or(1),
                last_error: None,
            })
        }
        _ => Err(format!("Неизвестный ответ демона: {resp}")),
    }
}

/// Точка входа фонового демона (--daemon)
pub fn run_daemon() {
    #[cfg(unix)]
    let _ = std::fs::remove_file("/tmp/sleep_util_ipc.sock");

    crate::power::init_platform_gui();

    let active_task: Arc<Mutex<Option<TimerTask>>> = Arc::new(Mutex::new(None));
    let last_error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let close_pref: Arc<Mutex<String>> = Arc::new(Mutex::new("ASK".to_string()));

    // Создаём меню и иконку трея (остаются строго в главном потоке)
    let tray_menu = tray_icon::menu::Menu::new();
    let item_open = tray_icon::menu::MenuItem::new("Открыть Sleep Timer", true, None);
    let item_cancel = tray_icon::menu::MenuItem::new("Отменить таймер", true, None);
    let item_quit = tray_icon::menu::MenuItem::new("Полный выход", true, None);

    let open_id = item_open.id().clone();
    let cancel_id = item_cancel.id().clone();
    let quit_id = item_quit.id().clone();

    let _ = tray_menu.append_items(&[&item_open, &item_cancel, &item_quit]);

    let (rgba, w, h) = crate::generate_rgba_icon(32);
    let tray_icon = tray_icon::Icon::from_rgba(rgba, w, h)
        .ok()
        .and_then(|icon| {
            tray_icon::TrayIconBuilder::new()
                .with_menu(Box::new(tray_menu))
                .with_tooltip("Sleep Timer: готов")
                .with_icon(icon)
                .build()
                .ok()
        });

    // Поток мгновенной реакции на клики по меню трея
    let menu_task = Arc::clone(&active_task);
    thread::spawn(move || {
        while let Ok(event) = tray_icon::menu::MenuEvent::receiver().recv() {
            if event.id == open_id {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = Command::new(exe).spawn();
                }
            } else if event.id == cancel_id {
                *menu_task.lock().unwrap() = None;
            } else if event.id == quit_id {
                #[cfg(unix)]
                let _ = std::fs::remove_file("/tmp/sleep_util_ipc.sock");
                std::process::exit(0);
            }
        }
    });

    // Фоновый поток отсчёта времени
    let worker_task = Arc::clone(&active_task);
    let worker_error = Arc::clone(&last_error);
    thread::spawn(move || {
        let power_mgr = OsPowerManager;
        loop {
            thread::sleep(Duration::from_millis(500));

            let mut guard = worker_task.lock().unwrap();
            if let Some(ref task) = *guard {
                if Instant::now() >= task.target_time {
                    let mode = task.mode;
                    *guard = None;
                    drop(guard);

                    if let Err(e) = power_mgr.execute(mode) {
                        if let Ok(mut err_guard) = worker_error.lock() {
                            *err_guard = Some(e);
                        }
                    }
                }
            }
        }
    });

    // Поток IPC-сервера для общения с GUI
    let ipc_task = Arc::clone(&active_task);
    let ipc_error = Arc::clone(&last_error);
    let ipc_close_pref = Arc::clone(&close_pref);
    thread::spawn(move || {
        let listener = ListenerOptions::new()
            .name(socket_name())
            .create_sync()
            .expect("Не удалось создать IPC-сокет демона");

        for conn in listener.incoming().filter_map(Result::ok) {
            let mut reader = BufReader::new(conn);
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }

            let parts: Vec<&str> = line.trim().split_whitespace().collect();
            let response = match parts.as_slice() {
                ["PING"] => "PONG".to_string(),
                ["SET", secs_str, mode_str] => {
                    if let Ok(secs) = secs_str.parse::<u64>() {
                        let mode = if *mode_str == "HIBERNATE" {
                            SleepMode::Hibernate
                        } else {
                            SleepMode::Suspend
                        };
                        *ipc_error.lock().unwrap() = None;
                        let now = Instant::now();
                        *ipc_task.lock().unwrap() = Some(TimerTask {
                            start_time: now,
                            target_time: now + Duration::from_secs(secs),
                            mode,
                        });
                        "OK".to_string()
                    } else {
                        "ERR|BAD_SECONDS".to_string()
                    }
                }
                ["CANCEL"] => {
                    *ipc_task.lock().unwrap() = None;
                    "OK".to_string()
                }
                ["STATUS"] => {
                    let guard = ipc_task.lock().unwrap();
                    if let Some(ref task) = *guard {
                        let now = Instant::now();
                        let rem = task.target_time.saturating_duration_since(now).as_secs();
                        let total = task
                            .target_time
                            .saturating_duration_since(task.start_time)
                            .as_secs();
                        let m = match task.mode {
                            SleepMode::Suspend => "SUSPEND",
                            SleepMode::Hibernate => "HIBERNATE",
                        };
                        format!("ACTIVE|{}|{}|{}", m, rem, total)
                    } else {
                        let err = ipc_error.lock().unwrap().clone().unwrap_or_default();
                        format!("IDLE|{}", err)
                    }
                }
                ["CAPS"] => {
                    if OsPowerManager.is_hibernate_supported() {
                        "HIBERNATE_YES".to_string()
                    } else {
                        "HIBERNATE_NO".to_string()
                    }
                }
                ["SET_CLOSE", val] => {
                    *ipc_close_pref.lock().unwrap() = val.to_string();
                    "OK".to_string()
                }
                ["GET_CLOSE"] => ipc_close_pref.lock().unwrap().clone(),
                ["QUIT"] => {
                    let _ = reader.get_mut().write_all(b"BYE\n");
                    #[cfg(unix)]
                    let _ = std::fs::remove_file("/tmp/sleep_util_ipc.sock");
                    std::process::exit(0);
                }
                _ => "ERR|UNKNOWN_CMD".to_string(),
            };

            let _ = reader
                .get_mut()
                .write_all(format!("{}\n", response).as_bytes());
        }
    });

    // Главный поток демона крутит события GTK и обновляет подсказку трея
    let mut last_tooltip_update = Instant::now();
    loop {
        crate::power::pump_platform_events();

        if last_tooltip_update.elapsed() >= Duration::from_millis(500) {
            if let Some(ref tray) = tray_icon {
                let tooltip = {
                    let guard = active_task.lock().unwrap();
                    if let Some(ref task) = *guard {
                        let rem = task.target_time.saturating_duration_since(Instant::now());
                        let m_name = match task.mode {
                            SleepMode::Hibernate => "Гибернация",
                            SleepMode::Suspend => "Сон",
                        };
                        format!(
                            "Sleep Timer: {} через {:02}:{:02}",
                            m_name,
                            rem.as_secs() / 60,
                            rem.as_secs() % 60
                        )
                    } else {
                        "Sleep Timer: не активен".to_string()
                    }
                };
                let _ = tray.set_tooltip(Some(tooltip));
            }
            last_tooltip_update = Instant::now();
        }

        thread::sleep(Duration::from_millis(50));
    }
}

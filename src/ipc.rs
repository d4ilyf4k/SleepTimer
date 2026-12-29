use crate::config::AppConfig;
use crate::i18n::{tr, Lang};
use crate::power::{OsPowerManager, PowerManager, SleepMode};
use interprocess::local_socket::{
    prelude::*, GenericFilePath, GenericNamespaced, ListenerOptions, Stream,
};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default)]
pub struct DaemonStatus {
    pub active: bool,
    pub mode: Option<SleepMode>,
    pub remaining_secs: u64,
    pub total_secs: u64,
    pub wait_media_end: bool,
    pub last_error: Option<String>,
}

#[derive(Clone)]
struct TimerTask {
    start_time: Instant,
    target_time: Option<Instant>,
    mode: SleepMode,
    wait_media_end: bool,
    media_was_playing: bool,
    media_stopped_since: Option<Instant>,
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

pub fn send_command(cmd: &str) -> Result<String, String> {
    let name = socket_name();
    let conn = Stream::connect(name).map_err(|e| format!("No connection to daemon: {e}"))?;
    let mut reader = BufReader::new(conn);

    reader
        .get_mut()
        .write_all(format!("{}\n", cmd).as_bytes())
        .map_err(|e| format!("Socket write error: {e}"))?;
    let _ = reader.get_mut().flush();

    let mut response = String::new();
    reader
        .read_line(&mut response)
        .map_err(|e| format!("Socket read error: {e}"))?;

    Ok(response.trim().to_string())
}

pub fn ensure_daemon_running() {
    if send_command("PING").is_ok() {
        return;
    }

    #[cfg(unix)]
    let _ = std::fs::remove_file("/tmp/sleep_util_ipc.sock");

    let exe = std::env::current_exe().expect("Failed to determine binary path");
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
        const DETACHED_FLAGS: u32 = 0x00000008 | 0x00000200;
        cmd.creation_flags(DETACHED_FLAGS);
    }

    let _ = cmd.spawn();

    for _ in 0..20 {
        thread::sleep(Duration::from_millis(50));
        if send_command("PING").is_ok() {
            break;
        }
    }
}

pub fn get_status() -> Result<DaemonStatus, String> {
    let resp = send_command("STATUS")?;
    let parts: Vec<&str> = resp.split('|').collect();

    match parts.as_slice() {
        ["IDLE", err] => Ok(DaemonStatus {
            active: false,
            mode: None,
            remaining_secs: 0,
            total_secs: 0,
            wait_media_end: false,
            last_error: if err.is_empty() {
                None
            } else {
                Some(err.to_string())
            },
        }),
        ["ACTIVE", mode_str, rem_str, total_str, wait_str] => {
            let mode = match *mode_str {
                "HIBERNATE" => Some(SleepMode::Hibernate),
                "SHUTDOWN" => Some(SleepMode::Shutdown),
                _ => Some(SleepMode::Suspend),
            };
            Ok(DaemonStatus {
                active: true,
                mode,
                remaining_secs: rem_str.parse().unwrap_or(0),
                total_secs: total_str.parse().unwrap_or(1),
                wait_media_end: *wait_str == "1",
                last_error: None,
            })
        }
        _ => Err(format!("Unknown daemon response: {resp}")),
    }
}

pub fn run_daemon() {
    #[cfg(unix)]
    let _ = std::fs::remove_file("/tmp/sleep_util_ipc.sock");

    crate::power::init_platform_gui();

    let loaded_cfg = AppConfig::load();
    let active_task: Arc<Mutex<Option<TimerTask>>> = Arc::new(Mutex::new(None));
    let last_error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let config_state: Arc<Mutex<AppConfig>> = Arc::new(Mutex::new(loaded_cfg.clone()));
    let should_quit = Arc::new(AtomicBool::new(false));

    let init_t = tr(loaded_cfg.lang);
    let tray_menu = tray_icon::menu::Menu::new();
    let item_open = tray_icon::menu::MenuItem::new(init_t.tray_open, true, None);
    let item_cancel = tray_icon::menu::MenuItem::new(init_t.tray_cancel, true, None);
    let item_quit = tray_icon::menu::MenuItem::new(init_t.tray_quit, true, None);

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
                .with_tooltip(init_t.tray_ready)
                .with_icon(icon)
                .build()
                .ok()
        });

    let menu_task = Arc::clone(&active_task);
    let menu_quit = Arc::clone(&should_quit);
    thread::spawn(move || {
        while let Ok(event) = tray_icon::menu::MenuEvent::receiver().recv() {
            if event.id == open_id {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = Command::new(exe).spawn();
                }
            } else if event.id == cancel_id {
                *menu_task.lock().unwrap() = None;
            } else if event.id == quit_id {
                menu_quit.store(true, Ordering::SeqCst);
                break;
            }
        }
    });

    // Фоновый воркер таймера и отслеживания медиасессий
    let worker_task = Arc::clone(&active_task);
    let worker_error = Arc::clone(&last_error);
    let worker_cfg = Arc::clone(&config_state);
    thread::spawn(move || {
        let power_mgr = OsPowerManager;
        let mut last_media_poll = Instant::now() - Duration::from_secs(5);

        loop {
            thread::sleep(Duration::from_millis(200));

            let mut should_trigger: Option<SleepMode> = None;
            let mut need_pause_autoplay = false;

            {
                let mut guard = worker_task.lock().unwrap();
                if let Some(ref mut task) = *guard {
                    if task.wait_media_end {
                        if last_media_poll.elapsed() >= Duration::from_millis(800) {
                            last_media_poll = Instant::now();
                            let active_media = crate::media::get_active_media();

                            if active_media.is_some() {
                                if task.media_stopped_since.is_some() {
                                    need_pause_autoplay = true;
                                } else {
                                    task.media_was_playing = true;
                                }
                            } else if task.media_was_playing {
                                let stopped_at =
                                    task.media_stopped_since.get_or_insert_with(Instant::now);
                                if stopped_at.elapsed() >= Duration::from_secs(10) {
                                    should_trigger = Some(task.mode);
                                    *guard = None;
                                }
                            }
                        }
                    } else if let Some(target) = task.target_time {
                        if Instant::now() >= target {
                            should_trigger = Some(task.mode);
                            *guard = None;
                        }
                    }
                }
            }

            if need_pause_autoplay {
                crate::media::pause_all_media();
            }

            if let Some(mode) = should_trigger {
                let pause_on_sleep = worker_cfg.lock().unwrap().pause_media;
                if pause_on_sleep {
                    crate::media::pause_all_media();
                    thread::sleep(Duration::from_millis(250));
                }

                if let Err(e) = power_mgr.execute(mode) {
                    if let Ok(mut err_guard) = worker_error.lock() {
                        *err_guard = Some(e);
                    }
                }
            }
        }
    });

    let ipc_task = Arc::clone(&active_task);
    let ipc_error = Arc::clone(&last_error);
    let ipc_cfg = Arc::clone(&config_state);
    let ipc_quit = Arc::clone(&should_quit);
    thread::spawn(move || {
        let listener = ListenerOptions::new()
            .name(socket_name())
            .create_sync()
            .expect("Failed to create daemon IPC socket");

        for conn in listener.incoming().filter_map(Result::ok) {
            let mut reader = BufReader::new(conn);
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }

            let parts: Vec<&str> = line.trim().split_whitespace().collect();
            let response = match parts.as_slice() {
                ["PING"] => "PONG".to_string(),
                ["START_MEDIA_END", mode_str] => {
                    let mode = match *mode_str {
                        "HIBERNATE" => SleepMode::Hibernate,
                        "SHUTDOWN" => SleepMode::Shutdown,
                        _ => SleepMode::Suspend,
                    };
                    *ipc_error.lock().unwrap() = None;
                    let playing_now = crate::media::get_active_media().is_some();
                    *ipc_task.lock().unwrap() = Some(TimerTask {
                        start_time: Instant::now(),
                        target_time: None,
                        mode,
                        wait_media_end: true,
                        media_was_playing: playing_now,
                        media_stopped_since: None,
                    });
                    "OK".to_string()
                }
                ["SET_PAUSE_MEDIA", val] => {
                    let mut cfg = ipc_cfg.lock().unwrap();
                    cfg.pause_media = *val == "1";
                    cfg.save();
                    "OK".to_string()
                }
                ["SET", secs_str, mode_str] => {
                    if let Ok(secs) = secs_str.parse::<u64>() {
                        let mode = match *mode_str {
                            "HIBERNATE" => SleepMode::Hibernate,
                            "SHUTDOWN" => SleepMode::Shutdown,
                            _ => SleepMode::Suspend,
                        };
                        *ipc_error.lock().unwrap() = None;
                        let now = Instant::now();
                        *ipc_task.lock().unwrap() = Some(TimerTask {
                            start_time: now,
                            target_time: Some(now + Duration::from_secs(secs)),
                            mode,
                            wait_media_end: false,
                            media_was_playing: false,
                            media_stopped_since: None,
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
                        let rem = task
                            .target_time
                            .map(|t| t.saturating_duration_since(now).as_secs())
                            .unwrap_or(0);
                        let total = task
                            .target_time
                            .map(|t| t.saturating_duration_since(task.start_time).as_secs())
                            .unwrap_or(0);
                        let m = match task.mode {
                            SleepMode::Suspend => "SUSPEND",
                            SleepMode::Hibernate => "HIBERNATE",
                            SleepMode::Shutdown => "SHUTDOWN",
                        };
                        let wait_flag = if task.wait_media_end { "1" } else { "0" };
                        format!("ACTIVE|{}|{}|{}|{}", m, rem, total, wait_flag)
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
                    let mut cfg = ipc_cfg.lock().unwrap();
                    cfg.close_behavior = val.to_string();
                    cfg.save();
                    "OK".to_string()
                }
                ["GET_CLOSE"] => ipc_cfg.lock().unwrap().close_behavior.clone(),
                ["SET_LANG", code] => {
                    let mut cfg = ipc_cfg.lock().unwrap();
                    cfg.lang = Lang::from_code(code);
                    cfg.save();
                    "OK".to_string()
                }
                ["GET_LANG"] => ipc_cfg.lock().unwrap().lang.code().to_string(),
                ["SET_CUSTOM", mins_str] => {
                    if let Ok(mins) = mins_str.parse::<u32>() {
                        let mut cfg = ipc_cfg.lock().unwrap();
                        cfg.custom_minutes = mins.clamp(1, 240);
                        cfg.save();
                    }
                    "OK".to_string()
                }
                ["GET_CUSTOM"] => ipc_cfg.lock().unwrap().custom_minutes.to_string(),
                ["QUIT"] => {
                    ipc_quit.store(true, Ordering::SeqCst);
                    "BYE".to_string()
                }
                _ => "ERR|UNKNOWN_CMD".to_string(),
            };

            let _ = reader
                .get_mut()
                .write_all(format!("{}\n", response).as_bytes());
            let _ = reader.get_mut().flush();
        }
    });

    let mut last_tooltip_update = Instant::now();
    let mut applied_lang = config_state.lock().unwrap().lang;

    loop {
        crate::power::pump_platform_events();

        if should_quit.load(Ordering::SeqCst) {
            drop(tray_icon);
            #[cfg(unix)]
            let _ = std::fs::remove_file("/tmp/sleep_util_ipc.sock");
            std::process::exit(0);
        }

        if last_tooltip_update.elapsed() >= Duration::from_millis(250) {
            let lang = config_state.lock().unwrap().lang;
            let t = tr(lang);

            if lang != applied_lang {
                item_open.set_text(t.tray_open);
                item_cancel.set_text(t.tray_cancel);
                item_quit.set_text(t.tray_quit);
                applied_lang = lang;
            }

            if let Some(ref tray) = tray_icon {
                let tooltip = {
                    let guard = active_task.lock().unwrap();
                    if let Some(ref task) = *guard {
                        if task.wait_media_end {
                            format!("Sleep Timer: {}", t.waiting_video_end)
                        } else if let Some(target) = task.target_time {
                            let rem = target.saturating_duration_since(Instant::now());
                            let m_name = match task.mode {
                                SleepMode::Hibernate => t.tray_hib_in,
                                SleepMode::Shutdown => t.tray_shutdown_in,
                                SleepMode::Suspend => t.tray_sleep_in,
                            };
                            format!(
                                "Sleep Timer: {} {:02}:{:02}",
                                m_name,
                                rem.as_secs() / 60,
                                rem.as_secs() % 60
                            )
                        } else {
                            t.tray_idle.to_string()
                        }
                    } else {
                        t.tray_idle.to_string()
                    }
                };
                let _ = tray.set_tooltip(Some(tooltip));
            }
            last_tooltip_update = Instant::now();
        }

        thread::sleep(Duration::from_millis(40));
    }
}
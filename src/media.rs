#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaInfo {
    pub is_playing: bool,
    pub title: String,
}

/// Возвращает статус и название текущего воспроизводимого видео/трека в системе
pub fn get_active_media() -> Option<MediaInfo> {
    #[cfg(target_os = "linux")]
    {
        linux_mpris::get_active_media()
    }

    #[cfg(target_os = "windows")]
    {
        windows_smtc::get_active_media()
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        None
    }
}

/// Ставит на паузу все активно играющие плееры и вкладки браузера
pub fn pause_all_media() {
    #[cfg(target_os = "linux")]
    {
        linux_mpris::pause_all();
    }

    #[cfg(target_os = "windows")]
    {
        windows_smtc::pause_all();
    }

    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("osascript")
            .args(["-e", "tell application \"System Events\" to key code 16 using {command down}"])
            .status();
    }
}

#[cfg(target_os = "linux")]
mod linux_mpris {
    use super::MediaInfo;
    use std::collections::HashMap;
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::OwnedValue;

    pub fn get_active_media() -> Option<MediaInfo> {
        let conn = Connection::session().ok()?;
        let dbus_proxy = Proxy::new(
            &conn,
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
        )
        .ok()?;

        let names: Vec<String> = dbus_proxy.call("ListNames", &()).ok()?;
        for name in names {
            if !name.starts_with("org.mpris.MediaPlayer2.") {
                continue;
            }
            let Ok(player) = Proxy::new(
                &conn,
                name.as_str(),
                "/org/mpris/MediaPlayer2",
                "org.mpris.MediaPlayer2.Player",
            ) else {
                continue;
            };

            let status: String = player.get_property("PlaybackStatus").unwrap_or_default();
            if status == "Playing" {
                let title = player
                    .get_property::<HashMap<String, OwnedValue>>("Metadata")
                    .ok()
                    .and_then(|meta| {
                        meta.get("xesam:title")
                            .and_then(|v| String::try_from(v.clone()).ok())
                    })
                    .unwrap_or_default();

                return Some(MediaInfo {
                    is_playing: true,
                    title,
                });
            }
        }
        None
    }

    pub fn pause_all() {
        let Ok(conn) = Connection::session() else {
            return;
        };
        let Ok(dbus_proxy) = Proxy::new(
            &conn,
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
        ) else {
            return;
        };

        let Ok(names) = dbus_proxy.call::<_, _, Vec<String>>("ListNames", &()) else {
            return;
        };

        for name in names {
            if !name.starts_with("org.mpris.MediaPlayer2.") {
                continue;
            }
            if let Ok(player) = Proxy::new(
                &conn,
                name.as_str(),
                "/org/mpris/MediaPlayer2",
                "org.mpris.MediaPlayer2.Player",
            ) {
                let status: String = player.get_property("PlaybackStatus").unwrap_or_default();
                if status == "Playing" {
                    let _: Result<(), _> = player.call("Pause", &());
                }
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod windows_smtc {
    use super::MediaInfo;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        keybd_event, KEYEVENTF_KEYUP, VK_MEDIA_PLAY_PAUSE,
    };

    pub fn get_active_media() -> Option<MediaInfo> {
        let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .ok()?
            .get()
            .ok()?;
        let session = mgr.GetCurrentSession().ok()?;
        let info = session.GetPlaybackInfo().ok()?;
        let status = info.PlaybackStatus().ok()?;

        if status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing {
            let title = session
                .TryGetMediaPropertiesAsync()
                .ok()
                .and_then(|op| op.get().ok())
                .and_then(|props| props.Title().ok())
                .map(|h| h.to_string())
                .unwrap_or_default();

            return Some(MediaInfo {
                is_playing: true,
                title,
            });
        }
        None
    }

    pub fn pause_all() {
        let mut paused_via_smtc = false;
        if let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() {
            if let Ok(mgr) = op.get() {
                if let Ok(sessions) = mgr.GetSessions() {
                    for session in sessions {
                        if let Ok(info) = session.GetPlaybackInfo() {
                            if info.PlaybackStatus().ok()
                                == Some(
                                    GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing,
                                )
                            {
                                if let Ok(pause_op) = session.TryPauseAsync() {
                                    let _ = pause_op.get();
                                    paused_via_smtc = true;
                                }
                            }
                        }
                    }
                }
            }
        }

        // Резервный вариант через системную медиа-клавишу Play/Pause
        if !paused_via_smtc && get_active_media().is_some() {
            unsafe {
                keybd_event(VK_MEDIA_PLAY_PAUSE.0 as u8, 0, Default::default(), 0);
                keybd_event(VK_MEDIA_PLAY_PAUSE.0 as u8, 0, KEYEVENTF_KEYUP, 0);
            }
        }
    }
}

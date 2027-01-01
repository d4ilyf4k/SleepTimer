use std::env;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const REPO_API_LATEST: &str = "https://api.github.com/repos/d4ilyf4k/SleepTimer/releases/latest";
const REPO_RELEASES_DL: &str = "https://github.com/d4ilyf4k/SleepTimer/releases/download";

/// Удаляет временные .old файлы, оставшиеся после обновления на Windows, и временный файл в TEMP
pub fn cleanup_old_binary() {
    let temp_candidate = env::temp_dir().join("SleepTimer_update.exe");
    let _ = fs::remove_file(temp_candidate);

    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let dir_clone = dir.to_path_buf();
            std::thread::spawn(move || {
                for _ in 0..10 {
                    if let Ok(entries) = fs::read_dir(&dir_clone) {
                        for entry in entries.flatten() {
                            let path = entry.path();
                            if path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .map(|n| n.starts_with("SleepTimer") && n.ends_with(".old"))
                                .unwrap_or(false)
                            {
                                let _ = fs::remove_file(path);
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(350));
                }
            });
        }
    }
}

fn parse_semver(tag: &str) -> Option<(u32, u32, u32)> {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let mut parts = clean.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts
        .next()
        .and_then(|p| p.split('-').next())
        .unwrap_or("0")
        .parse()
        .ok()?;
    Some((major, minor, patch))
}

fn extract_tag_name(json: &str) -> Option<String> {
    let key = "\"tag_name\"";
    let idx = json.find(key)?;
    let rest = &json[idx + key.len()..];
    let colon = rest.find(':')?;
    let after_colon = rest[colon + 1..].trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let val_start = &after_colon[1..];
    let end_quote = val_start.find('"')?;
    Some(val_start[..end_quote].to_string())
}

/// Возвращает Some("v1.5.2"), если на GitHub доступна более новая версия
pub fn check_latest_version() -> Option<String> {
    let resp = ureq::get(REPO_API_LATEST)
        .set("User-Agent", "SleepTimer-Updater")
        .set("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(6))
        .call()
        .ok()?;

    let body = resp.into_string().ok()?;
    let latest_tag = extract_tag_name(&body)?;

    let current = parse_semver(env!("CARGO_PKG_VERSION"))?;
    let remote = parse_semver(&latest_tag)?;

    if remote > current {
        Some(latest_tag)
    } else {
        None
    }
}

fn platform_asset_name() -> Result<&'static str, String> {
    if cfg!(target_os = "windows") && cfg!(target_arch = "x86_64") {
        Ok("SleepTimer-Windows-x64.zip")
    } else if cfg!(target_os = "linux") && cfg!(target_arch = "x86_64") {
        Ok("SleepTimer-Linux-x64.tar.gz")
    } else if cfg!(target_os = "macos") && cfg!(target_arch = "aarch64") {
        Ok("SleepTimer-macOS-AppleSilicon.zip")
    } else if cfg!(target_os = "macos") && cfg!(target_arch = "x86_64") {
        Ok("SleepTimer-macOS-Intel.zip")
    } else {
        Err("Auto-update is not supported for this OS/architecture".to_string())
    }
}

fn extract_binary_from_archive(
    asset_name: &str,
    bytes: &[u8],
    dest_file: &Path,
) -> Result<(), String> {
    if asset_name.ends_with(".zip") {
        let reader = Cursor::new(bytes);
        let mut archive =
            zip::ZipArchive::new(reader).map_err(|e| format!("Failed to open zip archive: {e}"))?;

        for i in 0..archive.len() {
            let mut file = archive
                .by_index(i)
                .map_err(|e| format!("Zip entry error: {e}"))?;
            let name = file.name().replace('\\', "/");

            if name.ends_with("SleepTimer.exe") || name.ends_with("/Contents/MacOS/SleepTimer") {
                let mut out = fs::File::create(dest_file)
                    .map_err(|e| format!("Failed to create temp binary: {e}"))?;
                std::io::copy(&mut file, &mut out)
                    .map_err(|e| format!("Failed to extract binary: {e}"))?;
                return Ok(());
            }
        }
        Err("Executable not found inside zip archive".to_string())
    } else if asset_name.ends_with(".tar.gz") {
        let gz = flate2::read::GzDecoder::new(Cursor::new(bytes));
        let mut archive = tar::Archive::new(gz);

        for entry in archive
            .entries()
            .map_err(|e| format!("Failed to read tar.gz: {e}"))?
        {
            let mut entry = entry.map_err(|e| format!("Tar entry error: {e}"))?;
            let path = entry
                .path()
                .map_err(|e| format!("Tar path error: {e}"))?
                .to_string_lossy()
                .to_string();

            if path.ends_with("SleepTimer") && !entry.header().entry_type().is_dir() {
                let mut out = fs::File::create(dest_file)
                    .map_err(|e| format!("Failed to create temp binary: {e}"))?;
                std::io::copy(&mut entry, &mut out)
                    .map_err(|e| format!("Failed to extract binary: {e}"))?;
                return Ok(());
            }
        }
        Err("Executable not found inside tar.gz archive".to_string())
    } else {
        Err("Unsupported archive format".to_string())
    }
}

pub fn download_and_install(tag: &str) -> Result<(), String> {
    let res = download_and_install_inner(tag);
    if let Err(ref err) = res {
        if let Ok(exe) = env::current_exe() {
            if let Some(dir) = exe.parent() {
                let _ = fs::write(dir.join("update_error.log"), err);
            }
        }
    }
    res
}

fn download_and_install_inner(tag: &str) -> Result<(), String> {
    let asset = platform_asset_name()?;
    let url = format!("{}/{}/{}", REPO_RELEASES_DL, tag, asset);

    let resp = ureq::get(&url)
        .set("User-Agent", "SleepTimer-Updater")
        .timeout(Duration::from_secs(45))
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;

    let mut archive_bytes = Vec::new();
    resp.into_reader()
        .read_to_end(&mut archive_bytes)
        .map_err(|e| format!("Failed to read response stream: {e}"))?;

    let current_exe = env::current_exe().map_err(|e| format!("Cannot locate current exe: {e}"))?;
    let parent_dir = current_exe
        .parent()
        .ok_or_else(|| "Cannot determine binary directory".to_string())?;

    // Распаковываем в системный TEMP, чтобы не оставлять хвостов .new в рабочей папке
    let temp_dir = env::temp_dir();
    let staged_exe = temp_dir.join(if cfg!(windows) {
        format!("SleepTimer_update_{}.exe", std::process::id())
    } else {
        format!("SleepTimer_update_{}", std::process::id())
    });

    let _ = fs::remove_file(&staged_exe);
    extract_binary_from_archive(asset, &archive_bytes, &staged_exe)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::process::CommandExt;

        let mut perms = fs::metadata(&staged_exe)
            .map_err(|e| e.to_string())?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&staged_exe, perms).map_err(|e| e.to_string())?;

        let _ = crate::ipc::send_command("QUIT");
        std::thread::sleep(Duration::from_millis(250));

        // На случай если /tmp и папка бинарника на разных разделах диска:
        // пробуем rename, при EXDEV делаем copy + remove
        if fs::rename(&staged_exe, &current_exe).is_err() {
            fs::copy(&staged_exe, &current_exe)
                .map_err(|e| format!("Failed to copy binary from temp: {e}"))?;
            let _ = fs::remove_file(&staged_exe);
        }

        let _ = fs::remove_file(parent_dir.join("update_error.log"));

        let mut cmd = Command::new(&current_exe);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }

        cmd.spawn()
            .map_err(|e| format!("Failed to restart updated app: {e}"))?;

        std::process::exit(0);
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x00000200;

        // 1. Останавливаем фоновый демон заранее, чтобы он отпустил текущий .exe
        let _ = crate::ipc::send_command("QUIT");
        std::thread::sleep(Duration::from_millis(250));

        // 2. Уникальное имя .old с PID, чтобы не конфликтовать с недавними копиями
        let old_exe = parent_dir.join(format!("SleepTimer_{}.exe.old", std::process::id()));
        let _ = fs::remove_file(&old_exe);

        // 3. Переименовываем запущенный текущий exe -> .old
        fs::rename(&current_exe, &old_exe).map_err(|e| {
            let _ = fs::remove_file(&staged_exe);
            format!("Rename current exe failed: {e}")
        })?;

        // 4. Копируем новый бинарник из TEMP на место SleepTimer.exe с retry (на случай проверки Defender)
        let mut copy_ok = false;
        let mut last_err = String::new();
        for _ in 0..10 {
            match fs::copy(&staged_exe, &current_exe) {
                Ok(_) => {
                    copy_ok = true;
                    break;
                }
                Err(e) => {
                    last_err = e.to_string();
                    std::thread::sleep(Duration::from_millis(120));
                }
            }
        }

        let _ = fs::remove_file(&staged_exe);

        if !copy_ok {
            // Откатываем старый бинарник на место, чтобы пользователь не остался без программы
            let _ = fs::rename(&old_exe, &current_exe);
            return Err(format!("Copy updated exe failed: {last_err}"));
        }

        // 5. Запускаем обновлённую версию и завершаем старый процесс
        match Command::new(&current_exe)
            .arg("--updated")
            .creation_flags(CREATE_NEW_PROCESS_GROUP)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(_) => {
                let _ = fs::remove_file(parent_dir.join("update_error.log"));
                std::process::exit(0);
            }
            Err(e) => {
                let _ = fs::rename(&old_exe, &current_exe);
                Err(format!("Spawn updated exe failed: {e}"))
            }
        }
    }
}

use crate::ipc;
use std::env;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

const REPO_API_LATEST: &str = "https://api.github.com/repos/d4ilyf4k/SleepTimer/releases/latest";
const REPO_RELEASES_DL: &str = "https://github.com/d4ilyf4k/SleepTimer/releases/download";

/// Удаляет временный .old файл, оставшийся после предыдущего обновления на Windows
pub fn cleanup_old_binary() {
    if let Ok(exe) = env::current_exe() {
        let mut old_path = exe.as_os_str().to_os_string();
        old_path.push(".old");
        let old = PathBuf::from(old_path);
        if old.exists() {
            let _ = fs::remove_file(old);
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

/// Возвращает Some("v1.5.0"), если на GitHub доступна более новая версия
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

            // Ищем SleepTimer.exe (Windows) или SleepTimer.app/Contents/MacOS/SleepTimer (macOS)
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

/// Скачивает релиз `tag`, останавливает демон, заменяет бинарник и перезапускает программу
pub fn download_and_install(tag: &str) -> Result<(), String> {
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

    let staged_exe = parent_dir.join(if cfg!(windows) {
        "SleepTimer.exe.new"
    } else {
        "SleepTimer.new"
    });

    extract_binary_from_archive(asset, &archive_bytes, &staged_exe)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&staged_exe)
            .map_err(|e| e.to_string())?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&staged_exe, perms).map_err(|e| e.to_string())?;
    }

    // Останавливаем старый фоновый демон, чтобы он освободил сокет и трей
    let _ = ipc::send_command("QUIT");
    thread::sleep(Duration::from_millis(500));

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        const DETACHED_PROCESS: u32 = 0x00000008;

        // Передаём эстафету скрытому cmd.exe: он ждёт 1 сек полного выхода текущего .exe,
        // перезаписывает файл из .new и сразу запускает обновлённый SleepTimer.exe
        let script = format!(
            "ping 127.0.0.1 -n 2 > nul & move /Y \"{}\" \"{}\" > nul & start \"\" \"{}\"",
            staged_exe.display(),
            current_exe.display(),
            current_exe.display()
        );

        Command::new("cmd")
            .args(["/C", &script])
            .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed to spawn updater helper: {e}"))?;

        std::process::exit(0);
    }

    #[cfg(unix)]
    {
        fs::rename(&staged_exe, &current_exe)
            .map_err(|e| format!("Failed to replace binary: {e}"))?;

        let mut cmd = Command::new(&current_exe);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        use std::os::unix::process::CommandExt;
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
}

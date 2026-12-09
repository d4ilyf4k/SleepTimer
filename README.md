🌐 **English** | [Русский](README.ru.md)

# Sleep Timer (`SleepTimer`)

**A lightweight, cross-platform system utility for scheduling Sleep and Hibernate modes, built in pure Rust with a background IPC daemon, system tray integration, and native OS power APIs.**

> **Motivation:** Born from a simple everyday need — falling asleep to videos without worrying about leaving your laptop or PC running all night. What started as a simple PowerShell script evolved into a native, zero-runtime cross-platform application.

> **💡 Tip on Hibernate vs. Sleep:** If your power grid is unstable or you don't use a UPS, it is strongly recommended to **enable Hibernate** in your OS settings and use it overnight instead of regular Sleep. Unlike Sleep (which keeps RAM powered and loses unsaved work on a blackout), **Hibernate saves your entire session to disk and completely powers off the PC**, restoring all open apps and tabs when you turn it back on. *(If Hibernate is disabled in your OS, `SleepTimer` automatically hides the Hibernate button).*
>
> **How to enable Hibernate:**
> * **Windows:** Open Terminal / CMD as Administrator and run:
>   `powercfg /h on`
> * **Linux (systemd):** Ensure you have a swap file or swap partition at least equal to your RAM size configured in `/etc/fstab` and `resume=` kernel parameter set. You can verify support via `systemctl hibernate` or `busctl call org.freedesktop.login1 /org/freedesktop/login1 org.freedesktop.login1.Manager CanHibernate`.
> * **macOS:** Managed automatically by macOS (*Safe Sleep / Standby* mode dumps RAM to disk during sleep by default; no manual setup required).

---

## 1. Purpose and Scope

`SleepTimer` is designed to automatically transition personal computers running **Linux**, **Windows**, and **macOS** into low-power states (`Suspend` / `Hibernate`) after a user-defined interval.

The utility solves the lack of a unified, lightweight power-management tool that does not rely on OS task schedulers (Windows Task Scheduler, `cron`/`at`) and does not require keeping a GUI window open during the countdown.

---

## 2. Technology Stack & Architectural Decisions

### 2.1. Programming Language (Pure Rust)
* **Zero-Cost Abstractions & Tiny Footprint:** Unlike Electron, .NET, or JVM-based apps, compiling directly to native machine code produces a single standalone binary with zero external runtime dependencies and minimal RAM usage (~2–4 MB for the background daemon).
* **Memory Safety & Concurrency:** Rust's ownership model and type system guarantee data-race freedom across the background timer thread, IPC server thread, and GUI render loop (`Arc<Mutex<T>>`).
* **AST-Level Conditional Compilation (`#[cfg(...)]`):** Isolates platform-specific OS calls at compile time with zero runtime overhead and without fragile C-style text preprocessors.

### 2.2. Client–Daemon Architecture & Local IPC
To ensure timer reliability even when the graphical window is closed, the single binary operates in two modes (`SleepTimer` GUI client and `SleepTimer --daemon`):
* **Background Daemon (`--daemon`):** Spawns as a detached process (`setsid()` on POSIX systems and `DETACHED_PROCESS` flag on Win32). Holds timer state in memory, manages the system tray icon/menu, and executes native power API calls.
* **Inter-Process Communication (IPC):** Built over OS local sockets via `interprocess` (**Unix Domain Sockets** on Linux/macOS and **Named Pipes** on Windows) using a clean text protocol (`PING`, `SET`, `CANCEL`, `STATUS`, `CAPS`, `SET_CLOSE`, `GET_CLOSE`, `SET_LANG`, `GET_LANG`, `QUIT`). This allows instant UI state restoration upon reopening and easy scripting integration.

### 2.3. Direct OS Kernel & Session Calls (No Shell Wrappers)
Instead of spawning external CLI processes (`powershell.exe`, `systemctl`, `pmset`), a unified `trait PowerManager` communicates directly with kernel subsystems and session managers:
* **Linux (`src/power/linux.rs`):** Direct communication with `systemd-logind` over the system **D-Bus** (`org.freedesktop.login1.Manager`) via `zbus`, including pre-flight `CanHibernate()` capability checks.
* **Windows (`src/power/windows.rs`):** Direct Win32 FFI calls (`extern "system"`) to `SetSuspendState` and `GetPwrCapabilities` in `powrprof.dll` to manage power states and verify `hiberfil.sys` availability.
* **macOS (`src/power/macos.rs`):** Direct linking against XNU's **`IOKit.framework`** (`IOPMFindPowerManagement` and `IOPMSleepSystem`) via C ABI (`extern "C"`), paired with a native `NSApplication` Accessory event loop for the menu bar tray.

### 2.4. GUI, Tray, Localization & Persistence
* **`eframe` / `egui`:** Hardware-accelerated Immediate Mode GUI with custom dark theme, CJK font fallback (`font-kit`), and procedural icons.
* **`tray-icon`:** Native system tray integration (Win32, macOS, Linux) with a live countdown tooltip.
* **Worldwide i18n (`src/i18n.rs`):** Zero-dependency localization for 7 languages (**EN, RU, ZH, JA, KO, ES, DE**) with automatic OS locale detection and UI-tray sync.
* **Persistent Config & Native Autostart (`src/config.rs`, `src/autostart.rs`):** Saves user preferences to `config.ini` and manages OS-level background autostart (Windows Registry via Win32 FFI, Linux `~/.config/autostart`, and macOS `~/Library/LaunchAgents`).


---

## 3. Project Structure

```text
sleep_util/
├── .github/workflows/
│   └── release.yml         # CI/CD pipeline for cross-platform release builds
├── src/
│   ├── main.rs             # Entry point, GUI client (egui), modal dialogs
│   ├── ipc.rs              # Background daemon, IPC server/client, tray management
│   ├── config.rs           # Persistent user configuration storage (config.ini)
│   ├── autostart.rs        # Native OS startup integration (Registry / LaunchAgents / autostart)
|   ├── i18n.rs             # OS locale detection and EN/RU localization strings
│   └── power/
│       ├── mod.rs          # PowerManager trait, conditional compilation, OS event loops
│       ├── linux.rs        # Linux D-Bus backend (systemd-logind)
│       ├── windows.rs      # Windows Win32 API backend (powrprof.dll + user32)
│       └── macos.rs        # macOS IOKit & AppKit FFI backend
├── build.rs                # Procedural .ico generation and Win32 resource embedding
├── Cargo.toml              # Package manifest and target-specific dependencies
└── Cargo.lock              # Locked dependency graph
```

---

## 4. Installation & Building

### Pre-built Releases
Download the latest archive for your platform from the **[Releases](https://github.com)** page:

* **Windows (x64):** `SleepTimer-Windows-x64.zip` → extract and run `SleepTimer.exe`
* **macOS (Apple Silicon):** `SleepTimer-macOS-AppleSilicon.zip` → extract and move `SleepTimer.app` to Applications
* **macOS (Intel):** `SleepTimer-macOS-Intel.zip` → extract and move `SleepTimer.app` to Applications
* **Linux (x64):** `SleepTimer-Linux-x64.tar.gz` → extract and run `./SleepTimer`

> **Note for Windows & macOS users:** Because this is an independent open-source project without a paid commercial code-signing certificate, Windows SmartScreen or macOS Gatekeeper may display an unsigned application warning on first launch. Click *"More info" → "Run anyway"* (Windows) or right-click → *Open* (macOS).

### Building from Source

#### Prerequisites
* **Rust toolchain** (`rustc` and `cargo` 1.75+)
* **Linux only:** GTK3 and AppIndicator development libraries:
  ```bash
  # Fedora / RHEL
  sudo dnf install gtk3-devel libayatana-appindicator-gtk3-devel libxdo-devel fontconfig-devel

  # Ubuntu / Debian
  sudo apt install libgtk-3-dev libayatana-appindicator3-dev libxdo-dev libfontconfig1-dev
  ```

#### Compile & Run
```bash
git clone https://github.com/d4ilyf4k/SleepTimer
cd SleepTimer
cargo build --release
./target/release/SleepTimer
```

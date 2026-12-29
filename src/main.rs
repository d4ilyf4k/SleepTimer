#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod config;
mod i18n;
mod ipc;
mod power;
mod updater;
mod media;

use config::AppConfig;
use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, RichText, Rounding, Stroke, Vec2,
};
use font_kit::family_name::FamilyName;
use font_kit::properties::Properties;
use font_kit::source::SystemSource;
use i18n::{tr, Lang};
use ipc::DaemonStatus;
use power::SleepMode;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

#[derive(PartialEq, Clone, Copy)]
enum CloseBehavior {
    Ask,
    MinimizeToTray,
    QuitCompletely,
}

struct SleepApp {
    lang: Lang,
    selected_mode: SleepMode,
    custom_minutes: u32,
    autostart_enabled: bool,
    hibernate_supported: bool,
    status: DaemonStatus,
    last_poll: Instant,
    show_close_dialog: bool,
    close_behavior: CloseBehavior,
    remember_choice: bool,
    allow_close: bool,
    available_update: Option<String>,
    update_check_rx: Option<Receiver<Option<String>>>,
    update_install_rx: Option<Receiver<Result<(), String>>>,
    is_updating: bool,
    pause_media: bool,
}

impl SleepApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        setup_theme(&cc.egui_ctx);

        let local_cfg = AppConfig::load();

        let lang = ipc::send_command("GET_LANG")
            .map(|c| Lang::from_code(&c))
            .unwrap_or(local_cfg.lang);

        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(updater::check_latest_version());
        });

        let close_code = ipc::send_command("GET_CLOSE").unwrap_or(local_cfg.close_behavior);
        let close_behavior = match close_code.as_str() {
            "TRAY" => CloseBehavior::MinimizeToTray,
            "QUIT" => CloseBehavior::QuitCompletely,
            _ => CloseBehavior::Ask,
        };

        let custom_minutes = ipc::send_command("GET_CUSTOM")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(local_cfg.custom_minutes);

        let hibernate_supported = ipc::send_command("CAPS")
            .map(|res| res == "HIBERNATE_YES")
            .unwrap_or(false);

        let initial_status = ipc::get_status().unwrap_or(DaemonStatus {
            active: false,
            mode: None,
            remaining_secs: 0,
            total_secs: 0,
            wait_media_end: false,
            last_error: None,
        });

        Self {
            lang,
            selected_mode: SleepMode::Suspend,
            custom_minutes,
            autostart_enabled: autostart::is_enabled(),
            hibernate_supported,
            status: initial_status,
            last_poll: Instant::now() - Duration::from_secs(5),
            show_close_dialog: false,
            close_behavior,
            remember_choice: false,
            allow_close: false,
            available_update: None,
            update_check_rx: Some(rx),
            update_install_rx: None,
            is_updating: false,
            pause_media: local_cfg.pause_media,
        }
    }

    fn schedule(&mut self, minutes: u64, ctx: &egui::Context) {
        ipc::ensure_daemon_running();
        let effective_mode =
            if self.selected_mode == SleepMode::Hibernate && !self.hibernate_supported {
                SleepMode::Suspend
            } else {
                self.selected_mode
            };

        let mode_str = match effective_mode {
            SleepMode::Suspend => "SUSPEND",
            SleepMode::Hibernate => "HIBERNATE",
            SleepMode::Shutdown => "SHUTDOWN",
        };
        let _ = ipc::send_command(&format!("SET {} {}", minutes * 60, mode_str));
        self.refresh_status(ctx);
    }

    fn cancel(&mut self, ctx: &egui::Context) {
        let _ = ipc::send_command("CANCEL");
        self.refresh_status(ctx);
    }

    fn refresh_status(&mut self, ctx: &egui::Context) {
        match ipc::get_status() {
            Ok(st) => {
                self.status = st;
            }
            Err(_) => {
                // Если демон завершили через трей — закрываем и окно клиента
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        self.last_poll = Instant::now();
    }
}

/// Вычисляет локальное время (ЧЧ:ММ) через `offset_secs` секунд от текущего момента
fn format_target_time(offset_secs: u64) -> String {
    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        struct SystemTime {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }

        #[link(name = "kernel32")]
        extern "system" {
            fn GetLocalTime(lp_system_time: *mut SystemTime);
        }

        let mut st = unsafe { std::mem::zeroed::<SystemTime>() };
        unsafe { GetLocalTime(&mut st) };

        let now_secs_today = (st.hour as u64) * 3600 + (st.minute as u64) * 60 + (st.second as u64);
        let target_secs = (now_secs_today + offset_secs) % 86400;
        let h = target_secs / 3600;
        let m = (target_secs % 3600) / 60;
        format!("{:02}:{:02}", h, m)
    }

    #[cfg(unix)]
    {
        let now_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as libc::time_t;
        let target_unix = now_unix + (offset_secs as libc::time_t);

        unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&target_unix, &mut tm);
            format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
        }
    }
}

pub fn generate_rgba_icon(size: usize) -> (Vec<u8>, u32, u32) {
    let mut rgba = vec![0u8; size * size * 4];
    let center = (size as f32) / 2.0;
    let radius = (size as f32) * 0.44;

    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let dist = (dx * dx + dy * dy).sqrt();

            if dist <= radius {
                let scale = (size as f32) / 64.0;
                let moon_outer = ((dx + 3.0 * scale).powi(2) + (dy + 2.0 * scale).powi(2)).sqrt()
                    <= 14.0 * scale;
                let moon_inner = ((dx - 4.0 * scale).powi(2) + (dy + 5.0 * scale).powi(2)).sqrt()
                    <= 12.0 * scale;

                if moon_outer && !moon_inner {
                    rgba[idx] = 76;
                    rgba[idx + 1] = 141;
                    rgba[idx + 2] = 245;
                    rgba[idx + 3] = 255;
                } else {
                    rgba[idx] = 24;
                    rgba[idx + 1] = 28;
                    rgba[idx + 2] = 38;
                    rgba[idx + 3] = 255;
                }
            }
        }
    }
    (rgba, size as u32, size as u32)
}

fn load_font_family(source: &SystemSource, names: &[FamilyName]) -> Option<Vec<u8>> {
    source
        .select_best_match(names, &Properties::new())
        .ok()
        .and_then(|handle| handle.load().ok())
        .and_then(|font| font.copy_font_data())
        .map(|arc| (*arc).clone())
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let source = SystemSource::new();

    // Основной шрифт (латиница + кириллица)
    if let Some(bytes) = load_font_family(&source, &[FamilyName::SansSerif]) {
        fonts
            .font_data
            .insert("system_sans".to_owned(), FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "system_sans".to_owned());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "system_sans".to_owned());
    }

    // Резервный CJK-шрифт (Китайский / Японский / Корейский)
    let cjk_candidates = [
        FamilyName::Title("Microsoft YaHei".to_string()),
        FamilyName::Title("PingFang SC".to_string()),
        FamilyName::Title("Hiragino Sans".to_string()),
        FamilyName::Title("Noto Sans CJK SC".to_string()),
        FamilyName::Title("Noto Sans CJK JP".to_string()),
        FamilyName::Title("Malgun Gothic".to_string()),
        FamilyName::Title("Apple SD Gothic Neo".to_string()),
    ];
    if let Some(cjk_bytes) = load_font_family(&source, &cjk_candidates) {
        fonts.font_data.insert(
            "system_cjk".to_owned(),
            FontData::from_owned(cjk_bytes).into(),
        );
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("system_cjk".to_owned());
    }

    ctx.set_fonts(fonts);
}

fn setup_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::from_rgb(18, 20, 26);
    visuals.window_fill = Color32::from_rgb(18, 20, 26);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(30, 34, 44);
    visuals.widgets.inactive.rounding = Rounding::same(8.0);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(220, 225, 235));
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(42, 48, 62);
    visuals.widgets.hovered.rounding = Rounding::same(8.0);
    visuals.widgets.active.bg_fill = Color32::from_rgb(56, 116, 203);
    visuals.widgets.active.rounding = Rounding::same(8.0);
    ctx.set_visuals(visuals);
}

impl eframe::App for SleepApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(100));
        let t = tr(self.lang);

        // Проверяем результат фонового поиска обновлений и процесса установки
        if let Some(ref rx) = self.update_check_rx {
            if let Ok(found) = rx.try_recv() {
                self.available_update = found;
                self.update_check_rx = None;
            }
        }
        if let Some(ref rx) = self.update_install_rx {
            if let Ok(res) = rx.try_recv() {
                self.is_updating = false;
                self.update_install_rx = None;
                if let Err(err) = res {
                    self.status.last_error = Some(err);
                }
            }
        }

        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);

            match self.close_behavior {
                CloseBehavior::Ask => {
                    self.show_close_dialog = true;
                }
                CloseBehavior::MinimizeToTray => {
                    self.allow_close = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                CloseBehavior::QuitCompletely => {
                    let _ = ipc::send_command("QUIT");
                    self.allow_close = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }

        if self.last_poll.elapsed() >= Duration::from_millis(200) {
            self.refresh_status(ctx);
        }

        if self.show_close_dialog {
            egui::Window::new(t.close_dialog_title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(t.close_dialog_question)
                            .size(15.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(t.close_dialog_desc)
                            .size(12.0)
                            .color(Color32::from_rgb(160, 170, 190)),
                    );
                    ui.add_space(10.0);

                    ui.checkbox(&mut self.remember_choice, t.remember_choice);
                    ui.add_space(12.0);

                    ui.horizontal(|ui| {
                        let btn_tray = egui::Button::new(
                            RichText::new(t.to_tray_btn)
                                .size(13.0)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgb(56, 116, 203))
                        .min_size(Vec2::new(150.0, 34.0));

                        if ui.add(btn_tray).clicked() {
                            if self.remember_choice {
                                self.close_behavior = CloseBehavior::MinimizeToTray;
                                let _ = ipc::send_command("SET_CLOSE TRAY");
                            }
                            self.show_close_dialog = false;
                            self.allow_close = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }

                        let btn_quit = egui::Button::new(
                            RichText::new(t.quit_full_btn)
                                .size(13.0)
                                .color(Color32::from_rgb(255, 110, 110)),
                        )
                        .fill(Color32::from_rgb(55, 28, 32))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(140, 50, 55)))
                        .min_size(Vec2::new(150.0, 34.0));

                        if ui.add(btn_quit).clicked() {
                            if self.remember_choice {
                                self.close_behavior = CloseBehavior::QuitCompletely;
                                let _ = ipc::send_command("SET_CLOSE QUIT");
                            }
                            self.show_close_dialog = false;
                            let _ = ipc::send_command("QUIT");
                            self.allow_close = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });

                    ui.add_space(6.0);
                    ui.vertical_centered(|ui| {
                        if ui.button(t.cancel_dialog_btn).clicked() {
                            self.show_close_dialog = false;
                        }
                    });
                });
        }

        let accent_color = match self.selected_mode {
            SleepMode::Suspend => Color32::from_rgb(76, 141, 245),
            SleepMode::Hibernate => Color32::from_rgb(168, 85, 247),
            SleepMode::Shutdown => Color32::from_rgb(235, 87, 87),
        };

        egui::CentralPanel::default().show(ctx, |ui| {
            if self.show_close_dialog {
                ui.disable();
            }

            egui::ScrollArea::vertical().show(ui, |ui| {
                let max_content_width = 760.0;
                let available = ui.available_width();
                let side_padding = ((available - max_content_width) / 2.0).max(0.0);

                egui::Frame::none()
                    .inner_margin(egui::Margin::symmetric(side_padding, 0.0))
                    .show(ui, |ui| {
                        ui.add_space(6.0);

                        // Заголовок + версия + выбор языка
                        ui.horizontal(|ui| {
                            let title_resp = ui.label(
                                RichText::new(t.app_title)
                                    .size(19.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );

                            let ver_text = format!("v{}", env!("CARGO_PKG_VERSION"));
                            let ver_font = egui::FontId::proportional(11.5);
                            let ver_galley = ui.painter().layout_no_wrap(
                                ver_text,
                                ver_font,
                                Color32::from_rgb(130, 140, 160),
                            );

                            let ver_pos = egui::pos2(
                                title_resp.rect.right() + 6.0,
                                title_resp.rect.bottom() - ver_galley.size().y - 2.0,
                            );
                            ui.painter().galley(
                                ver_pos,
                                ver_galley,
                                Color32::from_rgb(130, 140, 160),
                            );

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                egui::ComboBox::from_id_salt("lang_selector")
                                    .width(105.0)
                                    .selected_text(self.lang.native_name())
                                    .show_ui(ui, |ui| {
                                        for &item_lang in &Lang::ALL {
                                            if ui
                                                .selectable_value(
                                                    &mut self.lang,
                                                    item_lang,
                                                    item_lang.native_name(),
                                                )
                                                .clicked()
                                            {
                                                let _ = ipc::send_command(&format!(
                                                    "SET_LANG {}",
                                                    self.lang.code()
                                                ));
                                            }
                                        }
                                    });
                            });
                        });

                        ui.add_space(10.0);

                        // Плашка автообновления (показывается только если вышла новая версия на GitHub)
                        if let Some(ref new_ver) = self.available_update.clone() {
                            egui::Frame::none()
                                .fill(Color32::from_rgb(28, 46, 74))
                                .rounding(Rounding::same(8.0))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(56, 116, 203)))
                                .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} {}",
                                                t.update_available, new_ver
                                            ))
                                            .size(13.0)
                                            .strong()
                                            .color(Color32::WHITE),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                let btn_text = if self.is_updating {
                                                    t.updating_btn
                                                } else {
                                                    t.update_btn
                                                };
                                                let upd_btn = egui::Button::new(
                                                    RichText::new(btn_text)
                                                        .size(12.0)
                                                        .strong()
                                                        .color(Color32::WHITE),
                                                )
                                                .fill(Color32::from_rgb(56, 116, 203));

                                                if ui
                                                    .add_enabled(!self.is_updating, upd_btn)
                                                    .clicked()
                                                {
                                                    self.is_updating = true;
                                                    let tag_clone = new_ver.clone();
                                                    let (tx, rx) = mpsc::channel();
                                                    self.update_install_rx = Some(rx);
                                                    std::thread::spawn(move || {
                                                        let _ =
                                                            tx.send(updater::download_and_install(
                                                                &tag_clone,
                                                            ));
                                                    });
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(10.0);
                        }

                        // Карточка статуса
                        egui::Frame::none()
                            .fill(Color32::from_rgb(25, 28, 36))
                            .rounding(Rounding::same(12.0))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(40, 45, 58)))
                            .inner_margin(16.0)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());

                                if self.status.active {
                                    let mode_label = match self.status.mode {
                                        Some(SleepMode::Hibernate) => t.scheduled_hibernate,
                                        Some(SleepMode::Shutdown) => t.scheduled_shutdown,
                                        _ => t.scheduled_suspend,
                                    };
                                    let timer_color = match self.status.mode {
                                        Some(SleepMode::Hibernate) => {
                                            Color32::from_rgb(168, 85, 247)
                                        }
                                        Some(SleepMode::Shutdown) => {
                                            Color32::from_rgb(235, 87, 87)
                                        }
                                        _ => Color32::from_rgb(76, 141, 245),
                                    };

                                    if self.status.wait_media_end {
                                        ui.vertical_centered(|ui| {
                                            ui.add_space(6.0);
                                            ui.label(
                                                RichText::new(mode_label)
                                                    .size(13.0)
                                                    .color(timer_color)
                                                    .strong(),
                                            );
                                            ui.add_space(6.0);
                                            ui.label(
                                                RichText::new(t.waiting_video_end)
                                                    .size(20.0)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            );
                                            ui.add_space(4.0);
                                            ui.label(
                                                RichText::new(t.waiting_video_hint)
                                                    .size(12.5)
                                                    .color(Color32::from_rgb(175, 185, 205)),
                                            );
                                            ui.add_space(6.0);
                                        });
                                    } else {
                                        let progress = if self.status.total_secs > 0 {
                                            1.0 - (self.status.remaining_secs as f32
                                                / self.status.total_secs as f32)
                                                .clamp(0.0, 1.0)
                                        } else {
                                            1.0
                                        };

                                        ui.vertical_centered(|ui| {
                                            ui.label(
                                                RichText::new(mode_label)
                                                    .size(13.0)
                                                    .color(timer_color)
                                                    .strong(),
                                            );
                                            ui.add_space(4.0);

                                            let hours = self.status.remaining_secs / 3600;
                                            let mins = (self.status.remaining_secs % 3600) / 60;
                                            let secs = self.status.remaining_secs % 60;

                                            let time_str = if hours > 0 {
                                                format!("{:02}:{:02}:{:02}", hours, mins, secs)
                                            } else {
                                                format!("{:02}:{:02}", mins, secs)
                                            };

                                            ui.label(
                                                RichText::new(time_str)
                                                    .size(36.0)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            );

                                            let target_clock =
                                                format_target_time(self.status.remaining_secs);
                                            ui.add_space(2.0);
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} {}",
                                                    t.triggers_at, target_clock
                                                ))
                                                .size(13.0)
                                                .color(Color32::from_rgb(175, 185, 205)),
                                            );
                                        });

                                        ui.add_space(8.0);
                                        ui.add(
                                            egui::ProgressBar::new(progress)
                                                .fill(timer_color)
                                                .desired_height(6.0),
                                        );
                                    }
                                } else {
                                    ui.vertical_centered(|ui| {
                                        ui.add_space(12.0);
                                        ui.label(
                                            RichText::new(t.timer_inactive)
                                                .size(16.0)
                                                .color(Color32::from_rgb(130, 140, 160)),
                                        );
                                        ui.label(
                                            RichText::new(t.timer_bg_hint)
                                                .size(12.0)
                                                .color(Color32::from_rgb(90, 100, 115)),
                                        );
                                        ui.add_space(12.0);
                                    });
                                }
                            });

                        ui.add_space(14.0);

                        // Выбор режима питания (2 или 3 кнопки)
                        ui.label(
                            RichText::new(t.power_mode)
                                .size(13.0)
                                .color(Color32::from_rgb(160, 170, 190)),
                        );
                        ui.add_space(4.0);

                        let col_count = if self.hibernate_supported { 3 } else { 2 };
                        ui.columns(col_count, |cols| {
                            let is_suspend = self.selected_mode == SleepMode::Suspend;
                            let btn_suspend = egui::Button::new(
                                RichText::new(t.mode_sleep).size(13.5).color(if is_suspend {
                                    Color32::WHITE
                                } else {
                                    Color32::LIGHT_GRAY
                                }),
                            )
                            .fill(if is_suspend {
                                Color32::from_rgb(56, 116, 203)
                            } else {
                                Color32::from_rgb(30, 34, 44)
                            })
                            .min_size(Vec2::new(cols[0].available_width(), 38.0));

                            if cols[0].add(btn_suspend).clicked() {
                                self.selected_mode = SleepMode::Suspend;
                            }

                            let shutdown_col = if self.hibernate_supported {
                                let is_hib = self.selected_mode == SleepMode::Hibernate;
                                let btn_hib = egui::Button::new(
                                    RichText::new(t.mode_hibernate).size(13.5).color(if is_hib {
                                        Color32::WHITE
                                    } else {
                                        Color32::LIGHT_GRAY
                                    }),
                                )
                                .fill(if is_hib {
                                    Color32::from_rgb(138, 63, 214)
                                } else {
                                    Color32::from_rgb(30, 34, 44)
                                })
                                .min_size(Vec2::new(cols[1].available_width(), 38.0));

                                if cols[1].add(btn_hib).clicked() {
                                    self.selected_mode = SleepMode::Hibernate;
                                }
                                2
                            } else {
                                1
                            };

                            let is_shut = self.selected_mode == SleepMode::Shutdown;
                            let btn_shut = egui::Button::new(
                                RichText::new(t.mode_shutdown).size(13.5).color(if is_shut {
                                    Color32::WHITE
                                } else {
                                    Color32::LIGHT_GRAY
                                }),
                            )
                            .fill(if is_shut {
                                Color32::from_rgb(205, 65, 65)
                            } else {
                                Color32::from_rgb(30, 34, 44)
                            })
                            .min_size(Vec2::new(cols[shutdown_col].available_width(), 38.0));

                            if cols[shutdown_col].add(btn_shut).clicked() {
                                self.selected_mode = SleepMode::Shutdown;
                            }
                        });

                        ui.add_space(14.0);

                        // Быстрый старт
                        ui.label(
                            RichText::new(t.quick_start)
                                .size(13.0)
                                .color(Color32::from_rgb(160, 170, 190)),
                        );
                        ui.add_space(4.0);

                        ui.columns(3, |cols| {
                            for (idx, mins) in [30u64, 60, 90].iter().enumerate() {
                                let btn = egui::Button::new(
                                    RichText::new(format!("{} {}", mins, t.min_short)).size(14.0),
                                )
                                .min_size(Vec2::new(cols[idx].available_width(), 38.0));
                                if cols[idx].add(btn).clicked() {
                                    self.schedule(*mins, ctx);
                                }
                            }
                        });

                        ui.add_space(6.0);
                        let after_vid_btn = egui::Button::new(
                            RichText::new(t.after_video_btn)
                                .size(13.5)
                                .color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgb(34, 42, 56))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(56, 72, 98)))
                        .min_size(Vec2::new(ui.available_width(), 36.0));

                        if ui.add(after_vid_btn).clicked() {
                            let mode_str = match self.selected_mode {
                                SleepMode::Hibernate => "HIBERNATE",
                                SleepMode::Shutdown => "SHUTDOWN",
                                SleepMode::Suspend => "SUSPEND",
                            };
                            let _ = ipc::send_command(&format!("START_MEDIA_END {}", mode_str));
                            self.refresh_status(ctx);
                        }
                                                
                        ui.add_space(14.0);

                        // Своё время
                        ui.label(
                            RichText::new(t.custom_time)
                                .size(13.0)
                                .color(Color32::from_rgb(160, 170, 190)),
                        );
                        ui.add_space(4.0);

                        ui.horizontal(|ui| {
                            let btn_width = 110.0;
                            let spacing = ui.spacing().item_spacing.x;
                            ui.spacing_mut().slider_width =
                                (ui.available_width() - btn_width - spacing - 75.0).max(100.0);

                            let slider_resp = ui.add(
                                egui::Slider::new(&mut self.custom_minutes, 1..=240)
                                    .suffix(format!(" {}", t.min_short))
                                    .clamping(egui::SliderClamping::Always),
                            );
                            if slider_resp.drag_stopped() || slider_resp.lost_focus() {
                                let _ = ipc::send_command(&format!(
                                    "SET_CUSTOM {}",
                                    self.custom_minutes
                                ));
                            }

                            let start_custom = egui::Button::new(
                                RichText::new(t.start_btn)
                                    .size(13.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(accent_color)
                            .min_size(Vec2::new(btn_width, 34.0));

                            if ui.add(start_custom).clicked() {
                                let _ = ipc::send_command(&format!(
                                    "SET_CUSTOM {}",
                                    self.custom_minutes
                                ));
                                self.schedule(self.custom_minutes as u64, ctx);
                            }
                        });

                        ui.add_space(14.0);

                        // Кнопка отмены
                        if self.status.active {
                            let cancel_btn = egui::Button::new(
                                RichText::new(t.cancel_btn)
                                    .size(14.0)
                                    .color(Color32::from_rgb(255, 110, 110)),
                            )
                            .fill(Color32::from_rgb(55, 28, 32))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(140, 50, 55)))
                            .min_size(Vec2::new(ui.available_width(), 38.0));

                            if ui.add(cancel_btn).clicked() {
                                self.cancel(ctx);
                            }

                            ui.add_space(8.0);
                        }

                        // Чекбокс автозапуска
                        if ui
                            .checkbox(&mut self.autostart_enabled, t.autostart_label)
                            .changed()
                        {
                            if let Err(e) = autostart::set_enabled(self.autostart_enabled) {
                                self.status.last_error = Some(e);
                                self.autostart_enabled = autostart::is_enabled();
                            }
                        }

                        ui.add_space(4.0);
                        if ui
                            .checkbox(&mut self.pause_media, t.pause_media_label)
                            .changed()
                        {
                            let _ = ipc::send_command(if self.pause_media {
                                "SET_PAUSE_MEDIA 1"
                            } else {
                                "SET_PAUSE_MEDIA 0"
                            });
                        }

                        ui.add_space(8.0);

                        if self.close_behavior != CloseBehavior::Ask {
                            let reset_btn = egui::Button::new(
                                RichText::new(t.reset_close_btn)
                                    .size(12.0)
                                    .color(Color32::from_rgb(130, 165, 220)),
                            )
                            .fill(Color32::from_rgb(24, 29, 38))
                            .min_size(Vec2::new(ui.available_width(), 30.0));

                            if ui.add(reset_btn).clicked() {
                                self.close_behavior = CloseBehavior::Ask;
                                let _ = ipc::send_command("SET_CLOSE ASK");
                            }

                            ui.add_space(6.0);
                        }

                        let quit_btn = egui::Button::new(
                            RichText::new(t.quit_daemon_btn)
                                .size(12.0)
                                .color(Color32::from_rgb(150, 160, 175)),
                        )
                        .fill(Color32::from_rgb(24, 27, 34))
                        .min_size(Vec2::new(ui.available_width(), 32.0));

                        if ui.add(quit_btn).clicked() {
                            let _ = ipc::send_command("QUIT");
                            self.allow_close = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }

                        if let Some(ref err) = self.status.last_error {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!("{}: {}", t.daemon_err, err))
                                    .size(12.0)
                                    .color(Color32::from_rgb(255, 100, 100)),
                            );
                        }

                        ui.add_space(10.0);
                    });
            });
        });
    }
}

fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a == "--updated") {
        let _ = ipc::send_command("QUIT");
        std::thread::sleep(std::time::Duration::from_millis(350));
    }
    updater::cleanup_old_binary();

    if std::env::args().any(|arg| arg == "--daemon") {
        ipc::run_daemon();
        return Ok(());
    }
    ipc::ensure_daemon_running();
    let (rgba, w, h) = generate_rgba_icon(64);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([470.0, 580.0])
            .with_min_inner_size([390.0, 510.0])
            .with_resizable(true)
            .with_title("Sleep Timer")
            .with_app_id("SleepTimer")
            .with_icon(std::sync::Arc::new(egui::IconData {
                rgba,
                width: w,
                height: h,
            })),
        ..Default::default()
    };
    eframe::run_native(
        "Sleep Timer",
        options,
        Box::new(|cc| Ok(Box::new(SleepApp::new(cc)))),
    )
}

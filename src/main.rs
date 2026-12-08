#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod i18n;
mod ipc;
mod power;

use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, RichText, Rounding, Stroke, Vec2,
};
use font_kit::family_name::FamilyName;
use font_kit::properties::Properties;
use font_kit::source::SystemSource;
use i18n::{tr, Lang};
use ipc::DaemonStatus;
use power::SleepMode;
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
    hibernate_supported: bool,
    status: DaemonStatus,
    last_poll: Instant,
    show_close_dialog: bool,
    close_behavior: CloseBehavior,
    remember_choice: bool,
    allow_close: bool,
}

impl SleepApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        setup_theme(&cc.egui_ctx);

        let lang = ipc::send_command("GET_LANG")
            .map(|c| Lang::from_code(&c))
            .unwrap_or_else(|_| Lang::detect_os());

        let hibernate_supported = ipc::send_command("CAPS")
            .map(|res| res == "HIBERNATE_YES")
            .unwrap_or(false);

        let close_behavior = match ipc::send_command("GET_CLOSE").as_deref() {
            Ok("TRAY") => CloseBehavior::MinimizeToTray,
            Ok("QUIT") => CloseBehavior::QuitCompletely,
            _ => CloseBehavior::Ask,
        };

        let initial_status = ipc::get_status().unwrap_or(DaemonStatus {
            active: false,
            mode: None,
            remaining_secs: 0,
            total_secs: 0,
            last_error: None,
        });

        Self {
            lang,
            selected_mode: SleepMode::Suspend,
            custom_minutes: 45,
            hibernate_supported,
            status: initial_status,
            last_poll: Instant::now() - Duration::from_secs(5),
            show_close_dialog: false,
            close_behavior,
            remember_choice: false,
            allow_close: false,
        }
    }

    fn schedule(&mut self, minutes: u64) {
        ipc::ensure_daemon_running();
        let effective_mode = if self.hibernate_supported {
            self.selected_mode
        } else {
            SleepMode::Suspend
        };

        let mode_str = match effective_mode {
            SleepMode::Suspend => "SUSPEND",
            SleepMode::Hibernate => "HIBERNATE",
        };
        let _ = ipc::send_command(&format!("SET {} {}", minutes * 60, mode_str));
        self.refresh_status();
    }

    fn cancel(&mut self) {
        let _ = ipc::send_command("CANCEL");
        self.refresh_status();
    }

    fn refresh_status(&mut self) {
        if let Ok(st) = ipc::get_status() {
            self.status = st;
        }
        self.last_poll = Instant::now();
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

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let font_bytes = SystemSource::new()
        .select_best_match(&[FamilyName::SansSerif], &Properties::new())
        .ok()
        .and_then(|handle| handle.load().ok())
        .and_then(|font| font.copy_font_data());

    if let Some(bytes) = font_bytes {
        fonts.font_data.insert(
            "system_sans".to_owned(),
            FontData::from_owned((*bytes).clone()).into(),
        );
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
        ctx.request_repaint_after(Duration::from_millis(250));
        let t = tr(self.lang);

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

        if self.last_poll.elapsed() >= Duration::from_millis(500) {
            self.refresh_status();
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
                        .min_size(Vec2::new(145.0, 34.0));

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
                        .min_size(Vec2::new(145.0, 34.0));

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

                        // Заголовок + кнопка переключения языка в правом углу
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(t.app_title)
                                    .size(20.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let lang_btn = egui::Button::new(
                                    RichText::new(format!("🌐 {}", self.lang.code()))
                                        .size(12.0)
                                        .strong()
                                        .color(Color32::from_rgb(200, 210, 230)),
                                )
                                .fill(Color32::from_rgb(30, 34, 44))
                                .min_size(Vec2::new(54.0, 28.0));

                                if ui.add(lang_btn).clicked() {
                                    self.lang = self.lang.toggle();
                                    let _ = ipc::send_command(&format!("SET_LANG {}", self.lang.code()));
                                }
                            });
                        });

                        ui.add_space(14.0);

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
                                        _ => t.scheduled_suspend,
                                    };
                                    let timer_color = match self.status.mode {
                                        Some(SleepMode::Hibernate) => {
                                            Color32::from_rgb(168, 85, 247)
                                        }
                                        _ => Color32::from_rgb(76, 141, 245),
                                    };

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
                                    });

                                    ui.add_space(8.0);
                                    ui.add(
                                        egui::ProgressBar::new(progress)
                                            .fill(timer_color)
                                            .desired_height(6.0),
                                    );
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

                        if self.hibernate_supported {
                            ui.label(
                                RichText::new(t.power_mode)
                                    .size(13.0)
                                    .color(Color32::from_rgb(160, 170, 190)),
                            );
                            ui.add_space(4.0);

                            ui.columns(2, |cols| {
                                let is_suspend = matches!(self.selected_mode, SleepMode::Suspend);
                                let btn_suspend = egui::Button::new(
                                    RichText::new(t.mode_sleep).size(14.0).color(if is_suspend {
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

                                let is_hib = matches!(self.selected_mode, SleepMode::Hibernate);
                                let btn_hib = egui::Button::new(
                                    RichText::new(t.mode_hibernate).size(14.0).color(if is_hib {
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
                            });

                            ui.add_space(14.0);
                        }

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
                                    self.schedule(*mins);
                                }
                            }
                        });

                        ui.add_space(14.0);

                        ui.label(
                            RichText::new(t.custom_time)
                                .size(13.0)
                                .color(Color32::from_rgb(160, 170, 190)),
                        );
                        ui.add_space(4.0);

                        ui.horizontal(|ui| {
                            let btn_width = 105.0;
                            let spacing = ui.spacing().item_spacing.x;
                            ui.spacing_mut().slider_width =
                                (ui.available_width() - btn_width - spacing - 70.0).max(100.0);

                            ui.add(
                                egui::Slider::new(&mut self.custom_minutes, 1..=240)
                                    .suffix(format!(" {}", t.min_short))
                                    .clamping(egui::SliderClamping::Always),
                            );

                            let start_custom = egui::Button::new(
                                RichText::new(t.start_btn)
                                    .size(13.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(accent_color)
                            .min_size(Vec2::new(btn_width, 34.0));

                            if ui.add(start_custom).clicked() {
                                self.schedule(self.custom_minutes as u64);
                            }
                        });

                        ui.add_space(14.0);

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
                                self.cancel();
                            }

                            ui.add_space(8.0);
                        }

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
    if std::env::args().any(|arg| arg == "--daemon") {
        ipc::run_daemon();
        return Ok(());
    }

    ipc::ensure_daemon_running();

    let (rgba, w, h) = generate_rgba_icon(64);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([460.0, 540.0])
            .with_min_inner_size([380.0, 480.0])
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

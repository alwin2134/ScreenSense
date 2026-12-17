#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod cli;
mod storage;
mod tracker;
mod tray;
mod ui;

use chrono::{Duration as ChronoDuration, Local, NaiveDate};
use cli::LaunchAction;
use eframe::egui::{
    self, Align, Color32, CornerRadius, IconData, Layout, Margin, RichText, ScrollArea, Sense,
    Stroke, Vec2, ViewportBuilder, ViewportCommand, ViewportId, WindowLevel, pos2,
};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
use std::time::{Duration, Instant};
use storage::{
    DailySummary, DayTotal, Storage, WidgetPrefs, format_duration, format_duration_words,
    today_date_str,
};
use tray::{TrayAction, TrayState};
use ui::{
    Theme, ThemeKind, apply_theme_visuals, build_donut_slices, draw_donut_widget,
    draw_weekly_chart, truncate_label,
};

const WIDGET_TITLE: &str = "ScreenSense";
const WIDGET_SIZE: [f32; 2] = [386.0, 268.0];
const DETAILS_SIZE: [f32; 2] = [504.0, 680.0];
const APP_ICON_RGBA: &[u8] = include_bytes!("assets/app-icon-64.rgba");

#[derive(Clone, Copy, PartialEq, Eq)]
enum DetailsTab {
    Today,
    History,
    Settings,
}

impl DetailsTab {
    fn from_arg(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "history" => Self::History,
            "settings" => Self::Settings,
            _ => Self::Today,
        }
    }
}

#[derive(Clone, Default)]
struct TrackerSnapshot {
    today_summary: DailySummary,
    audio_summary: DailySummary,
    current_app: Option<String>,
    is_idle: bool,
    idle_seconds: u32,
    stretch_seconds: u32,
    playing_now: Vec<String>,
    weekly_totals: Vec<DayTotal>,
}

struct TrackerControl {
    idle_threshold_secs: Arc<AtomicU32>,
    paused: Arc<AtomicBool>,
    reset_stretch: Arc<AtomicBool>,
    refresh_now: Arc<AtomicBool>,
}

fn app_icon_data() -> IconData {
    IconData {
        rgba: APP_ICON_RGBA.to_vec(),
        width: 64,
        height: 64,
    }
}

fn spawn_tracker_thread(
    snapshot: Arc<Mutex<TrackerSnapshot>>,
    control: Arc<TrackerControl>,
    db_override: Option<PathBuf>,
) {
    std::thread::spawn(move || {
        tracker::init_com_for_thread();

        let storage = match db_override.as_deref() {
            Some(path) => Storage::open_at(path),
            None => Storage::open_default(),
        };
        let storage = match storage {
            Ok(s) => s,
            Err(err) => {
                eprintln!("Failed to open SQLite database: {err}");
                return;
            }
        };

        let mut tick_count: u64 = 0;
        let mut last_tick = Instant::now();
        let mut stretch_seconds: u32 = 0;

        loop {
            let now = Instant::now();
            let elapsed_secs = now.duration_since(last_tick).as_secs();
            last_tick = now;

            // Reset unbroken stretch after sleep/hibernate or manual reset.
            if elapsed_secs > 5 || control.reset_stretch.swap(false, Ordering::Relaxed) {
                stretch_seconds = 0;
            }

            let paused = control.paused.load(Ordering::Relaxed);
            let today = today_date_str();
            let idle_ms = tracker::get_idle_duration_ms();
            let threshold_secs = control.idle_threshold_secs.load(Ordering::Relaxed);
            let is_idle = !paused && idle_ms >= threshold_secs.saturating_mul(1000);

            if is_idle {
                stretch_seconds = 0;
            }

            let mut current_app_name = if is_idle || paused {
                None
            } else {
                snapshot.lock().ok().and_then(|s| s.current_app.clone())
            };

            if !paused
                && !is_idle
                && let Some(active) = tracker::get_foreground_app()
                && !tracker::is_ignored_app(&active.exe_name)
                && !storage.is_user_ignored(&active.exe_name)
            {
                let _ = storage.record_tick(&today, &active.exe_name, &active.display_name, 1);
                current_app_name = Some(active.display_name);
                stretch_seconds = stretch_seconds.saturating_add(1);
            }

            let playing_now = if !paused {
                let active_audio = tracker::get_active_audio_apps();
                let mut active_names = Vec::new();
                for audio_app in &active_audio {
                    if !storage.is_user_ignored(&audio_app.exe_name) {
                        let _ = storage.record_audio_tick(
                            &today,
                            &audio_app.exe_name,
                            &audio_app.display_name,
                            1,
                        );
                        active_names.push(audio_app.display_name.clone());
                    }
                }
                active_names
            } else {
                Vec::new()
            };

            let force_refresh = control.refresh_now.swap(false, Ordering::Relaxed);
            let summary = storage.get_daily_summary(&today).unwrap_or_default();
            let audio_summary = storage.get_daily_audio_summary(&today).unwrap_or_default();
            let weekly = if tick_count.is_multiple_of(20) || force_refresh {
                storage
                    .get_weekly_totals(Local::now().date_naive())
                    .unwrap_or_default()
            } else {
                snapshot
                    .lock()
                    .map(|s| s.weekly_totals.clone())
                    .unwrap_or_default()
            };

            if let Ok(mut guard) = snapshot.lock() {
                guard.today_summary = summary;
                guard.audio_summary = audio_summary;
                guard.current_app = current_app_name;
                guard.is_idle = is_idle;
                guard.idle_seconds = idle_ms / 1000;
                guard.stretch_seconds = stretch_seconds;
                guard.playing_now = playing_now;
                if !weekly.is_empty() || force_refresh {
                    guard.weekly_totals = weekly;
                }
            }

            tick_count = tick_count.wrapping_add(1);
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

struct HistoryCache {
    selected_date: NaiveDate,
    earliest_date: Option<NaiveDate>,
    screen: DailySummary,
    audio: DailySummary,
    weekly: Vec<DayTotal>,
    last_refresh: Instant,
}

struct StatusBanner {
    text: String,
    is_error: bool,
    created_at: Instant,
}

struct WellbeingApp {
    snapshot: Arc<Mutex<TrackerSnapshot>>,
    control: Arc<TrackerControl>,
    tray: Option<TrayState>,
    storage: Option<Storage>,
    prefs: WidgetPrefs,
    demo_mode: bool,
    details_open: bool,
    active_tab: DetailsTab,
    visible: bool,
    always_on_top: bool,
    locked: bool,
    paused: bool,
    autostart: bool,
    theme_kind: ThemeKind,
    desktop_attached: bool,
    break_snoozed_until: Option<Instant>,
    pos_dirty_since: Option<Instant>,
    tray_sync_at: Instant,
    history: HistoryCache,
    ignored_apps: Vec<String>,
    confirm_clear_until: Option<Instant>,
    status_banner: Option<StatusBanner>,
}

struct AppConfig {
    demo_mode: bool,
    open_details: bool,
    initial_tab: DetailsTab,
}

impl WellbeingApp {
    fn new(
        snapshot: Arc<Mutex<TrackerSnapshot>>,
        control: Arc<TrackerControl>,
        tray: Option<TrayState>,
        storage: Option<Storage>,
        prefs: WidgetPrefs,
        cfg: AppConfig,
    ) -> Self {
        let theme_kind = ThemeKind::from_label(&prefs.theme);
        let today = Local::now().date_naive();
        let paused = prefs.tracking_paused;
        let ignored_apps = storage
            .as_ref()
            .and_then(|s| s.list_ignored_apps().ok())
            .unwrap_or_default();

        let mut app = Self {
            snapshot,
            control,
            tray,
            storage,
            details_open: cfg.open_details,
            active_tab: cfg.initial_tab,
            visible: true,
            always_on_top: prefs.always_on_top,
            locked: prefs.locked,
            paused,
            autostart: autostart::is_autostart_enabled(),
            theme_kind,
            desktop_attached: false,
            break_snoozed_until: None,
            pos_dirty_since: None,
            tray_sync_at: Instant::now() - Duration::from_secs(10),
            history: HistoryCache {
                selected_date: today,
                earliest_date: None,
                screen: DailySummary::default(),
                audio: DailySummary::default(),
                weekly: Vec::new(),
                last_refresh: Instant::now() - Duration::from_secs(60),
            },
            ignored_apps,
            confirm_clear_until: None,
            status_banner: None,
            prefs,
            demo_mode: cfg.demo_mode,
        };
        app.reload_history();
        app
    }

    fn set_banner(&mut self, text: impl Into<String>, is_error: bool) {
        self.status_banner = Some(StatusBanner {
            text: text.into(),
            is_error,
            created_at: Instant::now(),
        });
    }

    fn persist_prefs(&mut self) {
        self.prefs.locked = self.locked;
        self.prefs.always_on_top = self.always_on_top;
        self.prefs.theme = self.theme_kind.label().to_string();
        self.prefs.idle_threshold_secs = self.control.idle_threshold_secs.load(Ordering::Relaxed);
        self.prefs.tracking_paused = self.paused;
        if let Some(storage) = &self.storage
            && let Err(err) = storage.save_prefs(&self.prefs)
        {
            self.set_banner(format!("Failed to save preferences: {err}"), true);
        }
    }

    fn reload_history(&mut self) {
        let Some(storage) = &self.storage else {
            return;
        };
        let date_str = self.history.selected_date.format("%Y-%m-%d").to_string();
        self.history.earliest_date = storage.get_earliest_date().unwrap_or(None);
        self.history.screen = storage.get_daily_summary(&date_str).unwrap_or_default();
        self.history.audio = storage
            .get_daily_audio_summary(&date_str)
            .unwrap_or_default();
        self.history.weekly = storage
            .get_weekly_totals(self.history.selected_date)
            .unwrap_or_default();
        self.history.last_refresh = Instant::now();
    }

    fn reload_demo_snapshot(&mut self) {
        if !self.demo_mode {
            return;
        }
        let Some(storage) = &self.storage else {
            return;
        };
        let today = today_date_str();
        let today_summary = storage.get_daily_summary(&today).unwrap_or_default();
        let audio_summary = storage.get_daily_audio_summary(&today).unwrap_or_default();
        let weekly_totals = storage
            .get_weekly_totals(Local::now().date_naive())
            .unwrap_or_default();

        if let Ok(mut guard) = self.snapshot.lock() {
            guard.today_summary = today_summary;
            guard.audio_summary = audio_summary;
            guard.weekly_totals = weekly_totals;
        }
    }

    fn refresh_ignored_apps(&mut self) {
        if let Some(storage) = &self.storage {
            self.ignored_apps = storage.list_ignored_apps().unwrap_or_default();
        }
        self.control.refresh_now.store(true, Ordering::Relaxed);
        self.reload_demo_snapshot();
        self.reload_history();
    }

    fn open_details(&mut self, ctx: &egui::Context, tab: DetailsTab) {
        self.details_open = true;
        self.active_tab = tab;
        if tab == DetailsTab::History {
            self.reload_history();
        }
        ctx.send_viewport_cmd_to(
            ViewportId::from_hash_of("wellbeing_details"),
            ViewportCommand::Focus,
        );
    }

    fn set_visible(&mut self, ctx: &egui::Context, visible: bool) {
        self.visible = visible;
        ctx.send_viewport_cmd(ViewportCommand::Visible(visible));
        if visible {
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
    }

    fn toggle_paused(&mut self) {
        self.paused = !self.paused;
        self.control.paused.store(self.paused, Ordering::Relaxed);
        if self.paused {
            self.set_banner(
                "Tracking paused. Resume anytime from the widget or tray.",
                false,
            );
        } else {
            self.set_banner("Tracking resumed.", false);
        }
        self.persist_prefs();
    }

    fn reset_stretch(&mut self) {
        self.break_snoozed_until = None;
        self.control.reset_stretch.store(true, Ordering::Relaxed);
        if self.demo_mode
            && let Ok(mut guard) = self.snapshot.lock()
        {
            guard.stretch_seconds = 0;
        }
    }

    fn reset_widget_position(&mut self, ctx: &egui::Context) {
        let (x, y) = tracker::default_widget_position(WIDGET_SIZE[0], WIDGET_SIZE[1]);
        self.prefs.pos_x = Some(x);
        self.prefs.pos_y = Some(y);
        self.pos_dirty_since = None;
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(x, y)));
        self.set_visible(ctx, true);
        self.persist_prefs();
        self.set_banner("Widget moved back to primary display corner.", false);
    }

    fn export_csv_file(&mut self) {
        let Some(storage) = &self.storage else {
            self.set_banner("Storage is unavailable.", true);
            return;
        };

        let target_dir = directories::UserDirs::new()
            .and_then(|u| u.download_dir().map(Path::to_path_buf))
            .unwrap_or_else(Storage::default_data_dir);
        let filename = format!("screensense-export-{}.csv", today_date_str());
        let out_path = target_dir.join(filename);

        match storage.export_csv().and_then(|csv| {
            std::fs::write(&out_path, csv)
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
        }) {
            Ok(()) => self.set_banner(format!("Exported CSV to {}", out_path.display()), false),
            Err(err) => self.set_banner(format!("CSV export failed: {err}"), true),
        }
    }

    fn open_data_folder(&mut self) {
        let dir = Storage::default_data_dir();
        if let Err(err) = std::fs::create_dir_all(&dir) {
            self.set_banner(format!("Could not prepare data folder: {err}"), true);
            return;
        }
        if let Err(err) = std::process::Command::new("explorer.exe").arg(&dir).spawn() {
            self.set_banner(format!("Could not open Explorer: {err}"), true);
        }
    }

    fn handle_tray_events(&mut self, ctx: &egui::Context, data: &TrackerSnapshot) {
        if self.tray_sync_at.elapsed() >= Duration::from_secs(5) {
            if let Some(tray) = &self.tray {
                let state = if self.paused {
                    "Paused".to_string()
                } else {
                    format!(
                        "{} today",
                        format_duration(data.today_summary.total_seconds)
                    )
                };
                tray.update_status(&format!("ScreenSense — {state}"), self.paused);
            }
            self.tray_sync_at = Instant::now();
        }

        let actions = match &self.tray {
            Some(tray) => tray.poll_actions(),
            None => return,
        };

        for action in actions {
            match action {
                TrayAction::ToggleVisible => {
                    let next = !self.visible;
                    self.set_visible(ctx, next);
                }
                TrayAction::OpenDetails => self.open_details(ctx, DetailsTab::Today),
                TrayAction::TogglePaused => self.toggle_paused(),
                TrayAction::ResetStretch => self.reset_stretch(),
                TrayAction::ResetPosition => self.reset_widget_position(ctx),
                TrayAction::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
            }
        }
    }

    fn is_break_due(&self, data: &TrackerSnapshot) -> bool {
        let interval = self.prefs.break_interval_secs;
        if interval == 0 || self.paused || data.is_idle {
            return false;
        }
        if let Some(until) = self.break_snoozed_until
            && Instant::now() < until
        {
            return false;
        }
        data.stretch_seconds >= interval
    }

    fn render_widget_context_menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if ui.button("Open Insights").clicked() {
            self.open_details(ctx, DetailsTab::Today);
            ui.close();
        }
        if ui
            .button(if self.paused {
                "Resume Tracking"
            } else {
                "Pause Tracking"
            })
            .clicked()
        {
            self.toggle_paused();
            ui.close();
        }
        if ui.button("Reset Eye-Break Timer").clicked() {
            self.reset_stretch();
            ui.close();
        }
        ui.separator();
        if ui
            .button(if self.locked {
                "Unlock Position"
            } else {
                "Lock Position"
            })
            .clicked()
        {
            self.locked = !self.locked;
            self.persist_prefs();
            ui.close();
        }
        if ui.button("Reset Position").clicked() {
            self.reset_widget_position(ctx);
            ui.close();
        }
        if ui.button("Hide to Tray").clicked() {
            self.set_visible(ctx, false);
            ui.close();
        }
        ui.separator();
        if ui.button("Quit ScreenSense").clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            ui.close();
        }
    }

    fn render_details_window(&mut self, ctx: &egui::Context, data: &TrackerSnapshot) {
        if !self.details_open {
            return;
        }

        let root_ctx = ctx.clone();
        let theme = self.theme_kind.colors();
        let details_id = ViewportId::from_hash_of("wellbeing_details");
        let builder = ViewportBuilder::default()
            .with_title("ScreenSense — Insights")
            .with_icon(app_icon_data())
            .with_inner_size(DETAILS_SIZE)
            .with_min_inner_size([430.0, 520.0])
            .with_decorations(true)
            .with_window_level(WindowLevel::Normal);

        ctx.show_viewport_immediate(details_id, builder, |details_ctx, _class| {
            apply_theme_visuals(details_ctx, &theme);

            if details_ctx.input(|i| i.viewport().close_requested()) {
                self.details_open = false;
            }

            if self.active_tab == DetailsTab::History
                && self.history.last_refresh.elapsed() >= Duration::from_secs(5)
            {
                self.reload_history();
            }

            egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(theme.bg)
                        .inner_margin(Margin::same(16)),
                )
                .show(details_ctx, |ui| {
                    // Header + segmented navigation
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("ScreenSense")
                                    .size(16.0)
                                    .strong()
                                    .color(theme.text_primary),
                            );
                            let subtitle = if self.demo_mode {
                                "Sample preview · Local SQLite"
                            } else if self.paused {
                                "Tracking paused"
                            } else {
                                "Private & 100% local on this PC"
                            };
                            ui.label(RichText::new(subtitle).size(11.0).color(theme.muted));
                        });

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            egui::Frame::NONE
                                .fill(theme.surface)
                                .stroke(Stroke::new(1.0, theme.border))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(4, 3))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        for (tab, label) in [
                                            (DetailsTab::Settings, "Settings"),
                                            (DetailsTab::History, "History"),
                                            (DetailsTab::Today, "Today"),
                                        ] {
                                            let selected = self.active_tab == tab;
                                            let btn = egui::Button::new(
                                                RichText::new(label).size(12.0).color(
                                                    if selected {
                                                        Color32::WHITE
                                                    } else {
                                                        theme.muted
                                                    },
                                                ),
                                            )
                                            .fill(if selected {
                                                theme.accent
                                            } else {
                                                Color32::TRANSPARENT
                                            })
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(7));
                                            if ui.add(btn).clicked() {
                                                self.active_tab = tab;
                                                if tab == DetailsTab::History {
                                                    self.reload_history();
                                                }
                                            }
                                        }
                                    });
                                });
                        });
                    });

                    ui.add_space(12.0);

                    if let Some(banner) = &self.status_banner
                        && banner.created_at.elapsed() < Duration::from_secs(8)
                    {
                        let border = if banner.is_error {
                            theme.danger
                        } else {
                            theme.active_dot
                        };
                        egui::Frame::NONE
                            .fill(theme.surface)
                            .stroke(Stroke::new(1.0, border))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new(&banner.text)
                                        .size(11.5)
                                        .color(theme.text_primary),
                                );
                            });
                        ui.add_space(8.0);
                    }

                    ScrollArea::vertical().show(ui, |ui| match self.active_tab {
                        DetailsTab::Today => self.render_today_tab(ui, data, &theme),
                        DetailsTab::History => self.render_history_tab(ui, &theme),
                        DetailsTab::Settings => self.render_settings_tab(ui, &root_ctx, &theme),
                    });
                });
        });
    }

    fn render_today_tab(&mut self, ui: &mut egui::Ui, data: &TrackerSnapshot, theme: &Theme) {
        let total = data.today_summary.total_seconds;
        let audio_total = data.audio_summary.total_seconds;

        // 3 KPI summary cards
        ui.columns(3, |cols| {
            summary_card(
                &mut cols[0],
                "SCREEN TIME",
                &format_duration_words(total),
                theme.text_primary,
                theme,
            );
            let stretch_label = if self.paused {
                "Paused".to_string()
            } else if data.is_idle {
                "Idle".to_string()
            } else {
                format_duration_words(data.stretch_seconds as i64)
            };
            summary_card(
                &mut cols[1],
                "CURRENT STRETCH",
                &stretch_label,
                if self.is_break_due(data) {
                    theme.amber
                } else {
                    theme.active_dot
                },
                theme,
            );
            summary_card(
                &mut cols[2],
                "BACKGROUND AUDIO",
                &format_duration_words(audio_total),
                theme.audio_accent,
                theme,
            );
        });

        // Daily goal bar
        if self.prefs.daily_goal_secs > 0 {
            ui.add_space(10.0);
            let goal = self.prefs.daily_goal_secs;
            let ratio = (total as f32 / goal as f32).clamp(0.0, 1.0);
            let pct = ((total as f32 / goal as f32) * 100.0).round() as i64;
            let bar_color = if total >= goal {
                theme.amber
            } else {
                theme.active_dot
            };

            card_frame(theme).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Daily Screen Goal")
                            .size(12.5)
                            .strong()
                            .color(theme.text_primary),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let status = if total >= goal {
                            format!(
                                "{} / {} ({}% · limit reached)",
                                format_duration(total),
                                format_duration(goal),
                                pct
                            )
                        } else {
                            format!(
                                "{} / {} ({}% · {} left)",
                                format_duration(total),
                                format_duration(goal),
                                pct,
                                format_duration(goal - total)
                            )
                        };
                        ui.label(RichText::new(status).size(11.5).color(theme.muted));
                    });
                });
                ui.add_space(6.0);
                draw_progress_bar(ui, ratio, bar_color, theme);
            });
        }

        ui.add_space(10.0);

        // Applications breakdown with inline Ignore action
        let mut app_to_ignore: Option<String> = None;
        card_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Applications")
                        .size(13.0)
                        .strong()
                        .color(theme.text_primary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{} tracked", data.today_summary.apps.len()))
                            .size(11.0)
                            .color(theme.muted),
                    );
                });
            });
            ui.add_space(8.0);

            let denom = total.max(1) as f32;
            if data.today_summary.apps.is_empty() {
                ui.label(
                    RichText::new("No active app usage recorded yet today.")
                        .size(12.0)
                        .color(theme.muted),
                );
            } else {
                for (idx, app) in data.today_summary.apps.iter().enumerate() {
                    let color = if idx < 5 {
                        theme.palette[idx]
                    } else {
                        theme.other_color
                    };
                    let ratio = (app.seconds as f32 / denom).clamp(0.0, 1.0);
                    let pct = (ratio * 100.0).round() as i32;

                    ui.horizontal(|ui| {
                        let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                        ui.painter().circle_filled(dot_r.center(), 3.5, color);
                        ui.label(
                            RichText::new(&app.app_name)
                                .size(12.5)
                                .color(theme.text_primary),
                        )
                        .on_hover_text(&app.exe_name);

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let ignore_btn =
                                egui::Button::new(RichText::new("×").size(12.0).color(theme.muted))
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE);
                            if ui
                                .add(ignore_btn)
                                .on_hover_text(format!("Ignore {} from tracking", app.app_name))
                                .clicked()
                            {
                                app_to_ignore = Some(app.exe_name.clone());
                            }
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}%",
                                    format_duration(app.seconds),
                                    pct
                                ))
                                .size(11.5)
                                .color(theme.muted),
                            );
                        });
                    });
                    draw_progress_bar(ui, ratio, color, theme);
                    ui.add_space(4.0);
                }
            }
        });

        if let Some(exe) = app_to_ignore {
            if let Some(storage) = &self.storage {
                let _ = storage.ignore_app(&exe);
                self.set_banner(
                    format!("Ignored {exe}. Restore anytime in Settings."),
                    false,
                );
            }
            self.refresh_ignored_apps();
        }

        ui.add_space(10.0);

        // Background audio breakdown
        card_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Music & Background Audio")
                        .size(13.0)
                        .strong()
                        .color(theme.text_primary),
                );
                if !data.playing_now.is_empty() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("♫ {}", data.playing_now.join(", ")))
                                .size(11.5)
                                .color(theme.audio_accent),
                        );
                    });
                }
            });
            ui.add_space(8.0);

            let denom = audio_total.max(1) as f32;
            if data.audio_summary.apps.is_empty() {
                ui.label(
                    RichText::new("No background audio detected today.")
                        .size(12.0)
                        .color(theme.muted),
                );
            } else {
                for app in &data.audio_summary.apps {
                    let ratio = (app.seconds as f32 / denom).clamp(0.0, 1.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&app.app_name)
                                .size(12.5)
                                .color(theme.text_primary),
                        )
                        .on_hover_text(&app.exe_name);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format_duration(app.seconds))
                                    .size(11.5)
                                    .color(theme.muted),
                            );
                        });
                    });
                    draw_progress_bar(ui, ratio, theme.audio_accent, theme);
                    ui.add_space(6.0);
                }
            }
        });
    }

    fn render_history_tab(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let today = Local::now().date_naive();
        let selected = self.history.selected_date;
        let can_next = selected < today;
        let can_prev = self
            .history
            .earliest_date
            .map(|min_d| selected > min_d)
            .unwrap_or(true);

        // Date switcher card
        card_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(can_prev, egui::Button::new("‹ Prev"))
                    .clicked()
                {
                    self.history.selected_date = selected - ChronoDuration::days(1);
                    self.reload_history();
                }

                let date_label = if selected == today {
                    format!("{} · Today", selected.format("%a, %b %d"))
                } else {
                    selected.format("%a, %b %d, %Y").to_string()
                };
                ui.add_space(8.0);
                ui.label(
                    RichText::new(date_label)
                        .size(13.5)
                        .strong()
                        .color(theme.text_primary),
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if selected != today && ui.button("Today").clicked() {
                        self.history.selected_date = today;
                        self.reload_history();
                    }
                    if ui
                        .add_enabled(can_next, egui::Button::new("Next ›"))
                        .clicked()
                    {
                        self.history.selected_date = selected + ChronoDuration::days(1);
                        self.reload_history();
                    }
                });
            });
        });

        ui.add_space(10.0);

        // 7-day trend card
        let week_sum: i64 = self.history.weekly.iter().map(|d| d.screen_seconds).sum();
        let active_days = self
            .history
            .weekly
            .iter()
            .filter(|d| d.screen_seconds > 0)
            .count()
            .max(1) as i64;
        let selected_str = selected.format("%Y-%m-%d").to_string();

        card_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("7-Day Window")
                        .size(13.0)
                        .strong()
                        .color(theme.text_primary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Total {} · Avg {}/day",
                            format_duration(week_sum),
                            format_duration(week_sum / active_days)
                        ))
                        .size(11.0)
                        .color(theme.muted),
                    );
                });
            });
            ui.add_space(10.0);
            draw_weekly_chart(ui, &self.history.weekly, &selected_str, theme);
        });

        ui.add_space(10.0);

        // Data ownership actions (placed above Day Breakdown so Export CSV is always visible)
        card_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Your Data")
                        .size(12.5)
                        .strong()
                        .color(theme.text_primary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let confirming = self
                        .confirm_clear_until
                        .map(|t| Instant::now() < t)
                        .unwrap_or(false);
                    if confirming {
                        let confirm_btn =
                            egui::Button::new(RichText::new("Confirm Clear").color(Color32::WHITE))
                                .fill(theme.danger);
                        if ui.add(confirm_btn).clicked() {
                            self.confirm_clear_until = None;
                            if let Some(storage) = &self.storage {
                                match storage.clear_usage_history() {
                                    Ok(()) => {
                                        self.control.refresh_now.store(true, Ordering::Relaxed);
                                        self.reload_demo_snapshot();
                                        self.reload_history();
                                        self.set_banner("Usage history cleared.", false);
                                    }
                                    Err(err) => {
                                        self.set_banner(format!("Clear failed: {err}"), true)
                                    }
                                }
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirm_clear_until = None;
                        }
                    } else if ui.button("Clear History").clicked() {
                        self.confirm_clear_until = Some(Instant::now() + Duration::from_secs(5));
                    }
                    if ui.button("Open Data Folder").clicked() {
                        self.open_data_folder();
                    }
                    if ui.button("Export CSV").clicked() {
                        self.export_csv_file();
                    }
                });
            });
        });

        ui.add_space(10.0);

        // Selected day breakdown
        card_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Day Breakdown")
                        .size(13.0)
                        .strong()
                        .color(theme.text_primary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Screen {} · Audio {}",
                            format_duration(self.history.screen.total_seconds),
                            format_duration(self.history.audio.total_seconds)
                        ))
                        .size(11.5)
                        .color(theme.muted),
                    );
                });
            });
            ui.add_space(8.0);

            if self.history.screen.apps.is_empty() {
                ui.label(
                    RichText::new("No usage logged on this date.")
                        .size(12.0)
                        .color(theme.muted),
                );
            } else {
                let denom = self.history.screen.total_seconds.max(1) as f32;
                for (idx, app) in self.history.screen.apps.iter().enumerate() {
                    let color = if idx < 5 {
                        theme.palette[idx]
                    } else {
                        theme.other_color
                    };
                    let ratio = (app.seconds as f32 / denom).clamp(0.0, 1.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&app.app_name)
                                .size(12.0)
                                .color(theme.text_primary),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format_duration(app.seconds))
                                    .size(11.5)
                                    .color(theme.muted),
                            );
                        });
                    });
                    draw_progress_bar(ui, ratio, color, theme);
                    ui.add_space(4.0);
                }
            }
        });
    }

    fn render_settings_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, theme: &Theme) {
        // Appearance
        card_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("Theme")
                    .size(13.0)
                    .strong()
                    .color(theme.text_primary),
            );
            ui.add_space(8.0);
            ui.columns(ThemeKind::ALL.len(), |cols| {
                for (idx, kind) in ThemeKind::ALL.iter().copied().enumerate() {
                    let colors = kind.colors();
                    let selected = self.theme_kind == kind;
                    let stroke = if selected {
                        Stroke::new(2.0, theme.accent)
                    } else {
                        Stroke::new(1.0, theme.border)
                    };
                    let resp = egui::Frame::NONE
                        .fill(colors.surface)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(10))
                        .show(&mut cols[idx], |ui| {
                            ui.vertical_centered(|ui| {
                                ui.horizontal(|ui| {
                                    for c in [colors.accent, colors.audio_accent, colors.active_dot]
                                    {
                                        let (r, _) = ui
                                            .allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                        ui.painter().circle_filled(r.center(), 4.0, c);
                                    }
                                });
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(kind.label())
                                        .size(11.5)
                                        .strong()
                                        .color(colors.text_primary),
                                );
                            });
                        })
                        .response
                        .interact(Sense::click());
                    if resp.clicked() {
                        self.theme_kind = kind;
                        self.persist_prefs();
                    }
                }
            });
        });

        ui.add_space(10.0);

        // Wellbeing & Tracking thresholds
        card_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("Wellbeing & Tracking")
                    .size(13.0)
                    .strong()
                    .color(theme.text_primary),
            );
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Daily screen goal:")
                        .size(12.0)
                        .color(theme.muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for &(secs, label) in &[
                        (8 * 3600, "8h"),
                        (6 * 3600, "6h"),
                        (4 * 3600, "4h"),
                        (0, "Off"),
                    ] {
                        let selected = self.prefs.daily_goal_secs == secs;
                        if ui.selectable_label(selected, label).clicked() {
                            self.prefs.daily_goal_secs = secs;
                            self.persist_prefs();
                        }
                    }
                });
            });

            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Eye-break nudge (20-20-20):")
                        .size(12.0)
                        .color(theme.muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for &(secs, label) in &[(3600, "60m"), (2700, "45m"), (1200, "20m"), (0, "Off")]
                    {
                        let selected = self.prefs.break_interval_secs == secs;
                        if ui.selectable_label(selected, label).clicked() {
                            self.prefs.break_interval_secs = secs;
                            self.break_snoozed_until = None;
                            self.persist_prefs();
                        }
                    }
                });
            });

            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Pause when idle:")
                        .size(12.0)
                        .color(theme.muted),
                );
                let current_thresh = self.control.idle_threshold_secs.load(Ordering::Relaxed);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for &(secs, label) in &[(300, "5m"), (120, "2m"), (60, "1m")] {
                        let selected = current_thresh == secs;
                        if ui.selectable_label(selected, label).clicked() {
                            self.control
                                .idle_threshold_secs
                                .store(secs, Ordering::Relaxed);
                            self.persist_prefs();
                        }
                    }
                });
            });
        });

        ui.add_space(10.0);

        // Window & System
        card_frame(theme).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("Widget & System")
                    .size(13.0)
                    .strong()
                    .color(theme.text_primary),
            );
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                if ui
                    .checkbox(&mut self.always_on_top, "Pin widget on top")
                    .changed()
                {
                    let level = if self.always_on_top {
                        WindowLevel::AlwaysOnTop
                    } else {
                        WindowLevel::AlwaysOnBottom
                    };
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::WindowLevel(level));
                    tracker::attach_widget_to_desktop(WIDGET_TITLE, self.always_on_top);
                    self.persist_prefs();
                }

                if ui.checkbox(&mut self.locked, "Lock position").changed() {
                    self.persist_prefs();
                }

                if ui
                    .checkbox(&mut self.autostart, "Start with Windows")
                    .changed()
                {
                    match autostart::set_autostart_enabled(self.autostart) {
                        Ok(()) => {
                            let msg = if self.autostart {
                                "ScreenSense will start automatically on sign-in."
                            } else {
                                "Startup entry removed."
                            };
                            self.set_banner(msg, false);
                        }
                        Err(err) => {
                            self.set_banner(err, true);
                            self.autostart = autostart::is_autostart_enabled();
                        }
                    }
                }
            });

            ui.add_space(8.0);

            ui.horizontal(|ui| {
                if ui
                    .button(if self.paused {
                        "Resume Tracking"
                    } else {
                        "Pause Tracking"
                    })
                    .clicked()
                {
                    self.toggle_paused();
                }
                if ui.button("Reset Widget Position").clicked() {
                    self.reset_widget_position(ctx);
                }
            });
        });

        // Ignored Apps
        if !self.ignored_apps.is_empty() {
            ui.add_space(10.0);
            let mut to_restore: Option<String> = None;
            card_frame(theme).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Ignored Apps")
                        .size(13.0)
                        .strong()
                        .color(theme.text_primary),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for exe in &self.ignored_apps {
                        if ui.button(format!("{exe}  ✕")).clicked() {
                            to_restore = Some(exe.clone());
                        }
                    }
                });
            });
            if let Some(exe) = to_restore {
                if let Some(storage) = &self.storage {
                    let _ = storage.unignore_app(&exe);
                    self.set_banner(format!("Restored {exe} to tracking."), false);
                }
                self.refresh_ignored_apps();
            }
        }

        ui.add_space(10.0);
        ui.label(
            RichText::new(format!(
                "ScreenSense v{} · Local SQLite: {}",
                env!("CARGO_PKG_VERSION"),
                if self.demo_mode {
                    "in-memory demo"
                } else {
                    "%LOCALAPPDATA%\\screensense\\usage.db"
                }
            ))
            .size(11.0)
            .color(theme.muted),
        );
    }
}

fn card_frame(theme: &Theme) -> egui::Frame {
    egui::Frame::NONE
        .fill(theme.surface)
        .stroke(Stroke::new(1.0, theme.border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(14))
}

fn summary_card(ui: &mut egui::Ui, title: &str, value: &str, value_color: Color32, theme: &Theme) {
    card_frame(theme).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).size(10.0).color(theme.muted));
        ui.add_space(4.0);
        ui.label(RichText::new(value).size(17.5).strong().color(value_color));
    });
}

fn draw_progress_bar(ui: &mut egui::Ui, ratio: f32, fill_color: Color32, theme: &Theme) {
    let (bar_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.0), Sense::hover());
    ui.painter()
        .rect_filled(bar_rect, CornerRadius::same(3), theme.track_ring);
    let mut fill_rect = bar_rect;
    fill_rect.set_width((bar_rect.width() * ratio).max(if ratio > 0.0 { 3.0 } else { 0.0 }));
    ui.painter()
        .rect_filled(fill_rect, CornerRadius::same(3), fill_color);
}

impl eframe::App for WellbeingApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let theme = self.theme_kind.colors();
        apply_theme_visuals(&ctx, &theme);

        if !self.desktop_attached {
            self.desktop_attached =
                tracker::attach_widget_to_desktop(WIDGET_TITLE, self.always_on_top);
        }

        if ctx.input(|i| i.viewport().minimized == Some(true)) {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        }

        // Debounced widget position persistence (no per-frame SQLite fsync during drag).
        if let Some(outer) = ctx.input(|i| i.viewport().outer_rect) {
            let pos = outer.min;
            if pos.x > -10000.0 && pos.y > -10000.0 {
                let moved = match (self.prefs.pos_x, self.prefs.pos_y) {
                    (Some(px), Some(py)) => (px - pos.x).abs() > 1.5 || (py - pos.y).abs() > 1.5,
                    _ => true,
                };
                if moved {
                    self.prefs.pos_x = Some(pos.x);
                    self.prefs.pos_y = Some(pos.y);
                    self.pos_dirty_since = Some(Instant::now());
                }
            }
        }
        if let Some(dirty_at) = self.pos_dirty_since
            && dirty_at.elapsed() >= Duration::from_millis(500)
        {
            self.pos_dirty_since = None;
            self.persist_prefs();
        }

        let data = self.snapshot.lock().map(|s| s.clone()).unwrap_or_default();

        self.handle_tray_events(&ctx, &data);
        ctx.request_repaint_after(Duration::from_secs(1));

        self.render_details_window(&ctx, &data);

        let outer_frame = egui::Frame::NONE
            .fill(theme.bg)
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(CornerRadius::same(22))
            .inner_margin(Margin::same(14));

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let panel_resp = outer_frame
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());

                        // Header bar: live status pill + Pause / Lock / Insights pills
                        let mut pause_clicked = false;
                        let mut lock_clicked = false;
                        let mut insights_clicked = false;
                        let mut right_edge = f32::MAX;

                        let header_rect = ui
                            .horizontal(|ui| {
                                let status_color = if self.paused || data.is_idle {
                                    theme.amber
                                } else {
                                    theme.active_dot
                                };
                                let status_label = if self.paused {
                                    "Paused".to_string()
                                } else if data.is_idle {
                                    format!("Idle · {}s", data.idle_seconds)
                                } else if let Some(app) = &data.current_app {
                                    if data.stretch_seconds >= 60 {
                                        format!(
                                            "{} · {}m",
                                            truncate_label(app, 14),
                                            data.stretch_seconds / 60
                                        )
                                    } else {
                                        truncate_label(app, 18)
                                    }
                                } else {
                                    "Active".to_string()
                                };

                                egui::Frame::NONE
                                    .fill(theme.surface)
                                    .stroke(Stroke::new(1.0, theme.border))
                                    .corner_radius(CornerRadius::same(12))
                                    .inner_margin(Margin::symmetric(8, 4))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let (dot_rect, _) = ui.allocate_exact_size(
                                                Vec2::splat(8.0),
                                                Sense::hover(),
                                            );
                                            ui.painter().circle_filled(
                                                dot_rect.center(),
                                                3.5,
                                                status_color,
                                            );
                                            ui.label(
                                                RichText::new(status_label)
                                                    .size(11.0)
                                                    .color(theme.text_primary),
                                            );
                                        });
                                    });

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let insights_btn = egui::Button::new(
                                        RichText::new("Insights ↗")
                                            .size(10.5)
                                            .strong()
                                            .color(theme.accent),
                                    )
                                    .fill(theme.surface)
                                    .stroke(Stroke::new(1.0, theme.border))
                                    .corner_radius(CornerRadius::same(10));
                                    let ins_resp = ui
                                        .add(insights_btn)
                                        .on_hover_text("Open activity insights & settings");
                                    right_edge = right_edge.min(ins_resp.rect.min.x);
                                    if ins_resp.clicked() {
                                        insights_clicked = true;
                                    }

                                    let (lock_label, lock_color) = if self.locked {
                                        ("Locked", theme.amber)
                                    } else {
                                        ("Move", theme.muted)
                                    };
                                    let lock_btn = egui::Button::new(
                                        RichText::new(lock_label).size(10.5).color(lock_color),
                                    )
                                    .fill(theme.surface)
                                    .stroke(Stroke::new(1.0, theme.border))
                                    .corner_radius(CornerRadius::same(10));
                                    let lock_resp =
                                        ui.add(lock_btn).on_hover_text(if self.locked {
                                            "Unlock widget position"
                                        } else {
                                            "Lock widget in place"
                                        });
                                    right_edge = right_edge.min(lock_resp.rect.min.x);
                                    if lock_resp.clicked() {
                                        lock_clicked = true;
                                    }

                                    let pause_btn = egui::Button::new(
                                        RichText::new(if self.paused { "Resume" } else { "Pause" })
                                            .size(10.5)
                                            .color(if self.paused {
                                                theme.amber
                                            } else {
                                                theme.muted
                                            }),
                                    )
                                    .fill(theme.surface)
                                    .stroke(Stroke::new(1.0, theme.border))
                                    .corner_radius(CornerRadius::same(10));
                                    let pause_resp =
                                        ui.add(pause_btn).on_hover_text(if self.paused {
                                            "Resume tracking"
                                        } else {
                                            "Pause tracking"
                                        });
                                    right_edge = right_edge.min(pause_resp.rect.min.x);
                                    if pause_resp.clicked() {
                                        pause_clicked = true;
                                    }
                                });
                            })
                            .response
                            .rect;

                        if pause_clicked {
                            self.toggle_paused();
                        }
                        if lock_clicked {
                            self.locked = !self.locked;
                            self.persist_prefs();
                        }
                        if insights_clicked {
                            self.open_details(&ctx, DetailsTab::Today);
                        }

                        if !self.locked {
                            let mut drag_rect = header_rect;
                            drag_rect.max.x = (right_edge - 4.0).max(drag_rect.min.x);
                            let drag_resp = ui.interact(
                                drag_rect,
                                ui.scope_id().with("header_drag"),
                                Sense::drag(),
                            );
                            if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                            }
                        }

                        ui.add_space(10.0);

                        // Center split: Segmented ring + top apps legend card
                        let slices = build_donut_slices(&data.today_summary.apps, &theme);
                        let body_resp = ui
                            .scope(|ui| {
                                ui.horizontal(|ui| {
                                    draw_donut_widget(
                                        ui,
                                        data.today_summary.total_seconds,
                                        self.prefs.daily_goal_secs,
                                        &slices,
                                        &theme,
                                    );

                                    ui.add_space(6.0);

                                    egui::Frame::NONE
                                        .fill(theme.surface)
                                        .stroke(Stroke::new(1.0, theme.border))
                                        .corner_radius(CornerRadius::same(14))
                                        .inner_margin(Margin::symmetric(10, 9))
                                        .show(ui, |ui| {
                                            ui.set_min_width(ui.available_width());
                                            ui.set_min_height(126.0);

                                            ui.vertical(|ui| {
                                                if slices.is_empty() {
                                                    ui.label(
                                                        RichText::new(
                                                            "Ready — tracking foreground app",
                                                        )
                                                        .size(11.5)
                                                        .color(theme.muted),
                                                    );
                                                } else {
                                                    for slice in &slices {
                                                        ui.horizontal(|ui| {
                                                            let (dot_r, _) = ui
                                                                .allocate_exact_size(
                                                                    Vec2::splat(8.0),
                                                                    Sense::hover(),
                                                                );
                                                            ui.painter().circle_filled(
                                                                dot_r.center(),
                                                                3.5,
                                                                slice.color,
                                                            );
                                                            ui.label(
                                                                RichText::new(truncate_label(
                                                                    &slice.label,
                                                                    17,
                                                                ))
                                                                .size(11.5)
                                                                .color(theme.text_primary),
                                                            );
                                                            ui.with_layout(
                                                                Layout::right_to_left(
                                                                    Align::Center,
                                                                ),
                                                                |ui| {
                                                                    ui.label(
                                                                        RichText::new(
                                                                            format_duration(
                                                                                slice.seconds,
                                                                            ),
                                                                        )
                                                                        .size(10.5)
                                                                        .color(theme.muted),
                                                                    );
                                                                },
                                                            );
                                                        });
                                                        ui.add_space(3.0);
                                                    }
                                                }
                                            });
                                        });
                                });
                            })
                            .response;

                        let body_interact = ui.interact(
                            body_resp.rect,
                            ui.scope_id().with("widget_body_interact"),
                            if self.locked {
                                Sense::click()
                            } else {
                                Sense::click_and_drag()
                            },
                        );
                        if !self.locked
                            && body_interact.drag_started_by(egui::PointerButton::Primary)
                        {
                            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                        } else if body_interact.clicked() {
                            self.open_details(&ctx, DetailsTab::Today);
                        }

                        ui.add_space(10.0);

                        // Bottom strip: Eye-break nudge banner OR live audio + stretch pacing
                        if self.is_break_due(&data) {
                            egui::Frame::NONE
                                .fill(theme.surface)
                                .stroke(Stroke::new(1.0, theme.amber))
                                .corner_radius(CornerRadius::same(11))
                                .inner_margin(Margin::symmetric(10, 5))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Rest eyes 20s · look 20 ft away")
                                                .size(11.0)
                                                .strong()
                                                .color(theme.amber),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                let done_btn = egui::Button::new(
                                                    RichText::new("Done")
                                                        .size(10.5)
                                                        .color(theme.active_dot),
                                                )
                                                .fill(theme.surface_alt)
                                                .stroke(Stroke::new(1.0, theme.border))
                                                .corner_radius(CornerRadius::same(7));
                                                if ui.add(done_btn).clicked() {
                                                    self.reset_stretch();
                                                }

                                                let snooze_btn = egui::Button::new(
                                                    RichText::new("+5m")
                                                        .size(10.5)
                                                        .color(theme.muted),
                                                )
                                                .fill(theme.surface_alt)
                                                .stroke(Stroke::new(1.0, theme.border))
                                                .corner_radius(CornerRadius::same(7));
                                                if ui.add(snooze_btn).clicked() {
                                                    self.break_snoozed_until = Some(
                                                        Instant::now() + Duration::from_secs(300),
                                                    );
                                                }
                                            },
                                        );
                                    });
                                });
                        } else {
                            ui.horizontal(|ui| {
                                if !data.playing_now.is_empty() {
                                    egui::Frame::NONE
                                        .fill(theme.surface)
                                        .stroke(Stroke::new(1.0, theme.border))
                                        .corner_radius(CornerRadius::same(10))
                                        .inner_margin(Margin::symmetric(8, 3))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "♫ {}",
                                                    truncate_label(&data.playing_now[0], 18)
                                                ))
                                                .size(11.0)
                                                .color(theme.audio_accent),
                                            );
                                        });
                                } else if data.audio_summary.total_seconds > 0 {
                                    ui.label(
                                        RichText::new(format!(
                                            "♫ Audio: {}",
                                            format_duration(data.audio_summary.total_seconds)
                                        ))
                                        .size(11.0)
                                        .color(theme.muted),
                                    );
                                } else {
                                    ui.label(
                                        RichText::new("♫ Audio quiet")
                                            .size(11.0)
                                            .color(theme.muted),
                                    );
                                }

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let right_text = if self.prefs.break_interval_secs > 0 {
                                        let rem = self
                                            .prefs
                                            .break_interval_secs
                                            .saturating_sub(data.stretch_seconds);
                                        format!("Break in {}m", rem.div_ceil(60))
                                    } else {
                                        format!(
                                            "Stretch {}",
                                            format_duration(data.stretch_seconds as i64)
                                        )
                                    };
                                    ui.label(
                                        RichText::new(right_text).size(11.0).color(theme.muted),
                                    );
                                });
                            });
                        }
                    })
                    .response;

                panel_resp.context_menu(|ui| self.render_widget_context_menu(ui, &ctx));
            });
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (demo, open_details, theme_override, initial_tab_str, db_override) =
        match cli::parse_and_maybe_handle_cli(&args) {
            LaunchAction::Exit(code) => std::process::exit(code),
            LaunchAction::RunGui {
                demo,
                open_details,
                theme_override,
                initial_tab,
                db_override,
            } => (demo, open_details, theme_override, initial_tab, db_override),
        };

    let storage = if demo {
        Storage::open_in_memory()
            .and_then(|s| {
                s.seed_demo_data(Local::now().date_naive())?;
                Ok(s)
            })
            .ok()
    } else if let Some(path) = db_override.as_deref() {
        Storage::open_at(path).ok()
    } else {
        Storage::open_default().ok()
    };

    let mut prefs = storage.as_ref().map(|s| s.load_prefs()).unwrap_or_default();

    if let Some(theme_name) = theme_override {
        prefs.theme = ThemeKind::from_label(&theme_name).label().to_string();
    }

    let snapshot = Arc::new(Mutex::new(TrackerSnapshot::default()));
    if demo && let Some(s) = &storage {
        let today = today_date_str();
        let summary = s.get_daily_summary(&today).unwrap_or_default();
        let audio = s.get_daily_audio_summary(&today).unwrap_or_default();
        let weekly = s
            .get_weekly_totals(Local::now().date_naive())
            .unwrap_or_default();
        if let Ok(mut guard) = snapshot.lock() {
            guard.today_summary = summary;
            guard.audio_summary = audio;
            guard.current_app = Some("VS Code".to_string());
            guard.stretch_seconds = 1080;
            guard.playing_now = vec!["Spotify".to_string()];
            guard.weekly_totals = weekly;
        }
    }

    let control = Arc::new(TrackerControl {
        idle_threshold_secs: Arc::new(AtomicU32::new(prefs.idle_threshold_secs)),
        paused: Arc::new(AtomicBool::new(prefs.tracking_paused)),
        reset_stretch: Arc::new(AtomicBool::new(false)),
        refresh_now: Arc::new(AtomicBool::new(false)),
    });

    if !demo {
        spawn_tracker_thread(Arc::clone(&snapshot), Arc::clone(&control), db_override);
    }

    let window_level = if prefs.always_on_top {
        WindowLevel::AlwaysOnTop
    } else {
        WindowLevel::AlwaysOnBottom
    };

    let (start_x, start_y) = match (prefs.pos_x, prefs.pos_y) {
        (Some(x), Some(y)) => tracker::clamp_widget_position(x, y, WIDGET_SIZE[0], WIDGET_SIZE[1]),
        _ => tracker::default_widget_position(WIDGET_SIZE[0], WIDGET_SIZE[1]),
    };

    let viewport = ViewportBuilder::default()
        .with_title(WIDGET_TITLE)
        .with_icon(app_icon_data())
        .with_decorations(false)
        .with_transparent(true)
        .with_window_level(window_level)
        .with_inner_size(WIDGET_SIZE)
        .with_position([start_x, start_y])
        .with_resizable(false)
        .with_minimize_button(false)
        .with_maximize_button(false)
        .with_taskbar(false);

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let initial_tab = initial_tab_str
        .as_deref()
        .map(DetailsTab::from_arg)
        .unwrap_or(DetailsTab::Today);
    let initially_paused = prefs.tracking_paused;

    eframe::run_native(
        WIDGET_TITLE,
        options,
        Box::new(move |_cc| {
            let tray = if demo {
                None
            } else {
                TrayState::new(initially_paused).ok()
            };
            Ok(Box::new(WellbeingApp::new(
                snapshot,
                control,
                tray,
                storage,
                prefs,
                AppConfig {
                    demo_mode: demo,
                    open_details,
                    initial_tab,
                },
            )))
        }),
    )
}

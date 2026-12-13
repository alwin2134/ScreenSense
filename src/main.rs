#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod storage;
mod tracker;
mod tray;

use chrono::Local;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, Pos2, RichText,
    ScrollArea, Sense, Stroke, Vec2, ViewportBuilder, ViewportCommand, ViewportId, WindowLevel,
    pos2,
};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU32, Ordering},
};
use std::time::Duration;
use storage::{
    AppUsage, Storage, WidgetPrefs, format_duration, format_duration_words, today_date_str,
};
use tray::{TrayAction, TrayState};

const WIDGET_SIZE: [f32; 2] = [360.0, 248.0];
const DETAILS_SIZE: [f32; 2] = [460.0, 580.0];

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemeKind {
    Midnight,
    Emerald,
    Sunset,
    LightFrost,
}

struct Theme {
    bg: Color32,
    surface: Color32,
    border: Color32,
    text_primary: Color32,
    muted: Color32,
    accent: Color32,
    audio_accent: Color32,
    active_dot: Color32,
    amber: Color32,
    track_ring: Color32,
    palette: [Color32; 5],
    other_color: Color32,
}

impl ThemeKind {
    fn from_label(label: &str) -> Self {
        match label {
            "Emerald" => Self::Emerald,
            "Sunset" => Self::Sunset,
            "Frost" => Self::LightFrost,
            _ => Self::Midnight,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Midnight => "Midnight",
            Self::Emerald => "Emerald",
            Self::Sunset => "Sunset",
            Self::LightFrost => "Frost",
        }
    }

    fn colors(self) -> Theme {
        match self {
            Self::Midnight => Theme {
                bg: Color32::from_rgb(17, 19, 28),
                surface: Color32::from_rgb(26, 29, 42),
                border: Color32::from_rgba_unmultiplied(148, 163, 184, 38),
                text_primary: Color32::from_rgb(248, 250, 252),
                muted: Color32::from_rgb(148, 163, 184),
                accent: Color32::from_rgb(99, 179, 237),
                audio_accent: Color32::from_rgb(192, 132, 252),
                active_dot: Color32::from_rgb(52, 211, 153),
                amber: Color32::from_rgb(251, 191, 36),
                track_ring: Color32::from_rgba_unmultiplied(255, 255, 255, 16),
                palette: [
                    Color32::from_rgb(96, 165, 250),  // Sky blue
                    Color32::from_rgb(192, 132, 252), // Violet
                    Color32::from_rgb(52, 211, 153),  // Mint
                    Color32::from_rgb(251, 191, 36),  // Amber
                    Color32::from_rgb(244, 114, 182), // Pink
                ],
                other_color: Color32::from_rgb(100, 116, 139),
            },
            Self::Emerald => Theme {
                bg: Color32::from_rgb(13, 24, 22),
                surface: Color32::from_rgb(20, 36, 33),
                border: Color32::from_rgba_unmultiplied(52, 211, 153, 42),
                text_primary: Color32::from_rgb(236, 253, 245),
                muted: Color32::from_rgb(134, 179, 166),
                accent: Color32::from_rgb(52, 211, 153),
                audio_accent: Color32::from_rgb(103, 232, 249),
                active_dot: Color32::from_rgb(52, 211, 153),
                amber: Color32::from_rgb(251, 191, 36),
                track_ring: Color32::from_rgba_unmultiplied(255, 255, 255, 16),
                palette: [
                    Color32::from_rgb(52, 211, 153),  // Emerald
                    Color32::from_rgb(34, 211, 238),  // Cyan
                    Color32::from_rgb(163, 230, 53),  // Lime
                    Color32::from_rgb(251, 191, 36),  // Gold
                    Color32::from_rgb(129, 140, 248), // Indigo
                ],
                other_color: Color32::from_rgb(94, 128, 118),
            },
            Self::Sunset => Theme {
                bg: Color32::from_rgb(27, 18, 26),
                surface: Color32::from_rgb(40, 26, 38),
                border: Color32::from_rgba_unmultiplied(251, 146, 60, 42),
                text_primary: Color32::from_rgb(255, 247, 237),
                muted: Color32::from_rgb(194, 158, 174),
                accent: Color32::from_rgb(251, 146, 60),
                audio_accent: Color32::from_rgb(244, 114, 182),
                active_dot: Color32::from_rgb(74, 222, 128),
                amber: Color32::from_rgb(251, 191, 36),
                track_ring: Color32::from_rgba_unmultiplied(255, 255, 255, 16),
                palette: [
                    Color32::from_rgb(251, 146, 60),  // Coral orange
                    Color32::from_rgb(244, 114, 182), // Rose
                    Color32::from_rgb(250, 204, 21),  // Warm yellow
                    Color32::from_rgb(192, 132, 252), // Plum
                    Color32::from_rgb(56, 189, 248),  // Sky
                ],
                other_color: Color32::from_rgb(138, 110, 126),
            },
            Self::LightFrost => Theme {
                bg: Color32::from_rgb(244, 246, 250),
                surface: Color32::from_rgb(255, 255, 255),
                border: Color32::from_rgba_unmultiplied(15, 23, 42, 28),
                text_primary: Color32::from_rgb(15, 23, 42),
                muted: Color32::from_rgb(100, 116, 139),
                accent: Color32::from_rgb(37, 99, 235),
                audio_accent: Color32::from_rgb(147, 51, 234),
                active_dot: Color32::from_rgb(16, 185, 129),
                amber: Color32::from_rgb(217, 119, 6),
                track_ring: Color32::from_rgba_unmultiplied(15, 23, 42, 16),
                palette: [
                    Color32::from_rgb(59, 130, 246),  // Blue
                    Color32::from_rgb(168, 85, 247),  // Purple
                    Color32::from_rgb(16, 185, 129),  // Emerald
                    Color32::from_rgb(245, 158, 11),  // Amber
                    Color32::from_rgb(236, 72, 153),  // Pink
                ],
                other_color: Color32::from_rgb(148, 163, 184),
            },
        }
    }
}

#[derive(Clone, Default)]
struct TrackerSnapshot {
    total_seconds: i64,
    current_app: Option<String>,
    is_idle: bool,
    idle_seconds: u32,
    apps: Vec<AppUsage>,
    audio_total_seconds: i64,
    audio_apps: Vec<AppUsage>,
    playing_now: Vec<String>,
    weekly_totals: Vec<(String, i64)>,
}

fn spawn_tracker_thread(
    snapshot: Arc<Mutex<TrackerSnapshot>>,
    idle_threshold_secs: Arc<AtomicU32>,
) {
    std::thread::spawn(move || {
        tracker::init_com_for_thread();

        let storage = match Storage::open_default() {
            Ok(s) => s,
            Err(err) => {
                eprintln!("Failed to open SQLite database: {err}");
                return;
            }
        };

        let mut tick_count: u64 = 0;

        loop {
            let today = today_date_str();
            let idle_ms = tracker::get_idle_duration_ms();
            let threshold_secs = idle_threshold_secs.load(Ordering::Relaxed);
            let is_idle = idle_ms >= threshold_secs.saturating_mul(1000);

            let mut current_app_name = if is_idle {
                None
            } else {
                snapshot.lock().ok().and_then(|s| s.current_app.clone())
            };

            if !is_idle {
                if let Some(active) = tracker::get_foreground_app() {
                    if !tracker::is_ignored_app(&active.exe_name) {
                        let _ =
                            storage.record_tick(&today, &active.exe_name, &active.display_name, 1);
                        current_app_name = Some(active.display_name);
                    }
                }
            }

            let active_audio = tracker::get_active_audio_apps();
            let playing_now: Vec<String> = active_audio
                .iter()
                .map(|a| a.display_name.clone())
                .collect();
            for audio_app in &active_audio {
                let _ = storage.record_audio_tick(
                    &today,
                    &audio_app.exe_name,
                    &audio_app.display_name,
                    1,
                );
            }

            let summary = storage.get_daily_summary(&today).unwrap_or_default();
            let audio_summary = storage.get_daily_audio_summary(&today).unwrap_or_default();
            let weekly = if tick_count % 30 == 0 {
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
                guard.total_seconds = summary.total_seconds;
                guard.current_app = current_app_name;
                guard.is_idle = is_idle;
                guard.idle_seconds = idle_ms / 1000;
                guard.apps = summary.apps;
                guard.audio_total_seconds = audio_summary.total_seconds;
                guard.audio_apps = audio_summary.apps;
                guard.playing_now = playing_now;
                if !weekly.is_empty() {
                    guard.weekly_totals = weekly;
                }
            }

            tick_count = tick_count.wrapping_add(1);
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

struct DonutSlice {
    label: String,
    seconds: i64,
    color: Color32,
}

fn build_donut_slices(apps: &[AppUsage], theme: &Theme) -> Vec<DonutSlice> {
    if apps.is_empty() {
        return Vec::new();
    }

    let mut slices = Vec::new();
    let max_named = if apps.len() > 5 { 4 } else { 5 };

    for (idx, app) in apps.iter().take(max_named).enumerate() {
        if app.seconds > 0 {
            slices.push(DonutSlice {
                label: app.app_name.clone(),
                seconds: app.seconds,
                color: theme.palette[idx % theme.palette.len()],
            });
        }
    }

    if apps.len() > max_named {
        let other_secs: i64 = apps.iter().skip(max_named).map(|a| a.seconds).sum();
        if other_secs > 0 {
            slices.push(DonutSlice {
                label: "Other".to_string(),
                seconds: other_secs,
                color: theme.other_color,
            });
        }
    }

    slices
}

fn truncate_label(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let truncated: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{truncated}…")
    }
}

fn draw_arc_segment(
    painter: &egui::Painter,
    center: Pos2,
    inner_r: f32,
    outer_r: f32,
    start_angle: f32,
    end_angle: f32,
    color: Color32,
) {
    let span = (end_angle - start_angle).max(0.0);
    if span <= 0.002 {
        return;
    }

    let mid_r = (inner_r + outer_r) * 0.5;
    let thickness = outer_r - inner_r;
    let steps = ((span * 72.0).ceil() as usize).max(18);
    let mut points = Vec::with_capacity(steps + 1);

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let angle = start_angle + span * t;
        let (sin, cos) = angle.sin_cos();
        points.push(pos2(center.x + mid_r * cos, center.y + mid_r * sin));
    }

    painter.line(points, Stroke::new(thickness, color));
}

fn draw_donut_widget(ui: &mut egui::Ui, total_seconds: i64, slices: &[DonutSlice], theme: &Theme) {
    let size = Vec2::splat(134.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    let center = rect.center();

    let outer_r = 61.0;
    let inner_r = 45.0;

    // Subtle track ring underneath
    draw_arc_segment(painter, center, inner_r, outer_r, 0.0, TAU, theme.track_ring);

    let total_slice_secs: i64 = slices.iter().map(|s| s.seconds).sum();
    if !slices.is_empty() && total_slice_secs > 0 {
        let gap = if slices.len() > 1 { 0.036 } else { 0.0 };
        let mut cursor = -FRAC_PI_2;

        for slice in slices {
            let frac = slice.seconds as f32 / total_slice_secs as f32;
            let raw_span = frac * TAU;
            let draw_start = cursor + gap * 0.5;
            let draw_end = cursor + raw_span - gap * 0.5;

            if draw_end > draw_start {
                draw_arc_segment(
                    painter,
                    center,
                    inner_r,
                    outer_r,
                    draw_start,
                    draw_end,
                    slice.color,
                );
            }

            cursor += raw_span;
        }
    }

    painter.text(
        pos2(center.x, center.y - 11.0),
        Align2::CENTER_CENTER,
        "TODAY",
        FontId::proportional(9.5),
        theme.muted,
    );
    painter.text(
        pos2(center.x, center.y + 7.0),
        Align2::CENTER_CENTER,
        format_duration(total_seconds),
        FontId::proportional(17.5),
        theme.text_primary,
    );
}

struct WellbeingApp {
    snapshot: Arc<Mutex<TrackerSnapshot>>,
    idle_threshold_secs: Arc<AtomicU32>,
    tray: Option<TrayState>,
    storage: Option<Storage>,
    prefs: WidgetPrefs,
    details_open: bool,
    visible: bool,
    always_on_top: bool,
    locked: bool,
    autostart: bool,
    theme_kind: ThemeKind,
    desktop_attached: bool,
}

impl WellbeingApp {
    fn new(
        snapshot: Arc<Mutex<TrackerSnapshot>>,
        idle_threshold_secs: Arc<AtomicU32>,
        tray: Option<TrayState>,
        storage: Option<Storage>,
        prefs: WidgetPrefs,
    ) -> Self {
        let theme_kind = ThemeKind::from_label(&prefs.theme);
        Self {
            snapshot,
            idle_threshold_secs,
            tray,
            storage,
            details_open: false,
            visible: true,
            always_on_top: prefs.always_on_top,
            locked: prefs.locked,
            autostart: autostart::is_autostart_enabled(),
            theme_kind,
            desktop_attached: false,
            prefs,
        }
    }

    fn persist_prefs(&mut self) {
        self.prefs.locked = self.locked;
        self.prefs.always_on_top = self.always_on_top;
        self.prefs.theme = self.theme_kind.label().to_string();
        self.prefs.idle_threshold_secs = self.idle_threshold_secs.load(Ordering::Relaxed);
        if let Some(storage) = &self.storage {
            let _ = storage.save_prefs(&self.prefs);
        }
    }

    fn open_details(&mut self, ctx: &egui::Context) {
        self.details_open = true;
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

    fn handle_tray_events(&mut self, ctx: &egui::Context) {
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
                TrayAction::OpenDetails => {
                    self.open_details(ctx);
                }
                TrayAction::Quit => {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }

    fn render_details_window(&mut self, ctx: &egui::Context, data: &TrackerSnapshot) {
        if !self.details_open {
            return;
        }

        let theme = self.theme_kind.colors();
        let details_id = ViewportId::from_hash_of("wellbeing_details");
        let builder = ViewportBuilder::default()
            .with_title("ScreenSense — Activity Details")
            .with_inner_size(DETAILS_SIZE)
            .with_min_inner_size([380.0, 440.0])
            .with_decorations(true)
            .with_window_level(WindowLevel::Normal);

        ctx.show_viewport_immediate(details_id, builder, |ctx, _class| {
            if ctx.input(|i| i.viewport().close_requested()) {
                self.details_open = false;
            }

            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(theme.bg).inner_margin(Margin::same(16)))
                .show(ctx, |ui| {
                    // Summary cards
                    ui.columns(2, |cols| {
                        egui::Frame::NONE
                            .fill(theme.surface)
                            .stroke(Stroke::new(1.0, theme.border))
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::same(14))
                            .show(&mut cols[0], |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new("SCREEN TIME TODAY")
                                        .size(10.0)
                                        .color(theme.muted),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format_duration_words(data.total_seconds))
                                        .size(20.0)
                                        .strong()
                                        .color(theme.text_primary),
                                );
                            });

                        egui::Frame::NONE
                            .fill(theme.surface)
                            .stroke(Stroke::new(1.0, theme.border))
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::same(14))
                            .show(&mut cols[1], |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new("BACKGROUND AUDIO")
                                        .size(10.0)
                                        .color(theme.muted),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format_duration_words(data.audio_total_seconds))
                                        .size(20.0)
                                        .strong()
                                        .color(theme.audio_accent),
                                );
                            });
                    });

                    ui.add_space(12.0);

                    ScrollArea::vertical()
                        .max_height(ui.available_height() - 88.0)
                        .show(ui, |ui| {
                            // Screen time breakdown card
                            egui::Frame::NONE
                                .fill(theme.surface)
                                .stroke(Stroke::new(1.0, theme.border))
                                .corner_radius(CornerRadius::same(14))
                                .inner_margin(Margin::same(14))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new("Applications")
                                            .size(13.0)
                                            .strong()
                                            .color(theme.text_primary),
                                    );
                                    ui.add_space(8.0);

                                    let total = data.total_seconds.max(1) as f32;
                                    if data.apps.is_empty() {
                                        ui.label(
                                            RichText::new("No active app usage recorded yet.")
                                                .size(12.0)
                                                .color(theme.muted),
                                        );
                                    } else {
                                        for (idx, app) in data.apps.iter().enumerate() {
                                            let color = if idx < 5 {
                                                theme.palette[idx]
                                            } else {
                                                theme.other_color
                                            };
                                            let ratio =
                                                (app.seconds as f32 / total).clamp(0.0, 1.0);
                                            let pct = (ratio * 100.0).round() as i32;

                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(&app.app_name)
                                                        .size(12.5)
                                                        .color(theme.text_primary),
                                                )
                                                .on_hover_text(&app.exe_name);
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "{}  ·  {}%",
                                                                format_duration(app.seconds),
                                                                pct
                                                            ))
                                                            .size(11.5)
                                                            .color(theme.muted),
                                                        );
                                                    },
                                                );
                                            });
                                            let (bar_rect, _) = ui.allocate_exact_size(
                                                Vec2::new(ui.available_width(), 5.0),
                                                Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                bar_rect,
                                                CornerRadius::same(3),
                                                theme.track_ring,
                                            );
                                            let mut fill_rect = bar_rect;
                                            fill_rect.set_width(bar_rect.width() * ratio);
                                            ui.painter().rect_filled(
                                                fill_rect,
                                                CornerRadius::same(3),
                                                color,
                                            );
                                            ui.add_space(6.0);
                                        }
                                    }
                                });

                            ui.add_space(10.0);

                            // Background Music & Audio card
                            egui::Frame::NONE
                                .fill(theme.surface)
                                .stroke(Stroke::new(1.0, theme.border))
                                .corner_radius(CornerRadius::same(14))
                                .inner_margin(Margin::same(14))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Music & Background Audio")
                                                .size(13.0)
                                                .strong()
                                                .color(theme.text_primary),
                                        );
                                        if !data.playing_now.is_empty() {
                                            ui.label(
                                                RichText::new(format!(
                                                    "♫ {}",
                                                    data.playing_now.join(", ")
                                                ))
                                                .size(11.5)
                                                .color(theme.audio_accent),
                                            );
                                        }
                                    });
                                    ui.add_space(8.0);

                                    let audio_total = data.audio_total_seconds.max(1) as f32;
                                    if data.audio_apps.is_empty() {
                                        ui.label(
                                            RichText::new("No background audio detected today.")
                                                .size(12.0)
                                                .color(theme.muted),
                                        );
                                    } else {
                                        for app in &data.audio_apps {
                                            let ratio = (app.seconds as f32 / audio_total)
                                                .clamp(0.0, 1.0);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(&app.app_name)
                                                        .size(12.5)
                                                        .color(theme.text_primary),
                                                )
                                                .on_hover_text(&app.exe_name);
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new(format_duration(
                                                                app.seconds,
                                                            ))
                                                            .size(11.5)
                                                            .color(theme.muted),
                                                        );
                                                    },
                                                );
                                            });
                                            let (bar_rect, _) = ui.allocate_exact_size(
                                                Vec2::new(ui.available_width(), 5.0),
                                                Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                bar_rect,
                                                CornerRadius::same(3),
                                                theme.track_ring,
                                            );
                                            let mut fill_rect = bar_rect;
                                            fill_rect.set_width(bar_rect.width() * ratio);
                                            ui.painter().rect_filled(
                                                fill_rect,
                                                CornerRadius::same(3),
                                                theme.audio_accent,
                                            );
                                            ui.add_space(6.0);
                                        }
                                    }
                                });

                            // Last 7 Days card
                            if !data.weekly_totals.is_empty() {
                                ui.add_space(10.0);
                                egui::Frame::NONE
                                    .fill(theme.surface)
                                    .stroke(Stroke::new(1.0, theme.border))
                                    .corner_radius(CornerRadius::same(14))
                                    .inner_margin(Margin::same(14))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new("Last 7 Days")
                                                .size(13.0)
                                                .strong()
                                                .color(theme.text_primary),
                                        );
                                        ui.add_space(8.0);

                                        let max_secs = data
                                            .weekly_totals
                                            .iter()
                                            .map(|(_, s)| *s)
                                            .max()
                                            .unwrap_or(1)
                                            .max(1) as f32;

                                        ui.columns(data.weekly_totals.len(), |cols| {
                                            for (i, (label, secs)) in
                                                data.weekly_totals.iter().enumerate()
                                            {
                                                cols[i].vertical_centered(|ui| {
                                                    let h = 44.0;
                                                    let (rect, _) = ui.allocate_exact_size(
                                                        Vec2::new(20.0, h),
                                                        Sense::hover(),
                                                    );
                                                    ui.painter().rect_filled(
                                                        rect,
                                                        CornerRadius::same(4),
                                                        theme.track_ring,
                                                    );
                                                    let bar_h = ((*secs.max(&0) as f32 / max_secs)
                                                        * h)
                                                        .max(if *secs > 0 { 3.0 } else { 0.0 });
                                                    let bar_rect = egui::Rect::from_min_max(
                                                        pos2(rect.min.x, rect.max.y - bar_h),
                                                        rect.max,
                                                    );
                                                    ui.painter().rect_filled(
                                                        bar_rect,
                                                        CornerRadius::same(4),
                                                        theme.accent,
                                                    );
                                                    ui.label(
                                                        RichText::new(label)
                                                            .size(10.5)
                                                            .color(theme.muted),
                                                    );
                                                });
                                            }
                                        });
                                    });
                            }
                        });

                    ui.add_space(8.0);

                    // Settings & Theme row
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Theme:").size(11.5).color(theme.muted));
                        for kind in [
                            ThemeKind::Midnight,
                            ThemeKind::Emerald,
                            ThemeKind::Sunset,
                            ThemeKind::LightFrost,
                        ] {
                            let selected = self.theme_kind == kind;
                            if ui.selectable_label(selected, kind.label()).clicked() {
                                self.theme_kind = kind;
                                self.persist_prefs();
                            }
                        }
                    });

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(&mut self.always_on_top, "Pin on top")
                            .changed()
                        {
                            let level = if self.always_on_top {
                                WindowLevel::AlwaysOnTop
                            } else {
                                WindowLevel::AlwaysOnBottom
                            };
                            ui.ctx().send_viewport_cmd_to(
                                ViewportId::ROOT,
                                ViewportCommand::WindowLevel(level),
                            );
                            self.persist_prefs();
                        }

                        if ui.checkbox(&mut self.locked, "Lock position").changed() {
                            self.persist_prefs();
                        }

                        if ui
                            .checkbox(&mut self.autostart, "Start with Windows")
                            .changed()
                        {
                            if let Err(err) = autostart::set_autostart_enabled(self.autostart) {
                                eprintln!("{err}");
                                self.autostart = autostart::is_autostart_enabled();
                            }
                        }
                    });

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Idle threshold:").size(11.5).color(theme.muted));
                        let current_thresh =
                            self.idle_threshold_secs.load(Ordering::Relaxed);
                        for &(secs, label) in &[(60, "1m"), (120, "2m"), (300, "5m")] {
                            let selected = current_thresh == secs;
                            if ui.selectable_label(selected, label).clicked() {
                                self.idle_threshold_secs.store(secs, Ordering::Relaxed);
                                self.persist_prefs();
                            }
                        }
                    });
                });
        });
    }
}

impl eframe::App for WellbeingApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if !self.desktop_attached {
            self.desktop_attached = tracker::attach_widget_to_desktop("ScreenSense");
        }
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().minimized == Some(true)) {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        }

        // Persist widget position whenever moved
        if let Some(outer) = ctx.input(|i| i.viewport().outer_rect) {
            let pos = outer.min;
            if pos.x > -10000.0 && pos.y > -10000.0 {
                let moved = match (self.prefs.pos_x, self.prefs.pos_y) {
                    (Some(px), Some(py)) => (px - pos.x).abs() > 1.0 || (py - pos.y).abs() > 1.0,
                    _ => true,
                };
                if moved {
                    self.prefs.pos_x = Some(pos.x);
                    self.prefs.pos_y = Some(pos.y);
                    self.persist_prefs();
                }
            }
        }

        self.handle_tray_events(&ctx);
        ctx.request_repaint_after(Duration::from_secs(1));

        let data = self
            .snapshot
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();

        self.render_details_window(&ctx, &data);

        let theme = self.theme_kind.colors();

        let outer_frame = egui::Frame::NONE
            .fill(theme.bg)
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(CornerRadius::same(22))
            .inner_margin(Margin::same(14));

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                outer_frame.show(ui, |ui| {
                    ui.set_min_size(ui.available_size());

                    // Top bar: status pill + lock pill
                    let mut lock_btn_clicked = false;
                    let mut lock_btn_rect = egui::Rect::NOTHING;
                    let header_rect = ui
                        .horizontal(|ui| {
                            let status_color = if data.is_idle {
                                theme.amber
                            } else {
                                theme.active_dot
                            };
                            let status_label = if data.is_idle {
                                format!("Idle · {}s", data.idle_seconds)
                            } else if let Some(app) = &data.current_app {
                                truncate_label(app, 20)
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
                                let (lock_label, lock_color) = if self.locked {
                                    ("Locked", theme.amber)
                                } else {
                                    ("Move", theme.muted)
                                };
                                let btn = egui::Button::new(
                                    RichText::new(lock_label).size(10.5).color(lock_color),
                                )
                                .fill(theme.surface)
                                .stroke(Stroke::new(1.0, theme.border))
                                .corner_radius(CornerRadius::same(10));

                                let resp = ui.add(btn).on_hover_text(if self.locked {
                                    "Unlock widget position"
                                } else {
                                    "Lock widget in place"
                                });
                                lock_btn_rect = resp.rect;
                                if resp.clicked() {
                                    lock_btn_clicked = true;
                                }
                            });
                        })
                        .response
                        .rect;

                    if lock_btn_clicked {
                        self.locked = !self.locked;
                        self.persist_prefs();
                    }

                    if !self.locked {
                        let mut drag_rect = header_rect;
                        drag_rect.max.x = (lock_btn_rect.min.x - 4.0).max(drag_rect.min.x);
                        let drag_resp = ui.interact(
                            drag_rect,
                            ui.scope_id().with("header_drag"),
                            Sense::drag(),
                        );
                        if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                        }
                    }

                    ui.add_space(8.0);

                    // Main body: Donut + elevated Legend card
                    let slices = build_donut_slices(&data.apps, &theme);
                    let body_resp = ui
                        .scope(|ui| {
                            ui.horizontal(|ui| {
                                draw_donut_widget(ui, data.total_seconds, &slices, &theme);

                                ui.add_space(6.0);

                                egui::Frame::NONE
                                    .fill(theme.surface)
                                    .stroke(Stroke::new(1.0, theme.border))
                                    .corner_radius(CornerRadius::same(14))
                                    .inner_margin(Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        ui.set_min_height(120.0);

                                        ui.vertical(|ui| {
                                            if slices.is_empty() {
                                                ui.label(
                                                    RichText::new("Tracking apps...")
                                                        .size(11.5)
                                                        .color(theme.muted),
                                                );
                                            } else {
                                                for slice in &slices {
                                                    ui.horizontal(|ui| {
                                                        let (dot_r, _) = ui.allocate_exact_size(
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
                                                                13,
                                                            ))
                                                            .size(11.5)
                                                            .color(theme.text_primary),
                                                        );
                                                        ui.with_layout(
                                                            Layout::right_to_left(Align::Center),
                                                            |ui| {
                                                                ui.label(
                                                                    RichText::new(format_duration(
                                                                        slice.seconds,
                                                                    ))
                                                                    .size(10.5)
                                                                    .color(theme.muted),
                                                                );
                                                            },
                                                        );
                                                    });
                                                    ui.add_space(2.0);
                                                }
                                            }
                                        });
                                    });
                            });

                            ui.add_space(8.0);

                            // Bottom bar: Music pill + Details hint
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
                                } else if data.audio_total_seconds > 0 {
                                    ui.label(
                                        RichText::new(format!(
                                            "♫ Audio: {}",
                                            format_duration(data.audio_total_seconds)
                                        ))
                                        .size(11.0)
                                        .color(theme.muted),
                                    );
                                }

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new("Details ↗")
                                            .size(11.0)
                                            .color(theme.accent),
                                    );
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
                    if !self.locked && body_interact.drag_started_by(egui::PointerButton::Primary) {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    } else if body_interact.clicked() {
                        self.open_details(&ctx);
                    }
                });
            });
    }
}

fn main() -> eframe::Result<()> {
    let storage = Storage::open_default().ok();
    let prefs = storage
        .as_ref()
        .map(|s| s.load_prefs())
        .unwrap_or_default();

    let snapshot = Arc::new(Mutex::new(TrackerSnapshot::default()));
    let idle_threshold_secs = Arc::new(AtomicU32::new(prefs.idle_threshold_secs));

    spawn_tracker_thread(Arc::clone(&snapshot), Arc::clone(&idle_threshold_secs));

    let window_level = if prefs.always_on_top {
        WindowLevel::AlwaysOnTop
    } else {
        WindowLevel::AlwaysOnBottom
    };

    let mut viewport = ViewportBuilder::default()
        .with_title("ScreenSense")
        .with_decorations(false)
        .with_transparent(true)
        .with_window_level(window_level)
        .with_inner_size(WIDGET_SIZE)
        .with_resizable(false)
        .with_minimize_button(false)
        .with_maximize_button(false)
        .with_taskbar(false);

    if let (Some(x), Some(y)) = (prefs.pos_x, prefs.pos_y) {
        viewport = viewport.with_position([x, y]);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "ScreenSense",
        options,
        Box::new(move |_cc| {
            let tray = TrayState::new().ok();
            Ok(Box::new(WellbeingApp::new(
                snapshot,
                idle_threshold_secs,
                tray,
                storage,
                prefs,
            )))
        }),
    )
}

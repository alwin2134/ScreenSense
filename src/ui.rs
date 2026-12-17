use crate::storage::{AppUsage, DayTotal, format_duration};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Sense, Stroke, Vec2, pos2};
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ThemeKind {
    Midnight,
    Emerald,
    Sunset,
    LightFrost,
}

#[derive(Clone)]
pub struct Theme {
    pub bg: Color32,
    pub surface: Color32,
    pub surface_alt: Color32,
    pub border: Color32,
    pub text_primary: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub audio_accent: Color32,
    pub active_dot: Color32,
    pub amber: Color32,
    pub danger: Color32,
    pub track_ring: Color32,
    pub palette: [Color32; 5],
    pub other_color: Color32,
    pub is_light: bool,
}

impl ThemeKind {
    pub const ALL: [Self; 4] = [
        Self::Midnight,
        Self::Emerald,
        Self::Sunset,
        Self::LightFrost,
    ];

    pub fn from_label(label: &str) -> Self {
        match label.to_ascii_lowercase().as_str() {
            "emerald" => Self::Emerald,
            "sunset" => Self::Sunset,
            "frost" | "lightfrost" => Self::LightFrost,
            _ => Self::Midnight,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Midnight => "Midnight",
            Self::Emerald => "Emerald",
            Self::Sunset => "Sunset",
            Self::LightFrost => "Frost",
        }
    }

    pub fn colors(self) -> Theme {
        match self {
            Self::Midnight => Theme {
                bg: Color32::from_rgb(15, 19, 29),
                surface: Color32::from_rgb(24, 29, 44),
                surface_alt: Color32::from_rgb(31, 38, 56),
                border: Color32::from_rgba_unmultiplied(148, 163, 184, 42),
                text_primary: Color32::from_rgb(248, 250, 252),
                muted: Color32::from_rgb(148, 163, 184),
                accent: Color32::from_rgb(96, 165, 250),
                audio_accent: Color32::from_rgb(192, 132, 252),
                active_dot: Color32::from_rgb(52, 211, 153),
                amber: Color32::from_rgb(251, 191, 36),
                danger: Color32::from_rgb(248, 113, 113),
                track_ring: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                palette: [
                    Color32::from_rgb(96, 165, 250),
                    Color32::from_rgb(52, 211, 153),
                    Color32::from_rgb(192, 132, 252),
                    Color32::from_rgb(251, 191, 36),
                    Color32::from_rgb(244, 114, 182),
                ],
                other_color: Color32::from_rgb(100, 116, 139),
                is_light: false,
            },
            Self::Emerald => Theme {
                bg: Color32::from_rgb(11, 22, 20),
                surface: Color32::from_rgb(18, 34, 31),
                surface_alt: Color32::from_rgb(24, 44, 40),
                border: Color32::from_rgba_unmultiplied(52, 211, 153, 46),
                text_primary: Color32::from_rgb(236, 253, 245),
                muted: Color32::from_rgb(134, 179, 166),
                accent: Color32::from_rgb(52, 211, 153),
                audio_accent: Color32::from_rgb(103, 232, 249),
                active_dot: Color32::from_rgb(52, 211, 153),
                amber: Color32::from_rgb(251, 191, 36),
                danger: Color32::from_rgb(248, 113, 113),
                track_ring: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                palette: [
                    Color32::from_rgb(52, 211, 153),
                    Color32::from_rgb(34, 211, 238),
                    Color32::from_rgb(163, 230, 53),
                    Color32::from_rgb(251, 191, 36),
                    Color32::from_rgb(129, 140, 248),
                ],
                other_color: Color32::from_rgb(94, 128, 118),
                is_light: false,
            },
            Self::Sunset => Theme {
                bg: Color32::from_rgb(26, 17, 25),
                surface: Color32::from_rgb(38, 25, 37),
                surface_alt: Color32::from_rgb(49, 33, 48),
                border: Color32::from_rgba_unmultiplied(251, 146, 60, 46),
                text_primary: Color32::from_rgb(255, 247, 237),
                muted: Color32::from_rgb(198, 162, 178),
                accent: Color32::from_rgb(251, 146, 60),
                audio_accent: Color32::from_rgb(244, 114, 182),
                active_dot: Color32::from_rgb(74, 222, 128),
                amber: Color32::from_rgb(251, 191, 36),
                danger: Color32::from_rgb(248, 113, 113),
                track_ring: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                palette: [
                    Color32::from_rgb(251, 146, 60),
                    Color32::from_rgb(244, 114, 182),
                    Color32::from_rgb(250, 204, 21),
                    Color32::from_rgb(192, 132, 252),
                    Color32::from_rgb(56, 189, 248),
                ],
                other_color: Color32::from_rgb(138, 110, 126),
                is_light: false,
            },
            Self::LightFrost => Theme {
                bg: Color32::from_rgb(243, 246, 251),
                surface: Color32::from_rgb(255, 255, 255),
                surface_alt: Color32::from_rgb(233, 238, 246),
                border: Color32::from_rgba_unmultiplied(15, 23, 42, 30),
                text_primary: Color32::from_rgb(15, 23, 42),
                muted: Color32::from_rgb(94, 108, 132),
                accent: Color32::from_rgb(37, 99, 235),
                audio_accent: Color32::from_rgb(124, 58, 237),
                active_dot: Color32::from_rgb(16, 185, 129),
                amber: Color32::from_rgb(217, 119, 6),
                danger: Color32::from_rgb(220, 38, 38),
                track_ring: Color32::from_rgba_unmultiplied(15, 23, 42, 18),
                palette: [
                    Color32::from_rgb(37, 99, 235),
                    Color32::from_rgb(16, 185, 129),
                    Color32::from_rgb(124, 58, 237),
                    Color32::from_rgb(217, 119, 6),
                    Color32::from_rgb(219, 39, 119),
                ],
                other_color: Color32::from_rgb(148, 163, 184),
                is_light: true,
            },
        }
    }
}

pub fn apply_theme_visuals(ctx: &egui::Context, theme: &Theme) {
    let mut visuals = if theme.is_light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.window_fill = theme.bg;
    visuals.panel_fill = theme.bg;
    visuals.extreme_bg_color = theme.surface;
    visuals.faint_bg_color = theme.surface_alt;
    visuals.widgets.noninteractive.bg_fill = theme.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, theme.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, theme.text_primary);
    visuals.widgets.inactive.bg_fill = theme.surface_alt;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, theme.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, theme.text_primary);
    visuals.widgets.hovered.bg_fill = theme.surface_alt;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, theme.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.5, theme.text_primary);
    visuals.widgets.active.bg_fill = theme.accent;
    visuals.widgets.active.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    visuals.selection.bg_fill = theme.accent.gamma_multiply(0.28);
    visuals.selection.stroke = Stroke::new(1.0, theme.accent);
    ctx.set_visuals(visuals);
}

pub struct DonutSlice {
    pub label: String,
    pub seconds: i64,
    pub color: Color32,
}

pub fn build_donut_slices(apps: &[AppUsage], theme: &Theme) -> Vec<DonutSlice> {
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

pub fn truncate_label(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let truncated: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{truncated}…")
    }
}

struct ArcSpec {
    center: Pos2,
    inner_r: f32,
    outer_r: f32,
    start_angle: f32,
    end_angle: f32,
    color: Color32,
    rounded_caps: bool,
}

fn draw_arc_segment(painter: &egui::Painter, arc: ArcSpec) {
    let span = (arc.end_angle - arc.start_angle).max(0.0);
    if span <= 0.002 {
        return;
    }

    let mid_r = (arc.inner_r + arc.outer_r) * 0.5;
    let thickness = arc.outer_r - arc.inner_r;
    let steps = ((span * 96.0).ceil() as usize).max(24);
    let mut points = Vec::with_capacity(steps + 1);

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let angle = arc.start_angle + span * t;
        let (sin, cos) = angle.sin_cos();
        points.push(pos2(arc.center.x + mid_r * cos, arc.center.y + mid_r * sin));
    }

    painter.line(points, Stroke::new(thickness, arc.color));
    if arc.rounded_caps {
        let cap_r = thickness * 0.5;
        let (s0, c0) = arc.start_angle.sin_cos();
        let (s1, c1) = arc.end_angle.sin_cos();
        painter.circle_filled(
            pos2(arc.center.x + mid_r * c0, arc.center.y + mid_r * s0),
            cap_r,
            arc.color,
        );
        painter.circle_filled(
            pos2(arc.center.x + mid_r * c1, arc.center.y + mid_r * s1),
            cap_r,
            arc.color,
        );
    }
}

pub fn draw_donut_widget(
    ui: &mut egui::Ui,
    total_seconds: i64,
    daily_goal_secs: i64,
    slices: &[DonutSlice],
    theme: &Theme,
) {
    let size = Vec2::splat(138.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    let center = rect.center();

    let outer_r = 63.0;
    let inner_r = 49.0;

    draw_arc_segment(
        painter,
        ArcSpec {
            center,
            inner_r,
            outer_r,
            start_angle: 0.0,
            end_angle: TAU,
            color: theme.track_ring,
            rounded_caps: false,
        },
    );

    let total_slice_secs: i64 = slices.iter().map(|s| s.seconds).sum();
    if !slices.is_empty() && total_slice_secs > 0 {
        let gap = if slices.len() > 1 { 0.085 } else { 0.0 };
        let mut cursor = -FRAC_PI_2;

        for slice in slices {
            let frac = slice.seconds as f32 / total_slice_secs as f32;
            let raw_span = frac * TAU;
            let draw_start = cursor + gap * 0.5;
            let draw_end = cursor + raw_span - gap * 0.5;

            if draw_end > draw_start + 0.02 {
                draw_arc_segment(
                    painter,
                    ArcSpec {
                        center,
                        inner_r,
                        outer_r,
                        start_angle: draw_start,
                        end_angle: draw_end,
                        color: slice.color,
                        rounded_caps: true,
                    },
                );
            }

            cursor += raw_span;
        }
    }

    if daily_goal_secs > 0 {
        let goal_frac = (total_seconds as f32 / daily_goal_secs as f32).clamp(0.0, 1.0);
        let pct = ((total_seconds as f32 / daily_goal_secs as f32) * 100.0).round() as i64;
        let sub_color = if total_seconds >= daily_goal_secs {
            theme.amber
        } else {
            theme.muted
        };
        let sub_text = format!(
            "{pct}% of {}",
            format_duration(daily_goal_secs).trim_end_matches(" 00m")
        );

        // Subtle inner goal progress ring
        draw_arc_segment(
            painter,
            ArcSpec {
                center,
                inner_r: 42.5,
                outer_r: 45.0,
                start_angle: -FRAC_PI_2,
                end_angle: -FRAC_PI_2 + TAU * goal_frac,
                color: if total_seconds >= daily_goal_secs {
                    theme.amber
                } else {
                    theme.active_dot.gamma_multiply(0.8)
                },
                rounded_caps: goal_frac > 0.01 && goal_frac < 0.99,
            },
        );

        painter.text(
            pos2(center.x, center.y - 16.0),
            Align2::CENTER_CENTER,
            "TODAY",
            FontId::proportional(9.0),
            theme.muted,
        );
        painter.text(
            pos2(center.x, center.y + 1.0),
            Align2::CENTER_CENTER,
            format_duration(total_seconds),
            FontId::proportional(17.5),
            theme.text_primary,
        );
        painter.text(
            pos2(center.x, center.y + 17.5),
            Align2::CENTER_CENTER,
            sub_text,
            FontId::proportional(9.0),
            sub_color,
        );
    } else {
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
            FontId::proportional(18.0),
            theme.text_primary,
        );
    }
}

pub fn draw_weekly_chart(
    ui: &mut egui::Ui,
    weekly_totals: &[DayTotal],
    selected_date: &str,
    theme: &Theme,
) {
    if weekly_totals.is_empty() {
        return;
    }

    let max_secs = weekly_totals
        .iter()
        .map(|d| d.screen_seconds)
        .max()
        .unwrap_or(1)
        .max(1) as f32;

    ui.columns(weekly_totals.len(), |cols| {
        for (i, day) in weekly_totals.iter().enumerate() {
            let is_selected = day.date_str == selected_date;
            cols[i].vertical_centered(|ui| {
                let h = 68.0;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(26.0, h), Sense::hover());
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(5), theme.track_ring);

                let bar_h = ((day.screen_seconds.max(0) as f32 / max_secs) * h)
                    .max(if day.screen_seconds > 0 { 4.0 } else { 0.0 });
                let bar_rect =
                    egui::Rect::from_min_max(pos2(rect.min.x, rect.max.y - bar_h), rect.max);
                let bar_color = if is_selected {
                    theme.active_dot
                } else {
                    theme.accent
                };
                ui.painter()
                    .rect_filled(bar_rect, CornerRadius::same(5), bar_color);

                if is_selected {
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(5),
                        Stroke::new(1.0, theme.active_dot),
                        egui::StrokeKind::Outside,
                    );
                }

                resp.on_hover_text(format!(
                    "{} ({})\nScreen: {}\nAudio: {}",
                    day.day_label,
                    day.date_str,
                    format_duration(day.screen_seconds),
                    format_duration(day.audio_seconds)
                ));

                ui.add_space(3.0);
                ui.label(
                    egui::RichText::new(&day.day_label)
                        .size(10.5)
                        .strong()
                        .color(if is_selected {
                            theme.text_primary
                        } else {
                            theme.muted
                        }),
                );
            });
        }
    });
}

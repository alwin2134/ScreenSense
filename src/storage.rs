use chrono::{Duration, Local, NaiveDate};
use directories::ProjectDirs;
use rusqlite::{Connection, Result, params};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppUsage {
    pub exe_name: String,
    pub app_name: String,
    pub seconds: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DailySummary {
    pub total_seconds: i64,
    pub apps: Vec<AppUsage>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayTotal {
    pub date_str: String,
    pub day_label: String,
    pub screen_seconds: i64,
    pub audio_seconds: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WidgetPrefs {
    pub pos_x: Option<f32>,
    pub pos_y: Option<f32>,
    pub locked: bool,
    pub always_on_top: bool,
    pub theme: String,
    pub idle_threshold_secs: u32,
    pub daily_goal_secs: i64,
    pub break_interval_secs: u32,
    pub tracking_paused: bool,
}

impl Default for WidgetPrefs {
    fn default() -> Self {
        Self {
            pos_x: None,
            pos_y: None,
            locked: false,
            always_on_top: false,
            theme: "Midnight".to_string(),
            idle_threshold_secs: 120,
            daily_goal_secs: 6 * 3600,
            break_interval_secs: 20 * 60,
            tracking_paused: false,
        }
    }
}

#[derive(Clone, Copy)]
enum UsageKind {
    Screen,
    Audio,
}

pub struct Storage {
    conn: Connection,
}

impl Storage {
    pub fn open_default() -> Result<Self> {
        Self::open_at(&Self::default_db_path())
    }

    pub fn open_at(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        if path == Self::default_db_path()
            && !path.exists()
            && let Some(legacy_dirs) = ProjectDirs::from("", "", "wellbeing-widget")
        {
            let legacy_path = legacy_dirs.data_local_dir().join("usage.db");
            if legacy_path.exists() {
                let _ = std::fs::copy(legacy_path, path);
            }
        }
        let conn = Connection::open(path)?;
        let storage = Self { conn };
        storage.init_schema()?;
        Ok(storage)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let storage = Self { conn };
        storage.init_schema()?;
        Ok(storage)
    }

    pub fn default_db_path() -> PathBuf {
        if let Some(proj_dirs) = ProjectDirs::from("", "", "screensense") {
            proj_dirs.data_local_dir().join("usage.db")
        } else {
            PathBuf::from("usage.db")
        }
    }

    pub fn default_data_dir() -> PathBuf {
        Self::default_db_path()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    }

    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS app_usage (
                date TEXT NOT NULL,
                exe_name TEXT NOT NULL,
                app_name TEXT NOT NULL,
                seconds INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (date, exe_name)
             );
             CREATE INDEX IF NOT EXISTS idx_app_usage_date ON app_usage (date);
             CREATE TABLE IF NOT EXISTS audio_usage (
                date TEXT NOT NULL,
                exe_name TEXT NOT NULL,
                app_name TEXT NOT NULL,
                seconds INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (date, exe_name)
             );
             CREATE INDEX IF NOT EXISTS idx_audio_usage_date ON audio_usage (date);
             CREATE TABLE IF NOT EXISTS widget_prefs (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS ignored_apps (
                exe_name TEXT PRIMARY KEY
             );
             DELETE FROM app_usage WHERE LOWER(exe_name) IN ('screensense.exe', 'wellbeing-widget.exe', 'lockapp.exe', 'logonui.exe');
             DELETE FROM audio_usage WHERE LOWER(exe_name) IN ('screensense.exe', 'wellbeing-widget.exe', 'lockapp.exe', 'logonui.exe');",
        )
    }

    pub fn load_prefs(&self) -> WidgetPrefs {
        let mut prefs = WidgetPrefs::default();
        let Ok(mut stmt) = self.conn.prepare("SELECT key, value FROM widget_prefs") else {
            return prefs;
        };
        let Ok(rows) = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }) else {
            return prefs;
        };

        for (key, value) in rows.flatten() {
            match key.as_str() {
                "pos_x" => prefs.pos_x = value.parse().ok(),
                "pos_y" => prefs.pos_y = value.parse().ok(),
                "locked" => prefs.locked = value == "true",
                "always_on_top" => prefs.always_on_top = value == "true",
                "theme" => prefs.theme = value,
                "idle_threshold_secs" => {
                    if let Ok(v) = value.parse() {
                        prefs.idle_threshold_secs = v;
                    }
                }
                "daily_goal_secs" => {
                    if let Ok(v) = value.parse() {
                        prefs.daily_goal_secs = v;
                    }
                }
                "break_interval_secs" => {
                    if let Ok(v) = value.parse() {
                        prefs.break_interval_secs = v;
                    }
                }
                "tracking_paused" => prefs.tracking_paused = value == "true",
                _ => {}
            }
        }
        prefs
    }

    pub fn save_prefs(&self, prefs: &WidgetPrefs) -> Result<()> {
        let mut entries: Vec<(&str, String)> = vec![
            ("locked", prefs.locked.to_string()),
            ("always_on_top", prefs.always_on_top.to_string()),
            ("theme", prefs.theme.clone()),
            ("idle_threshold_secs", prefs.idle_threshold_secs.to_string()),
            ("daily_goal_secs", prefs.daily_goal_secs.to_string()),
            ("break_interval_secs", prefs.break_interval_secs.to_string()),
            ("tracking_paused", prefs.tracking_paused.to_string()),
        ];
        if let (Some(x), Some(y)) = (prefs.pos_x, prefs.pos_y) {
            entries.push(("pos_x", x.to_string()));
            entries.push(("pos_y", y.to_string()));
        }

        let tx = self.conn.unchecked_transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO widget_prefs (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            )?;
            for (k, v) in entries {
                stmt.execute(params![k, v])?;
            }
        }
        tx.commit()
    }

    pub fn record_tick(
        &self,
        date: &str,
        exe_name: &str,
        app_name: &str,
        delta_secs: i64,
    ) -> Result<()> {
        self.record_into(UsageKind::Screen, date, exe_name, app_name, delta_secs)
    }

    pub fn record_audio_tick(
        &self,
        date: &str,
        exe_name: &str,
        app_name: &str,
        delta_secs: i64,
    ) -> Result<()> {
        self.record_into(UsageKind::Audio, date, exe_name, app_name, delta_secs)
    }

    fn record_into(
        &self,
        kind: UsageKind,
        date: &str,
        exe_name: &str,
        app_name: &str,
        delta_secs: i64,
    ) -> Result<()> {
        if delta_secs <= 0 {
            return Ok(());
        }
        let sql = match kind {
            UsageKind::Screen => {
                "INSERT INTO app_usage (date, exe_name, app_name, seconds)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(date, exe_name) DO UPDATE SET
                     app_name = excluded.app_name,
                     seconds = app_usage.seconds + excluded.seconds"
            }
            UsageKind::Audio => {
                "INSERT INTO audio_usage (date, exe_name, app_name, seconds)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(date, exe_name) DO UPDATE SET
                     app_name = excluded.app_name,
                     seconds = audio_usage.seconds + excluded.seconds"
            }
        };
        self.conn
            .execute(sql, params![date, exe_name, app_name, delta_secs])?;
        Ok(())
    }

    pub fn get_daily_summary(&self, date: &str) -> Result<DailySummary> {
        self.query_daily_summary(UsageKind::Screen, date)
    }

    pub fn get_daily_audio_summary(&self, date: &str) -> Result<DailySummary> {
        self.query_daily_summary(UsageKind::Audio, date)
    }

    fn query_daily_summary(&self, kind: UsageKind, date: &str) -> Result<DailySummary> {
        let sql = match kind {
            UsageKind::Screen => {
                "SELECT u.exe_name, u.app_name, u.seconds
                 FROM app_usage u
                 LEFT JOIN ignored_apps i ON LOWER(u.exe_name) = LOWER(i.exe_name)
                 WHERE u.date = ?1 AND i.exe_name IS NULL
                 ORDER BY u.seconds DESC, u.app_name ASC"
            }
            UsageKind::Audio => {
                "SELECT u.exe_name, u.app_name, u.seconds
                 FROM audio_usage u
                 LEFT JOIN ignored_apps i ON LOWER(u.exe_name) = LOWER(i.exe_name)
                 WHERE u.date = ?1 AND i.exe_name IS NULL
                 ORDER BY u.seconds DESC, u.app_name ASC"
            }
        };
        let mut stmt = self.conn.prepare(sql)?;

        let apps = stmt
            .query_map(params![date], |row| {
                Ok(AppUsage {
                    exe_name: row.get(0)?,
                    app_name: row.get(1)?,
                    seconds: row.get(2)?,
                })
            })?
            .collect::<Result<Vec<_>>>()?;

        let total_seconds = apps.iter().map(|a| a.seconds).sum();
        Ok(DailySummary {
            total_seconds,
            apps,
        })
    }

    /// Returns daily totals for the 7-day window ending at `end_date`.
    pub fn get_weekly_totals(&self, end_date: NaiveDate) -> Result<Vec<DayTotal>> {
        let start_date = end_date - Duration::days(6);
        let start_str = start_date.format("%Y-%m-%d").to_string();
        let end_str = end_date.format("%Y-%m-%d").to_string();

        let screen_map = self.sum_range_by_date(UsageKind::Screen, &start_str, &end_str)?;
        let audio_map = self.sum_range_by_date(UsageKind::Audio, &start_str, &end_str)?;

        let mut results = Vec::with_capacity(7);
        for offset in (0..7).rev() {
            let day = end_date - Duration::days(offset);
            let date_str = day.format("%Y-%m-%d").to_string();
            let day_label = day.format("%a").to_string();
            let screen_seconds = *screen_map.get(&date_str).unwrap_or(&0);
            let audio_seconds = *audio_map.get(&date_str).unwrap_or(&0);
            results.push(DayTotal {
                date_str,
                day_label,
                screen_seconds,
                audio_seconds,
            });
        }
        Ok(results)
    }

    fn sum_range_by_date(
        &self,
        kind: UsageKind,
        start_date: &str,
        end_date: &str,
    ) -> Result<HashMap<String, i64>> {
        let sql = match kind {
            UsageKind::Screen => {
                "SELECT u.date, COALESCE(SUM(u.seconds), 0)
                 FROM app_usage u
                 LEFT JOIN ignored_apps i ON LOWER(u.exe_name) = LOWER(i.exe_name)
                 WHERE u.date >= ?1 AND u.date <= ?2 AND i.exe_name IS NULL
                 GROUP BY u.date"
            }
            UsageKind::Audio => {
                "SELECT u.date, COALESCE(SUM(u.seconds), 0)
                 FROM audio_usage u
                 LEFT JOIN ignored_apps i ON LOWER(u.exe_name) = LOWER(i.exe_name)
                 WHERE u.date >= ?1 AND u.date <= ?2 AND i.exe_name IS NULL
                 GROUP BY u.date"
            }
        };
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params![start_date, end_date], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;

        let mut map = HashMap::new();
        for (date, total) in rows.flatten() {
            map.insert(date, total);
        }
        Ok(map)
    }

    pub fn ignore_app(&self, exe_name: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO ignored_apps (exe_name) VALUES (?1)",
            params![exe_name.to_ascii_lowercase()],
        )?;
        Ok(())
    }

    pub fn unignore_app(&self, exe_name: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM ignored_apps WHERE LOWER(exe_name) = LOWER(?1)",
            params![exe_name],
        )?;
        Ok(())
    }

    pub fn list_ignored_apps(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT exe_name FROM ignored_apps ORDER BY exe_name ASC")?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn is_user_ignored(&self, exe_name: &str) -> bool {
        let Ok(mut stmt) = self
            .conn
            .prepare("SELECT 1 FROM ignored_apps WHERE LOWER(exe_name) = LOWER(?1) LIMIT 1")
        else {
            return false;
        };
        stmt.exists(params![exe_name]).unwrap_or(false)
    }

    pub fn get_earliest_date(&self) -> Result<Option<NaiveDate>> {
        let raw: Option<String> = self.conn.query_row(
            "SELECT MIN(d) FROM (
                SELECT MIN(date) AS d FROM app_usage
                UNION ALL
                SELECT MIN(date) AS d FROM audio_usage
             )",
            [],
            |row| row.get(0),
        )?;
        Ok(raw.and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok()))
    }

    pub fn clear_usage_history(&self) -> Result<()> {
        self.conn
            .execute_batch("DELETE FROM app_usage; DELETE FROM audio_usage;")
    }

    pub fn export_csv(&self) -> Result<String> {
        let mut out = String::from("date,kind,exe_name,app_name,seconds,formatted\n");
        let mut stmt = self.conn.prepare(
            "SELECT date, 'screen' AS kind, exe_name, app_name, seconds FROM app_usage
             UNION ALL
             SELECT date, 'audio' AS kind, exe_name, app_name, seconds FROM audio_usage
             ORDER BY date DESC, kind ASC, seconds DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })?;

        for row in rows {
            let (date, kind, exe, app, secs) = row?;
            let formatted = format_duration(secs);
            let _ = writeln!(
                out,
                "{},{},{},{},{},{}",
                csv_escape(&date),
                kind,
                csv_escape(&exe),
                csv_escape(&app),
                secs,
                csv_escape(&formatted)
            );
        }
        Ok(out)
    }

    /// Populates an isolated demo database with realistic 7-day data for preview/screenshots.
    pub fn seed_demo_data(&self, today: NaiveDate) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        {
            let mut app_stmt = tx.prepare(
                "INSERT OR REPLACE INTO app_usage (date, exe_name, app_name, seconds) VALUES (?1, ?2, ?3, ?4)",
            )?;
            let mut aud_stmt = tx.prepare(
                "INSERT OR REPLACE INTO audio_usage (date, exe_name, app_name, seconds) VALUES (?1, ?2, ?3, ?4)",
            )?;

            type SeedSlice<'a> = &'a [(&'a str, &'a str, i64)];
            type SeedDay<'a> = (i64, SeedSlice<'a>, SeedSlice<'a>);
            let week_days: [SeedDay<'_>; 7] = [
                (
                    6,
                    &[
                        ("Code.exe", "VS Code", 7420),
                        ("chrome.exe", "Google Chrome", 4180),
                        ("WindowsTerminal.exe", "Windows Terminal", 1920),
                        ("Obsidian.exe", "Obsidian", 1410),
                    ],
                    &[("Spotify.exe", "Spotify", 4680)],
                ),
                (
                    5,
                    &[
                        ("chrome.exe", "Google Chrome", 5220),
                        ("Code.exe", "VS Code", 4950),
                        ("Figma.exe", "Figma", 2840),
                        ("Discord.exe", "Discord", 1120),
                    ],
                    &[("Spotify.exe", "Spotify", 3420)],
                ),
                (
                    4,
                    &[
                        ("Code.exe", "VS Code", 8940),
                        ("WindowsTerminal.exe", "Windows Terminal", 2710),
                        ("chrome.exe", "Google Chrome", 3810),
                        ("Slack.exe", "Slack", 1340),
                        ("Obsidian.exe", "Obsidian", 890),
                    ],
                    &[("Spotify.exe", "Spotify", 6120)],
                ),
                (
                    3,
                    &[
                        ("chrome.exe", "Google Chrome", 6120),
                        ("Figma.exe", "Figma", 4110),
                        ("Code.exe", "VS Code", 3720),
                        ("Notion.exe", "Notion", 1590),
                    ],
                    &[("ytmdesktop.exe", "YouTube Music", 4080)],
                ),
                (
                    2,
                    &[
                        ("Code.exe", "VS Code", 9840),
                        ("chrome.exe", "Google Chrome", 4620),
                        ("WindowsTerminal.exe", "Windows Terminal", 2430),
                        ("Slack.exe", "Slack", 1470),
                    ],
                    &[("Spotify.exe", "Spotify", 5410), ("vlc.exe", "VLC", 960)],
                ),
                (
                    1,
                    &[
                        ("Code.exe", "VS Code", 8210),
                        ("chrome.exe", "Google Chrome", 4990),
                        ("Obsidian.exe", "Obsidian", 2680),
                        ("WindowsTerminal.exe", "Windows Terminal", 2140),
                        ("Discord.exe", "Discord", 1040),
                    ],
                    &[("Spotify.exe", "Spotify", 5140)],
                ),
                (
                    0,
                    &[
                        ("Code.exe", "VS Code", 5640),
                        ("chrome.exe", "Google Chrome", 3180),
                        ("WindowsTerminal.exe", "Windows Terminal", 1620),
                        ("Figma.exe", "Figma", 1140),
                        ("Obsidian.exe", "Obsidian", 660),
                        ("Slack.exe", "Slack", 420),
                    ],
                    &[
                        ("Spotify.exe", "Spotify", 4320),
                        ("chrome.exe", "Google Chrome", 780),
                    ],
                ),
            ];

            for (days_ago, apps, audios) in week_days {
                let date_str = (today - Duration::days(days_ago))
                    .format("%Y-%m-%d")
                    .to_string();
                for &(exe, name, secs) in apps {
                    app_stmt.execute(params![&date_str, exe, name, secs])?;
                }
                for &(exe, name, secs) in audios {
                    aud_stmt.execute(params![&date_str, exe, name, secs])?;
                }
            }
        }
        tx.commit()
    }
}

fn csv_escape(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

pub fn today_date_str() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

pub fn format_duration(seconds: i64) -> String {
    let s = seconds.max(0);
    let hours = s / 3600;
    let minutes = (s % 3600) / 60;
    let secs = s % 60;

    if hours > 0 {
        format!("{hours}h {minutes:02}m")
    } else if minutes > 0 {
        format!("{minutes}m {secs:02}s")
    } else {
        format!("{secs}s")
    }
}

pub fn format_duration_words(seconds: i64) -> String {
    let s = seconds.max(0);
    let hours = s / 3600;
    let minutes = (s % 3600) / 60;
    let secs = s % 60;

    if hours > 0 {
        if minutes > 0 {
            format!("{hours} hr {minutes} min")
        } else {
            format!("{hours} hr")
        }
    } else if minutes > 0 {
        if minutes == 1 {
            "1 minute".to_string()
        } else {
            format!("{minutes} minutes")
        }
    } else if secs == 1 {
        "1 second".to_string()
    } else {
        format!("{secs} seconds")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_aggregates_and_ignores_apps() {
        let db = Storage::open_in_memory().unwrap();
        db.record_tick("2026-12-13", "code.exe", "VS Code", 120)
            .unwrap();
        db.record_tick("2026-12-13", "chrome.exe", "Google Chrome", 45)
            .unwrap();
        db.record_tick("2026-12-13", "code.exe", "VS Code", 30)
            .unwrap();

        let summary = db.get_daily_summary("2026-12-13").unwrap();
        assert_eq!(summary.total_seconds, 195);
        assert_eq!(summary.apps.len(), 2);
        assert_eq!(summary.apps[0].app_name, "VS Code");
        assert_eq!(summary.apps[0].seconds, 150);

        db.ignore_app("chrome.exe").unwrap();
        assert!(db.is_user_ignored("CHROME.EXE"));
        let filtered = db.get_daily_summary("2026-12-13").unwrap();
        assert_eq!(filtered.total_seconds, 150);
        assert_eq!(filtered.apps.len(), 1);

        db.unignore_app("chrome.exe").unwrap();
        assert_eq!(db.get_daily_summary("2026-12-13").unwrap().apps.len(), 2);
    }

    #[test]
    fn persists_prefs_and_weekly_history() {
        let db = Storage::open_in_memory().unwrap();
        let prefs = WidgetPrefs {
            pos_x: Some(120.5),
            pos_y: Some(240.0),
            locked: true,
            always_on_top: false,
            theme: "Emerald".to_string(),
            idle_threshold_secs: 300,
            daily_goal_secs: 8 * 3600,
            break_interval_secs: 2700,
            tracking_paused: true,
        };
        db.save_prefs(&prefs).unwrap();
        assert_eq!(db.load_prefs(), prefs);

        let today = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        db.seed_demo_data(today).unwrap();
        let week = db.get_weekly_totals(today).unwrap();
        assert_eq!(week.len(), 7);
        assert_eq!(week[6].date_str, "2026-12-17");
        assert!(week[6].screen_seconds > 0);
        assert!(week[6].audio_seconds > 0);

        let csv = db.export_csv().unwrap();
        assert!(csv.starts_with("date,kind,exe_name,app_name,seconds,formatted\n"));
        assert!(csv.contains("2026-12-17,screen,Code.exe,VS Code,5640,1h 34m"));

        db.clear_usage_history().unwrap();
        assert_eq!(db.get_daily_summary("2026-12-17").unwrap().total_seconds, 0);
        assert_eq!(db.load_prefs(), prefs);
    }

    #[test]
    fn escapes_csv_fields_cleanly() {
        assert_eq!(csv_escape("VS Code"), "VS Code");
        assert_eq!(csv_escape("App, Inc."), "\"App, Inc.\"");
        assert_eq!(csv_escape("Say \"Hi\""), "\"Say \"\"Hi\"\"\"");
    }

    #[test]
    fn formats_durations_cleanly() {
        assert_eq!(format_duration(9), "9s");
        assert_eq!(format_duration(125), "2m 05s");
        assert_eq!(format_duration(3725), "1h 02m");
        assert_eq!(format_duration_words(45), "45 seconds");
        assert_eq!(format_duration_words(1320), "22 minutes");
        assert_eq!(format_duration_words(3725), "1 hr 2 min");
    }
}

use chrono::{Duration, Local, NaiveDate};
use directories::ProjectDirs;
use rusqlite::{Connection, Result, params};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppUsage {
    pub exe_name: String,
    pub app_name: String,
    pub seconds: i64,
}

#[derive(Debug, Clone, Default)]
pub struct DailySummary {
    pub total_seconds: i64,
    pub apps: Vec<AppUsage>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WidgetPrefs {
    pub pos_x: Option<f32>,
    pub pos_y: Option<f32>,
    pub locked: bool,
    pub always_on_top: bool,
    pub theme: String,
    pub idle_threshold_secs: u32,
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
        }
    }
}

pub struct Storage {
    conn: Connection,
}

impl Storage {
    pub fn open_default() -> Result<Self> {
        let path = Self::default_db_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if !path.exists() {
            if let Some(legacy_dirs) = ProjectDirs::from("", "", "wellbeing-widget") {
                let legacy_path = legacy_dirs.data_local_dir().join("usage.db");
                if legacy_path.exists() {
                    let _ = std::fs::copy(legacy_path, &path);
                }
            }
        }
        let conn = Connection::open(path)?;
        let storage = Self { conn };
        storage.init_schema()?;
        Ok(storage)
    }

    #[cfg(test)]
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

    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS app_usage (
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
            DELETE FROM app_usage WHERE LOWER(exe_name) IN ('screensense.exe', 'wellbeing-widget.exe');
            DELETE FROM audio_usage WHERE LOWER(exe_name) IN ('screensense.exe', 'wellbeing-widget.exe');",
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

        for row in rows.flatten() {
            match row.0.as_str() {
                "pos_x" => prefs.pos_x = row.1.parse().ok(),
                "pos_y" => prefs.pos_y = row.1.parse().ok(),
                "locked" => prefs.locked = row.1 == "true",
                "always_on_top" => prefs.always_on_top = row.1 == "true",
                "theme" => prefs.theme = row.1,
                "idle_threshold_secs" => {
                    if let Ok(v) = row.1.parse() {
                        prefs.idle_threshold_secs = v;
                    }
                }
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
        ];
        if let (Some(x), Some(y)) = (prefs.pos_x, prefs.pos_y) {
            entries.push(("pos_x", x.to_string()));
            entries.push(("pos_y", y.to_string()));
        }

        for (k, v) in entries {
            self.conn.execute(
                "INSERT INTO widget_prefs (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![k, v],
            )?;
        }
        Ok(())
    }

    pub fn record_tick(&self, date: &str, exe_name: &str, app_name: &str, delta_secs: i64) -> Result<()> {
        self.record_into("app_usage", date, exe_name, app_name, delta_secs)
    }

    pub fn record_audio_tick(&self, date: &str, exe_name: &str, app_name: &str, delta_secs: i64) -> Result<()> {
        self.record_into("audio_usage", date, exe_name, app_name, delta_secs)
    }

    fn record_into(&self, table: &str, date: &str, exe_name: &str, app_name: &str, delta_secs: i64) -> Result<()> {
        let sql = format!(
            "INSERT INTO {table} (date, exe_name, app_name, seconds)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(date, exe_name) DO UPDATE SET
                 app_name = excluded.app_name,
                 seconds = {table}.seconds + excluded.seconds"
        );
        self.conn
            .execute(&sql, params![date, exe_name, app_name, delta_secs])?;
        Ok(())
    }

    pub fn get_daily_summary(&self, date: &str) -> Result<DailySummary> {
        self.query_daily_summary("app_usage", date)
    }

    pub fn get_daily_audio_summary(&self, date: &str) -> Result<DailySummary> {
        self.query_daily_summary("audio_usage", date)
    }

    fn query_daily_summary(&self, table: &str, date: &str) -> Result<DailySummary> {
        let sql = format!(
            "SELECT exe_name, app_name, seconds
             FROM {table}
             WHERE date = ?1
             ORDER BY seconds DESC, app_name ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;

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

    /// Returns (short_day_label, total_seconds) for the last 7 days ending at `today`.
    pub fn get_weekly_totals(&self, today: NaiveDate) -> Result<Vec<(String, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT COALESCE(SUM(seconds), 0)
             FROM app_usage
             WHERE date = ?1",
        )?;

        let mut results = Vec::with_capacity(7);
        for offset in (0..7).rev() {
            let day = today - Duration::days(offset);
            let date_str = day.format("%Y-%m-%d").to_string();
            let label = day.format("%a").to_string();
            let total: i64 = stmt.query_row(params![date_str], |row| row.get(0))?;
            results.push((label, total));
        }
        Ok(results)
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
    fn records_and_aggregates_usage() {
        let db = Storage::open_in_memory().unwrap();
        db.record_tick("2026-12-13", "code.exe", "VS Code", 120).unwrap();
        db.record_tick("2026-12-13", "chrome.exe", "Google Chrome", 45).unwrap();
        db.record_tick("2026-12-13", "code.exe", "VS Code", 30).unwrap();

        let summary = db.get_daily_summary("2026-12-13").unwrap();
        assert_eq!(summary.total_seconds, 195);
        assert_eq!(summary.apps.len(), 2);
        assert_eq!(summary.apps[0].app_name, "VS Code");
        assert_eq!(summary.apps[0].seconds, 150);
        assert_eq!(summary.apps[1].app_name, "Google Chrome");
        assert_eq!(summary.apps[1].seconds, 45);

        db.record_audio_tick("2026-12-13", "spotify.exe", "Spotify", 90).unwrap();
        let audio = db.get_daily_audio_summary("2026-12-13").unwrap();
        assert_eq!(audio.total_seconds, 90);
        assert_eq!(audio.apps[0].app_name, "Spotify");

        let prefs = WidgetPrefs {
            pos_x: Some(120.5),
            pos_y: Some(240.0),
            locked: true,
            always_on_top: false,
            theme: "Emerald".to_string(),
            idle_threshold_secs: 300,
        };
        db.save_prefs(&prefs).unwrap();
        assert_eq!(db.load_prefs(), prefs);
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

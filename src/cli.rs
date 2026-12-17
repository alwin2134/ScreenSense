use crate::storage::{Storage, format_duration, today_date_str};
use std::path::PathBuf;
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchAction {
    RunGui {
        demo: bool,
        open_details: bool,
        theme_override: Option<String>,
        initial_tab: Option<String>,
        db_override: Option<PathBuf>,
    },
    Exit(i32),
}

pub fn parse_and_maybe_handle_cli(args: &[String]) -> LaunchAction {
    let mut demo = false;
    let mut open_details = false;
    let mut theme_override = None;
    let mut initial_tab = None;
    let mut db_override = None;
    let mut stats = false;
    let mut json = false;
    let mut date_arg: Option<String> = None;
    let mut export_csv: Option<PathBuf> = None;
    let mut show_help = false;
    let mut show_version = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => show_help = true,
            "-V" | "--version" => show_version = true,
            "--demo" => demo = true,
            "--details" => open_details = true,
            "--stats" => stats = true,
            "--json" => json = true,
            "--theme" if i + 1 < args.len() => {
                i += 1;
                theme_override = Some(args[i].clone());
            }
            "--tab" if i + 1 < args.len() => {
                i += 1;
                initial_tab = Some(args[i].clone());
            }
            "--date" if i + 1 < args.len() => {
                i += 1;
                date_arg = Some(args[i].clone());
            }
            "--db" if i + 1 < args.len() => {
                i += 1;
                db_override = Some(PathBuf::from(&args[i]));
            }
            "--export-csv" if i + 1 < args.len() => {
                i += 1;
                export_csv = Some(PathBuf::from(&args[i]));
            }
            unknown => {
                attach_parent_console();
                eprintln!("Unknown argument: {unknown}\nRun `screensense --help` for usage.");
                return LaunchAction::Exit(2);
            }
        }
        i += 1;
    }

    if show_help {
        attach_parent_console();
        print_help();
        return LaunchAction::Exit(0);
    }

    if show_version {
        attach_parent_console();
        println!("screensense {}", env!("CARGO_PKG_VERSION"));
        return LaunchAction::Exit(0);
    }

    if stats || export_csv.is_some() {
        attach_parent_console();
        let storage = match open_cli_storage(demo, db_override.as_deref()) {
            Ok(s) => s,
            Err(err) => {
                eprintln!("Failed to open database: {err}");
                return LaunchAction::Exit(1);
            }
        };

        if let Some(out_path) = export_csv {
            match storage.export_csv().and_then(|csv| {
                std::fs::write(&out_path, csv)
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
            }) {
                Ok(()) => {
                    println!("Exported CSV to {}", out_path.display());
                    return LaunchAction::Exit(0);
                }
                Err(err) => {
                    eprintln!("Export failed: {err}");
                    return LaunchAction::Exit(1);
                }
            }
        }

        let target_date = date_arg.unwrap_or_else(today_date_str);
        return match print_stats(&storage, &target_date, json) {
            Ok(()) => LaunchAction::Exit(0),
            Err(err) => {
                eprintln!("Query failed: {err}");
                LaunchAction::Exit(1)
            }
        };
    }

    LaunchAction::RunGui {
        demo,
        open_details,
        theme_override,
        initial_tab,
        db_override,
    }
}

fn open_cli_storage(
    demo: bool,
    db_override: Option<&std::path::Path>,
) -> rusqlite::Result<Storage> {
    if demo {
        let s = Storage::open_in_memory()?;
        s.seed_demo_data(chrono::Local::now().date_naive())?;
        Ok(s)
    } else if let Some(path) = db_override {
        Storage::open_at(path)
    } else {
        Storage::open_default()
    }
}

fn print_stats(storage: &Storage, date: &str, as_json: bool) -> rusqlite::Result<()> {
    let screen = storage.get_daily_summary(date)?;
    let audio = storage.get_daily_audio_summary(date)?;

    if as_json {
        print!(
            "{{\"date\":\"{}\",\"screen_seconds\":{},\"audio_seconds\":{},\"apps\":[",
            json_escape(date),
            screen.total_seconds,
            audio.total_seconds
        );
        for (idx, app) in screen.apps.iter().enumerate() {
            if idx > 0 {
                print!(",");
            }
            print!(
                "{{\"exe\":\"{}\",\"name\":\"{}\",\"seconds\":{}}}",
                json_escape(&app.exe_name),
                json_escape(&app.app_name),
                app.seconds
            );
        }
        print!("],\"audio_apps\":[");
        for (idx, app) in audio.apps.iter().enumerate() {
            if idx > 0 {
                print!(",");
            }
            print!(
                "{{\"exe\":\"{}\",\"name\":\"{}\",\"seconds\":{}}}",
                json_escape(&app.exe_name),
                json_escape(&app.app_name),
                app.seconds
            );
        }
        println!("]}}");
        return Ok(());
    }

    println!(
        "ScreenSense ({date})\n  Screen time: {}\n  Audio time:  {}",
        format_duration(screen.total_seconds),
        format_duration(audio.total_seconds)
    );
    if !screen.apps.is_empty() {
        println!("\nTop apps:");
        for app in screen.apps.iter().take(8) {
            println!("  {:<22} {}", app.app_name, format_duration(app.seconds));
        }
    }
    if !audio.apps.is_empty() {
        println!("\nBackground audio:");
        for app in audio.apps.iter().take(5) {
            println!("  {:<22} {}", app.app_name, format_duration(app.seconds));
        }
    }
    Ok(())
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn attach_parent_console() {
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

fn print_help() {
    println!(
        "ScreenSense {} — Local-first Windows screen time & eye-break widget\n\n\
         USAGE:\n\
         \x20 screensense [OPTIONS]\n\n\
         OPTIONS:\n\
         \x20 --stats                 Print today's screen and audio time to stdout\n\
         \x20 --date YYYY-MM-DD       Query a specific date with --stats\n\
         \x20 --json                  Output --stats as JSON\n\
         \x20 --export-csv <PATH>     Export full local history to CSV\n\
         \x20 --demo                  Launch GUI with isolated sample data (no writes)\n\
         \x20 --details               Open the Insights window on startup\n\
         \x20 --theme <NAME>          Midnight | Emerald | Sunset | Frost\n\
         \x20 --tab <NAME>            today | history | settings\n\
         \x20 --db <PATH>             Use a custom SQLite database path\n\
         \x20 -V, --version           Print version\n\
         \x20 -h, --help              Print help",
        env!("CARGO_PKG_VERSION")
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_flags_without_side_effects() {
        let args = vec![
            "screensense".to_string(),
            "--demo".to_string(),
            "--details".to_string(),
            "--theme".to_string(),
            "Emerald".to_string(),
            "--tab".to_string(),
            "history".to_string(),
        ];
        assert_eq!(
            parse_and_maybe_handle_cli(&args),
            LaunchAction::RunGui {
                demo: true,
                open_details: true,
                theme_override: Some("Emerald".to_string()),
                initial_tab: Some("history".to_string()),
                db_override: None,
            }
        );
    }

    #[test]
    fn escapes_json_strings() {
        assert_eq!(json_escape("a\"b\\c"), "a\\\"b\\\\c");
    }
}

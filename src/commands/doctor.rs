//! Диагностика: конфигурация, журнал и автозапуск — без побочных эффектов.
//!
//! Команда только читает: не переименовывает файлы, не создаёт `.bak`,
//! каталоги и процессы. Чтение конфигурации — через `Config::inspect_file`.

use std::path::Path;

use anyhow::{Context, Result};

use crate::{autostart, config, console};

/// Входные данные отчёта: отделены от системы для тестируемости.
pub(super) struct DoctorInput<'a> {
    pub config_path: &'a Path,
    pub log_path: &'a Path,
    pub program_version: &'a str,
    pub autostart: std::result::Result<bool, String>,
}

/// Строки отчёта и число найденных проблем.
pub(super) fn build_report(input: &DoctorInput) -> (Vec<String>, usize) {
    let mut lines = Vec::new();
    let mut problems = 0usize;

    lines.push("=== Диагностика KeyRemapper ===".to_string());
    lines.push(format!("Версия программы: {}", input.program_version));
    lines.push(format!("Конфигурация: {}", input.config_path.display()));

    match config::Config::inspect_file(input.config_path) {
        Ok(config::LoadOutcome::Loaded(cfg)) => {
            lines.push("  Состояние: OK".to_string());
            lines.push(format!(
                "  Версия схемы: {}",
                version_line(&cfg, input.config_path)
            ));
            lines.push(format!("  Назначений F1–F12: {}", cfg.remappings.len()));
            lines.push(format!(
                "  Дополнительных сочетаний: {}",
                cfg.extra_remappings.len()
            ));
            lines.push(format!("  Автозамен: {}", cfg.hotstrings.len()));
            lines.push(format!(
                "  Резервных копий: {} (хранится до {})",
                config::Config::backup_count_for(input.config_path),
                config::BACKUP_KEEP
            ));
        }
        Ok(config::LoadOutcome::Missing) => {
            lines.push(
                "  Состояние: файл не найден (будет создана конфигурация по умолчанию)".to_string(),
            );
        }
        Ok(config::LoadOutcome::Invalid { error }) => {
            lines.push(format!(
                "  Состояние: ОШИБКА — файл не прошёл проверку: {error}"
            ));
            problems += 1;
        }
        Ok(config::LoadOutcome::Corrupted { error, .. }) => {
            lines.push(format!("  Состояние: ОШИБКА — файл повреждён: {error}"));
            problems += 1;
        }
        Err(err) => {
            // Текст ошибки уже содержит путь и причину — не дублируем
            // «не удалось прочитать файл: не удалось прочитать …».
            lines.push(format!("  Состояние: ОШИБКА — {err:#}"));
            problems += 1;
        }
    }

    lines.push(format!("Журнал: {}", input.log_path.display()));
    match std::fs::metadata(input.log_path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            lines.push("  Файл ещё не создан".to_string());
        }
        Err(err) => {
            lines.push(format!("  Размер: не удалось определить: {err}"));
        }
        Ok(meta) => {
            lines.push(format!(
                "  Размер: {} из {}",
                format_size(meta.len()),
                format_size(crate::logging::MAX_LOG_SIZE)
            ));
        }
    }

    match &input.autostart {
        Ok(true) => lines.push("Автозапуск: включён".to_string()),
        Ok(false) => lines.push("Автозапуск: выключен".to_string()),
        Err(err) => {
            lines.push(format!("Автозапуск: не удалось проверить: {err}"));
            problems += 1;
        }
    }

    if problems == 0 {
        lines.push("Итог: проблем не найдено.".to_string());
    } else {
        lines.push(format!("Итог: обнаружено проблем: {problems}."));
    }

    (lines, problems)
}

/// Строка «Версия схемы»: при миграции добавляется пометка о файле.
fn version_line(config: &config::Config, path: &Path) -> String {
    match raw_version(path) {
        Some(raw) if raw < config.version as u64 => format!(
            "{} (файл: {raw} → миграция в памяти, на диск попадёт при сохранении)",
            config.version
        ),
        _ => format!("{}", config.version),
    }
}

/// Сырая версия схемы из файла; ошибка чтения или отсутствие поля — `None`.
fn raw_version(path: &Path) -> Option<u64> {
    let text = std::fs::read_to_string(path).ok()?;
    let text = text.trim_start_matches('\u{FEFF}');
    serde_json::from_str::<serde_json::Value>(text)
        .ok()?
        .get("version")
        .and_then(serde_json::Value::as_u64)
}

/// JSON-отчёт: те же данные, что и в текстовом, в машиночитаемом виде.
/// Состояние конфигурации: `ok`, `missing`, `invalid`, `corrupted` или
/// `unreadable` (ошибка чтения). Не имеет побочных эффектов.
pub(super) fn build_json_report(input: &DoctorInput) -> (serde_json::Value, usize) {
    use serde_json::{json, Value};

    let mut problems = 0usize;
    let mut config_version = Value::Null;
    let file_version = raw_version(input.config_path)
        .map(Value::from)
        .unwrap_or(Value::Null);
    let mut remappings = 0usize;
    let mut extra_remappings = 0usize;
    let mut hotstrings = 0usize;
    let mut backups = 0usize;

    let state = match config::Config::inspect_file(input.config_path) {
        Ok(config::LoadOutcome::Loaded(cfg)) => {
            config_version = json!(cfg.version);
            remappings = cfg.remappings.len();
            extra_remappings = cfg.extra_remappings.len();
            hotstrings = cfg.hotstrings.len();
            backups = config::Config::backup_count_for(input.config_path);
            "ok"
        }
        Ok(config::LoadOutcome::Missing) => "missing",
        Ok(config::LoadOutcome::Invalid { .. }) => {
            problems += 1;
            "invalid"
        }
        Ok(config::LoadOutcome::Corrupted { .. }) => {
            problems += 1;
            "corrupted"
        }
        // Ошибка чтения (например, нет прав): состояние `unreadable`.
        Err(_) => {
            problems += 1;
            "unreadable"
        }
    };

    let log_bytes = match std::fs::metadata(input.log_path) {
        Ok(meta) => json!(meta.len()),
        Err(_) => Value::Null,
    };

    let autostart = match &input.autostart {
        Ok(flag) => json!(flag),
        Err(_) => {
            problems += 1;
            Value::Null
        }
    };

    let value = json!({
        "program_version": input.program_version,
        "config_path": input.config_path.display().to_string(),
        "config_state": state,
        "config_version": config_version,
        "file_version": file_version,
        "remappings": remappings,
        "extra_remappings": extra_remappings,
        "hotstrings": hotstrings,
        "backups": backups,
        "log_path": input.log_path.display().to_string(),
        "log_bytes": log_bytes,
        "log_max_bytes": crate::logging::MAX_LOG_SIZE,
        "autostart": autostart,
        "problems": problems,
    });
    (value, problems)
}

/// Раскрашивает строку текстового отчёта для вывода в терминал.
///
/// `build_report` остаётся «плоским» (тесты сопоставляют обычные подстроки):
/// цвет применяется только при печати и только когда `color` включён.
fn colorize_report_line(line: &str, color: bool) -> String {
    if !color {
        return line.to_string();
    }
    let c = |text: &str, codes: &str| console::colorize(true, text, codes);
    if line.starts_with("=== Диагностика") {
        return c(line, "1;36");
    }
    if line.contains("ОШИБКА") {
        return line.replace("ОШИБКА", &c("ОШИБКА", "1;31"));
    }
    if line.starts_with("Итог: проблем не найдено.") {
        return c(line, "1;32");
    }
    if line.starts_with("Итог: обнаружено проблем") {
        return c(line, "1;33");
    }
    if line.contains("миграция в памяти") {
        return c(line, "33");
    }
    if line.contains("Состояние: OK") {
        return line.replace("OK", &c("OK", "32"));
    }
    if line.contains("Автозапуск: включён") {
        return line.replace("включён", &c("включён", "32"));
    }
    if line.contains("Автозапуск: выключен") {
        return line.replace("выключен", &c("выключен", "2"));
    }
    // Пути в строках «Конфигурация:» и «Журнал:» — приглушённые.
    for prefix in ["Конфигурация: ", "Журнал: "] {
        if let Some(rest) = line.strip_prefix(prefix) {
            return format!("{prefix}{}", c(rest, "2"));
        }
    }
    line.to_string()
}

/// Человекочитаемый размер файла: байты, килобайты или мегабайты
/// (разделитель — точка).
pub(super) fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} Б")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} КБ", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} МБ", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Печатает отчёт диагностики; `Ok(true)` — проблем не найдено.
/// При `json = true` вместо текста печатается один JSON-объект.
pub fn execute(config: Option<&Path>, profile: Option<&str>, json: bool) -> Result<bool> {
    let config_path = super::resolve_config_path(config, profile);
    let log_path = config::default_log_path();
    let autostart = autostart::is_registered().map_err(|e| format!("{e:#}"));

    let input = DoctorInput {
        config_path: &config_path,
        log_path: &log_path,
        program_version: env!("CARGO_PKG_VERSION"),
        autostart,
    };
    if json {
        let (value, problems) = build_json_report(&input);
        let text = serde_json::to_string_pretty(&value)
            .context("не удалось собрать JSON-отчёт диагностики")?;
        console::print_line(&text);
        return Ok(problems == 0);
    }
    let (lines, problems) = build_report(&input);
    // Цветной слой печати: строки отчёта «плоские», раскраска — только здесь.
    let color = console::supports_color();
    console::print_line(&console::rule(48));
    for line in &lines {
        console::print_line(&colorize_report_line(line, color));
    }
    console::print_line(&console::rule(48));
    Ok(problems == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_report_fields_and_problems() {
        let dir = temp_report_dir("json");
        let config_path = write_v3_config(&dir);
        let log_path = write_log(&dir, 100);

        // Валидный конфиг, автозапуск включён — проблем нет.
        let input = DoctorInput {
            config_path: &config_path,
            log_path: &log_path,
            program_version: "2.0.1",
            autostart: Ok(true),
        };
        let (value, problems) = build_json_report(&input);
        assert_eq!(problems, 0);
        assert_eq!(value["program_version"], "2.0.1");
        assert!(value["config_path"].is_string());
        assert!(value["log_path"].is_string());
        assert_eq!(value["config_state"], "ok");
        assert_eq!(value["config_version"], 3);
        assert_eq!(value["file_version"], 3);
        assert_eq!(value["remappings"], 1);
        assert_eq!(value["extra_remappings"], 1);
        assert_eq!(value["hotstrings"], 1);
        assert_eq!(value["backups"], 0);
        assert_eq!(value["log_bytes"], 100);
        assert_eq!(value["log_max_bytes"], 2 * 1024 * 1024);
        assert_eq!(value["autostart"], true);
        assert_eq!(value["problems"], 0);

        // Миграция v2: config_version 3, file_version 2.
        let migrate = dir.join("migrate.json");
        std::fs::write(
            &migrate,
            r#"{"version": 2, "remappings": {"F5": {"type": "text", "value": "п"}}}"#,
        )
        .unwrap();
        let input = DoctorInput {
            config_path: &migrate,
            log_path: &log_path,
            program_version: "2.0.1",
            autostart: Ok(false),
        };
        let (value, problems) = build_json_report(&input);
        assert_eq!(problems, 0);
        assert_eq!(value["config_state"], "ok");
        assert_eq!(value["config_version"], 3);
        assert_eq!(value["file_version"], 2);
        assert_eq!(value["autostart"], false);

        // Отсутствующий файл — не проблема; версии null.
        let input = DoctorInput {
            config_path: &dir.join("absent.json"),
            log_path: &log_path,
            program_version: "2.0.1",
            autostart: Ok(false),
        };
        let (value, problems) = build_json_report(&input);
        assert_eq!(problems, 0);
        assert_eq!(value["config_state"], "missing");
        assert!(value["config_version"].is_null());
        assert!(value["file_version"].is_null());

        // Битый JSON + ошибка автозапуска — две проблемы, .bak не создаётся.
        let corrupted = dir.join("corrupted.json");
        std::fs::write(&corrupted, "{ это не JSON").unwrap();
        let input = DoctorInput {
            config_path: &corrupted,
            log_path: &log_path,
            program_version: "2.0.1",
            autostart: Err("нет доступа".to_string()),
        };
        let (value, problems) = build_json_report(&input);
        assert_eq!(problems, 2);
        assert_eq!(value["config_state"], "corrupted");
        assert!(value["autostart"].is_null());
        assert_eq!(value["problems"], 2);
        assert!(corrupted.exists(), "исходный файл остаётся на месте");
        let baks: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".bak"))
            .collect();
        assert!(baks.is_empty(), "doctor --json не создаёт .bak");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn colorize_report_line_is_identity_without_color() {
        let lines = [
            "=== Диагностика KeyRemapper ===",
            "  Состояние: OK",
            "  Состояние: ОШИБКА — файл повреждён: x",
            "  Версия схемы: 3 (файл: 2 → миграция в памяти)",
            "Итог: проблем не найдено.",
            "Конфигурация: C:\\x\\config.json",
        ];
        for line in lines {
            assert_eq!(colorize_report_line(line, false), line);
        }
    }

    #[test]
    fn colorize_report_line_wraps_with_ansi() {
        let colored = colorize_report_line("  Состояние: ОШИБКА — файл повреждён: x", true);
        assert!(colored.contains("\x1b[1;31mОШИБКА\x1b[0m"), "{colored:?}");
        let ok = colorize_report_line("  Состояние: OK", true);
        assert!(ok.contains("\x1b[32mOK\x1b[0m"), "{ok:?}");
        let path = colorize_report_line("Конфигурация: C:\\x", true);
        assert!(path.contains("\x1b[2mC:\\x\x1b[0m"), "{path:?}");
        let header = colorize_report_line("=== Диагностика KeyRemapper ===", true);
        assert!(header.starts_with("\x1b[1;36m"), "{header:?}");
        let fine = colorize_report_line("Итог: проблем не найдено.", true);
        assert!(fine.starts_with("\x1b[1;32m"), "{fine:?}");
        let migration = colorize_report_line("  Версия схемы: 3 (миграция в памяти)", true);
        assert!(migration.starts_with("\x1b[33m"), "{migration:?}");
        // Обычная строка без маркеров остаётся без кодов.
        let plain = colorize_report_line("  Файл ещё не создан", true);
        assert_eq!(plain, "  Файл ещё не создан");
    }

    #[test]
    fn format_size_formats_bytes_kb_mb() {
        assert_eq!(format_size(0), "0 Б");
        assert_eq!(format_size(1023), "1023 Б");
        assert_eq!(format_size(1024), "1.0 КБ");
        assert_eq!(format_size(2 * 1024 * 1024), "2.0 МБ");
    }

    /// Временный каталог с валидным конфигом v3 (1 назначение, 1 доп.
    /// сочетание, 1 автозамена) и журналом из `log_len` байт.
    fn temp_report_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("kr-doctor-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_v3_config(dir: &std::path::Path) -> std::path::PathBuf {
        let mut cfg = config::Config::default();
        cfg.remappings.insert(
            config::KeyId::F1,
            config::Remapping::Text {
                value: "привет".to_string(),
            },
        );
        cfg.extra_remappings.push(config::ExtraRemapping {
            keys: "Ctrl+Alt+K".to_string(),
            remapping: config::Remapping::Text {
                value: "доп".to_string(),
            },
        });
        cfg.hotstrings.push(config::Hotstring {
            trigger: ";привет".to_string(),
            value: "Здравствуйте!".to_string(),
        });
        let path = dir.join("config.json");
        std::fs::write(&path, serde_json::to_string_pretty(&cfg).unwrap()).unwrap();
        path
    }

    fn write_log(dir: &std::path::Path, len: usize) -> std::path::PathBuf {
        let path = dir.join("keyremapper.log");
        std::fs::write(&path, vec![b'x'; len]).unwrap();
        path
    }

    #[test]
    fn report_valid_config_with_autostart() {
        let dir = temp_report_dir("valid");
        let config_path = write_v3_config(&dir);
        let log_path = write_log(&dir, 100);

        let input = DoctorInput {
            config_path: &config_path,
            log_path: &log_path,
            program_version: "2.0.1",
            autostart: Ok(true),
        };
        let (lines, problems) = build_report(&input);
        let joined = lines.join("\n");

        assert_eq!(problems, 0, "{joined}");
        assert!(joined.contains("Состояние: OK"), "{joined}");
        assert!(joined.contains("Версия схемы: 3"), "{joined}");
        assert!(joined.contains("Назначений F1–F12: 1"), "{joined}");
        assert!(joined.contains("Дополнительных сочетаний: 1"), "{joined}");
        assert!(joined.contains("Автозамен: 1"), "{joined}");
        assert!(
            joined.contains("Резервных копий: 0 (хранится до 10)"),
            "{joined}"
        );
        assert!(joined.contains("Размер: 100 Б из 2.0 МБ"), "{joined}");
        assert!(joined.contains("Автозапуск: включён"), "{joined}");
        assert!(joined.contains("Итог: проблем не найдено."), "{joined}");

        // Команда ничего не меняет: новых .bak и backups рядом нет.
        let entries: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert!(!entries.iter().any(|n| n.ends_with(".bak")), "{entries:?}");
        assert!(!entries.iter().any(|n| n == "backups"), "{entries:?}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn report_shows_v2_migration_note() {
        let dir = temp_report_dir("migrate");
        let config_path = dir.join("config.json");
        std::fs::write(
            &config_path,
            r#"{"version": 2, "remappings": {"F5": {"type": "text", "value": "привет"}}}"#,
        )
        .unwrap();
        let log_path = dir.join("keyremapper.log");

        let input = DoctorInput {
            config_path: &config_path,
            log_path: &log_path,
            program_version: "2.0.1",
            autostart: Ok(false),
        };
        let (lines, problems) = build_report(&input);
        let joined = lines.join("\n");

        assert_eq!(problems, 0, "{joined}");
        assert!(joined.contains("Состояние: OK"), "{joined}");
        assert!(
            joined.contains(
                "Версия схемы: 3 (файл: 2 → миграция в памяти, на диск попадёт при сохранении)"
            ),
            "{joined}"
        );
        assert!(joined.contains("Файл ещё не создан"), "{joined}");
        assert!(joined.contains("Автозапуск: выключен"), "{joined}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn report_missing_invalid_corrupted_and_autostart_error() {
        let dir = temp_report_dir("cases");
        let log_path = dir.join("keyremapper.log");

        // Нет файла — не проблема.
        let missing = dir.join("absent.json");
        let input = DoctorInput {
            config_path: &missing,
            log_path: &log_path,
            program_version: "2.0.1",
            autostart: Ok(false),
        };
        let (lines, problems) = build_report(&input);
        let joined = lines.join("\n");
        assert_eq!(problems, 0, "{joined}");
        assert!(joined.contains("файл не найден"), "{joined}");
        assert!(!joined.contains("Версия схемы"), "{joined}");

        // Валидный JSON, но конфиг не прошёл проверку (пустой фильтр).
        let invalid = dir.join("invalid.json");
        std::fs::write(
            &invalid,
            r#"{"version": 3, "target_processes": [{"name": null, "path": null, "title_regex": null}]}"#,
        )
        .unwrap();
        let input = DoctorInput {
            config_path: &invalid,
            log_path: &log_path,
            program_version: "2.0.1",
            autostart: Ok(false),
        };
        let (lines, problems) = build_report(&input);
        let joined = lines.join("\n");
        assert_eq!(problems, 1, "{joined}");
        assert!(
            joined.contains("ОШИБКА — файл не прошёл проверку"),
            "{joined}"
        );

        // Битый JSON — повреждён, .bak не создаётся.
        let corrupted = dir.join("corrupted.json");
        std::fs::write(&corrupted, "{ это не JSON").unwrap();
        let input = DoctorInput {
            config_path: &corrupted,
            log_path: &log_path,
            program_version: "2.0.1",
            autostart: Ok(false),
        };
        let (lines, problems) = build_report(&input);
        let joined = lines.join("\n");
        assert_eq!(problems, 1, "{joined}");
        assert!(joined.contains("ОШИБКА — файл повреждён"), "{joined}");
        assert!(corrupted.exists(), "исходный файл остаётся на месте");
        let baks: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".bak"))
            .collect();
        assert!(baks.is_empty(), "doctor не создаёт .bak");

        // Ошибка проверки автозапуска — проблема.
        let config_path = write_v3_config(&dir);
        let input = DoctorInput {
            config_path: &config_path,
            log_path: &log_path,
            program_version: "2.0.1",
            autostart: Err("нет доступа".to_string()),
        };
        let (lines, problems) = build_report(&input);
        let joined = lines.join("\n");
        assert_eq!(problems, 1, "{joined}");
        assert!(
            joined.contains("Автозапуск: не удалось проверить: нет доступа"),
            "{joined}"
        );
        assert!(joined.contains("Итог: обнаружено проблем: 1."), "{joined}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}

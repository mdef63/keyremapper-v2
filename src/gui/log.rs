//! Вкладка «Журнал»: хвост keyremapper.log с обновлением, копированием и фильтрами.

use eframe::egui;

use crate::ui_style::{card, muted, section_header};

/// Сколько последних строк журнала читать за один раз.
pub(super) const LOG_TAIL_LINES: usize = 200;
/// Интервал автообновления журнала.
pub(super) const LOG_REFRESH_INTERVAL: std::time::Duration =
    std::time::Duration::from_millis(1000);

/// Минимальный уровень записей журнала для фильтра.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LogLevelFilter {
    All,
    Error,
    Warn,
    Info,
    Debug,
}

impl LogLevelFilter {
    pub(super) const ALL: [LogLevelFilter; 5] = [
        LogLevelFilter::All,
        LogLevelFilter::Error,
        LogLevelFilter::Warn,
        LogLevelFilter::Info,
        LogLevelFilter::Debug,
    ];

    pub(super) fn title(self) -> &'static str {
        match self {
            LogLevelFilter::All => "Все",
            LogLevelFilter::Error => "ERROR",
            LogLevelFilter::Warn => "WARN",
            LogLevelFilter::Info => "INFO",
            LogLevelFilter::Debug => "DEBUG",
        }
    }
}

/// Последние `max` строк текста (лишние пустые строки в конце не учитываются).
pub(super) fn tail_lines(text: &str, max: usize) -> String {
    let mut lines: Vec<&str> = text.lines().collect();
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    let start = lines.len().saturating_sub(max);
    lines[start..].join("\n")
}

/// Уровень записи env_logger по заголовку `[timestamp LEVEL target]`.
/// Строки без заголовка/уровня → None.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LogLineLevel {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

fn line_level(line: &str) -> Option<LogLineLevel> {
    let rest = line.strip_prefix('[')?;
    let header = rest.split_once(']')?.0;
    for (token, level) in [
        (" ERROR ", LogLineLevel::Error),
        (" WARN ", LogLineLevel::Warn),
        (" INFO ", LogLineLevel::Info),
        (" DEBUG ", LogLineLevel::Debug),
        (" TRACE ", LogLineLevel::Trace),
    ] {
        if header.contains(token) {
            return Some(level);
        }
    }
    None
}

/// Фильтрует строки: подстрока `query` (без учёта регистра; пустая/пробельная —
/// без текстового фильтра) и минимальный уровень:
/// All — все строки; Error — только ERROR; Warn — ERROR+WARN;
/// Info — ERROR+WARN+INFO; Debug — ERROR+WARN+INFO+DEBUG.
/// Строки без уровня и TRACE показываются только в All.
pub(super) fn filter_log(text: &str, query: &str, level: LogLevelFilter) -> String {
    let query = query.trim().to_lowercase();
    text.lines()
        .filter(|line| {
            if !query.is_empty() && !line.to_lowercase().contains(&query) {
                return false;
            }
            match level {
                LogLevelFilter::All => true,
                LogLevelFilter::Error => line_level(line) == Some(LogLineLevel::Error),
                LogLevelFilter::Warn => matches!(
                    line_level(line),
                    Some(LogLineLevel::Error) | Some(LogLineLevel::Warn)
                ),
                LogLevelFilter::Info => matches!(
                    line_level(line),
                    Some(LogLineLevel::Error) | Some(LogLineLevel::Warn) | Some(LogLineLevel::Info)
                ),
                LogLevelFilter::Debug => matches!(
                    line_level(line),
                    Some(LogLineLevel::Error)
                        | Some(LogLineLevel::Warn)
                        | Some(LogLineLevel::Info)
                        | Some(LogLineLevel::Debug)
                ),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Пора ли перечитывать журнал при автообновлении.
pub(super) fn auto_refresh_due(
    enabled: bool,
    on_log_tab: bool,
    elapsed: std::time::Duration,
) -> bool {
    enabled && on_log_tab && elapsed >= LOG_REFRESH_INTERVAL
}

impl super::GuiApp {
    /// Читает последние LOG_TAIL_LINES строк журнала; файл отсутствует — не ошибка.
    pub(super) fn reload_log(&mut self) {
        let path = crate::config::default_log_path();
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let tail = tail_lines(&text, LOG_TAIL_LINES);
        self.log_text = if tail.trim().is_empty() {
            "Журнал пуст или ещё не создан".to_string()
        } else {
            tail
        };
        self.log_loaded = true;
        self.log_last_refresh = Some(std::time::Instant::now());
    }

    /// Вкладка «Журнал»: хвост журнала с обновлением, копированием и фильтрами.
    pub(super) fn draw_log_tab(&mut self, ui: &mut egui::Ui) {
        if !self.log_loaded {
            // Файл читаем один раз при открытии; дальше — по кнопке или автообновлению.
            self.reload_log();
        }
        let path = crate::config::default_log_path();
        let filtered = filter_log(&self.log_text, &self.log_filter_text, self.log_filter_level);
        let shown = filtered.lines().count();
        card(ui, |ui| {
            section_header(ui, "Журнал", |ui| {
                if ui.button("Обновить").clicked() {
                    self.reload_log();
                }
                if ui
                    .checkbox(&mut self.log_auto_refresh, "Автообновление")
                    .changed()
                    && self.log_auto_refresh
                {
                    self.reload_log();
                }
                if ui
                    .add_enabled(!filtered.trim().is_empty(), egui::Button::new("Копировать"))
                    .clicked()
                {
                    ui.ctx().copy_text(filtered.clone());
                    self.state
                        .set_status((true, "Журнал скопирован в буфер обмена".to_string()));
                }
                #[cfg(windows)]
                {
                    if ui.button("Открыть папку").clicked() {
                        if let Some(dir) = path.parent() {
                            let _ = std::process::Command::new("explorer").arg(dir).spawn();
                        }
                    }
                    if ui.button("Открыть файл").clicked() {
                        let _ = std::process::Command::new("notepad").arg(&path).spawn();
                    }
                }
            });
            ui.add_space(2.0);
            muted(ui, format!("Файл: {}", path.display()));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Поиск:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.log_filter_text).desired_width(220.0),
                );
                egui::ComboBox::from_id_source("log_level_filter")
                    .selected_text(self.log_filter_level.title())
                    .show_ui(ui, |ui| {
                        for level in LogLevelFilter::ALL {
                            ui.selectable_value(&mut self.log_filter_level, level, level.title());
                        }
                    });
                muted(ui, format!("Показано строк: {shown}"));
            });
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if filtered.trim().is_empty() {
                        if self.log_text.trim().is_empty() {
                            muted(ui, "Журнал пуст или ещё не создан");
                        } else {
                            muted(ui, "Нет строк по фильтру");
                        }
                    } else {
                        ui.label(egui::RichText::new(&filtered).monospace());
                    }
                });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_lines_keeps_last_lines() {
        let text: Vec<String> = (1..=250).map(|n| format!("строка {n}")).collect();
        let text = text.join("\n");
        let tail = tail_lines(&text, 200);
        let lines: Vec<&str> = tail.lines().collect();
        assert_eq!(lines.len(), 200);
        assert_eq!(lines[0], "строка 51");
        assert_eq!(lines[199], "строка 250");

        assert_eq!(tail_lines("короткий\ntекст", 200), "короткий\ntекст");
        assert_eq!(tail_lines("", 200), "");
    }

    #[test]
    fn filter_log_by_text_ignores_case() {
        let text = "[2026-12-21T10:00:00Z INFO  keyremapper] Автозамена сработала\n[2026-12-21T10:00:01Z ERROR keyremapper] ошибка перехвата\n  продолжение без заголовка";
        let filtered = filter_log(text, "АВТОЗАМЕНА", LogLevelFilter::All);
        assert_eq!(filtered.lines().count(), 1);
        assert!(filtered.contains("Автозамена сработала"));

        assert_eq!(filter_log(text, "", LogLevelFilter::All), text);
        assert_eq!(filter_log(text, "   ", LogLevelFilter::All), text);
        assert_eq!(filter_log(text, "ничего-такого", LogLevelFilter::All), "");
        // Строки без уровня находятся текстовым фильтром в режиме All.
        let continuation = filter_log(text, "продолжение", LogLevelFilter::All);
        assert_eq!(continuation, "  продолжение без заголовка");
    }

    #[test]
    fn filter_log_by_level() {
        let error = "[2026-12-21T10:00:00Z ERROR keyremapper] сбой";
        let warn = "[2026-12-21T10:00:01Z WARN  keyremapper] предупреждение";
        let info = "[2026-12-21T10:00:02Z INFO  keyremapper] старт";
        let debug = "[2026-12-21T10:00:03Z DEBUG keyremapper] отладка";
        let trace = "[2026-12-21T10:00:04Z TRACE keyremapper] трассировка";
        let continuation = "  продолжение без заголовка";
        let text = [error, warn, info, debug, trace, continuation].join("\n");

        assert_eq!(filter_log(&text, "", LogLevelFilter::All), text);
        assert_eq!(filter_log(&text, "", LogLevelFilter::Error), error);
        assert_eq!(filter_log(&text, "", LogLevelFilter::Warn), format!("{error}\n{warn}"));
        assert_eq!(filter_log(&text, "", LogLevelFilter::Info), format!("{error}\n{warn}\n{info}"));
        // Debug виден в режиме Debug; TRACE и строка без заголовка скрыты.
        assert_eq!(
            filter_log(&text, "", LogLevelFilter::Debug),
            format!("{error}\n{warn}\n{info}\n{debug}")
        );
        // Сочетание уровня и текстового запроса.
        assert_eq!(filter_log(&text, "предупреждение", LogLevelFilter::Warn), warn);
    }

    #[test]
    fn auto_refresh_due_requires_enabled_and_log_tab() {
        let second = std::time::Duration::from_secs(1);
        assert!(auto_refresh_due(true, true, second));
        assert!(auto_refresh_due(true, true, std::time::Duration::from_millis(1001)));
        assert!(!auto_refresh_due(true, true, std::time::Duration::from_millis(999)));
        assert!(!auto_refresh_due(false, true, std::time::Duration::from_secs(5)));
        assert!(!auto_refresh_due(true, false, std::time::Duration::from_secs(5)));
    }
}
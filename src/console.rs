use std::io::{self, BufRead, IsTerminal, Write};

/// Включает UTF-8 и виртуальные ANSI-последовательности в консоли Windows.
///
/// Без UTF-8 русский текст в выводе и вводе превращается в «кракозябры»,
/// поскольку консоль по умолчанию использует OEM-кодовую страницу.
/// Без `ENABLE_VIRTUAL_TERMINAL_PROCESSING` коды цвета печатались бы
/// текстом вместо окраски.
pub fn init() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Console::{
            CONSOLE_MODE, ENABLE_PROCESSED_OUTPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING,
            GetConsoleMode, GetStdHandle, SetConsoleCP, SetConsoleMode, SetConsoleOutputCP,
            STD_OUTPUT_HANDLE,
        };
        const CP_UTF8: u32 = 65001;
        let _ = SetConsoleOutputCP(CP_UTF8);
        let _ = SetConsoleCP(CP_UTF8);

        // Цветной режим консоли включаем только если удалось прочитать
        // текущий режим: для перенаправленного вывода это не нужно.
        if let Ok(handle) = GetStdHandle(STD_OUTPUT_HANDLE) {
            let mut mode = CONSOLE_MODE(0);
            if GetConsoleMode(handle, &mut mode).is_ok() {
                let _ = SetConsoleMode(
                    handle,
                    CONSOLE_MODE(
                        mode.0 | ENABLE_PROCESSED_OUTPUT.0 | ENABLE_VIRTUAL_TERMINAL_PROCESSING.0,
                    ),
                );
            }
        }
    }

    let _ = io::stdout().flush();
}

// ---------------------------------------------------------------------------
// Лёгкие ANSI-стили. Коды отключаются, если вывод не в терминал или задан
// NO_COLOR: в файл или пайп не должны попадать управляющие последовательности.
// ---------------------------------------------------------------------------

/// Разрешён ли цветной вывод: терминал + отсутствие `NO_COLOR`.
pub fn supports_color() -> bool {
    color_enabled(io::stdout().is_terminal(), std::env::var_os("NO_COLOR"))
}

/// Чистая проверка правила цвета (тестируется без изменения окружения).
fn color_enabled(is_tty: bool, no_color: Option<std::ffi::OsString>) -> bool {
    is_tty && no_color.map(|value| value.is_empty()).unwrap_or(true)
}

/// Оборачивает текст в ANSI-код `codes`, если цвет разрешён.
fn style(text: &str, codes: &str) -> String {
    style_with(supports_color(), text, codes)
}

/// `style` с явным флагом цвета — для детерминированной проверки кодов.
fn style_with(enabled: bool, text: &str, codes: &str) -> String {
    if text.is_empty() || !enabled {
        return text.to_string();
    }
    format!("\x1b[{codes}m{text}\x1b[0m")
}

/// Окраска текста с явным флагом цвета — для тестируемых форматтеров
/// (отчёты печатаются цветным слоем поверх обычных строк).
pub fn colorize(enabled: bool, text: &str, codes: &str) -> String {
    style_with(enabled, text, codes)
}

/// Жирный текст.
pub fn bold(text: &str) -> String {
    style(text, "1")
}

/// Приглушённый текст (пути, коды Unicode).
pub fn dim(text: &str) -> String {
    style(text, "2")
}

/// Зелёный текст (успех, «включено», OK).
pub fn green(text: &str) -> String {
    style(text, "32")
}

/// Красный текст (ошибки).
pub fn red(text: &str) -> String {
    style(text, "31")
}

/// Жёлтый текст (предупреждения, несохранённые изменения).
pub fn yellow(text: &str) -> String {
    style(text, "33")
}

/// Голубой текст (заголовки таблиц).
pub fn cyan(text: &str) -> String {
    style(text, "36")
}

/// Горизонтальная линия из Unicode-символов для отчётов и меню.
pub fn rule(width: usize) -> String {
    "─".repeat(width)
}

/// Читает строку из stdin. `None` означает конец ввода (EOF) или ошибку чтения.
pub fn read_line() -> Option<String> {
    let mut line = String::new();
    match io::stdin().lock().read_line(&mut line) {
        Ok(0) => None,
        Ok(_) => Some(strip_newline(&line)),
        Err(err) => {
            log::error!("ошибка чтения ввода: {err}");
            None
        }
    }
}

fn strip_newline(line: &str) -> String {
    line.trim_end_matches(['\r', '\n']).to_string()
}

/// Печатает строку и сразу сбрасывает буфер.
pub fn print_line(text: &str) {
    println!("{text}");
    let _ = io::stdout().flush();
}

/// Запрашивает число в диапазоне `min..=max`. Повторяет запрос при неверном вводе.
///
/// Возвращает `None` при EOF, чтобы меню не зацикливалось на закрытом stdin.
pub fn read_number_in_range(prompt: &str, min: usize, max: usize) -> Option<usize> {
    if min > max {
        log::error!("неверный диапазон для запроса числа: {min}..{max}");
        return None;
    }
    loop {
        print_line(prompt);
        let raw = read_line()?;
        let raw = raw.trim();
        match raw.parse::<usize>() {
            Ok(value) if (min..=max).contains(&value) => return Some(value),
            _ => print_line(&format!("введите число от {min} до {max}")),
        }
    }
}

/// Запрашивает произвольный текст. Пустая строка разрешена, если `allow_empty`.
pub fn read_text(prompt: &str, allow_empty: bool) -> Option<String> {
    loop {
        print_line(prompt);
        let raw = read_line()?;
        let value = raw.trim().to_string();
        if value.is_empty() && !allow_empty {
            print_line("значение не может быть пустым");
            continue;
        }
        return Some(value);
    }
}

/// Подтверждение действия: да/нет.
pub fn confirm(prompt: &str, default_yes: bool) -> Option<bool> {
    let hint = if default_yes { "[Д/н]" } else { "[д/Н]" };
    loop {
        print_line(&format!("{prompt} {hint} "));
        let Some(raw) = read_line() else {
            return Some(default_yes);
        };
        match raw.trim().to_ascii_lowercase().as_str() {
            "" => return Some(default_yes),
            "д" | "да" | "y" | "yes" => return Some(true),
            "н" | "нет" | "n" | "no" => return Some(false),
            _ => print_line("введите «д» (да) или «н» (нет)"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_enabled_requires_tty_and_no_no_color() {
        // Не терминал — цвет выключен даже без NO_COLOR.
        assert!(!color_enabled(false, None));
        assert!(!color_enabled(false, Some(std::ffi::OsString::new())));
        // Терминал без NO_COLOR — цвет разрешён.
        assert!(color_enabled(true, None));
        // NO_COLOR с любым непустым значением выключает цвет.
        assert!(!color_enabled(
            true,
            Some(std::ffi::OsString::from("1"))
        ));
        assert!(!color_enabled(
            true,
            Some(std::ffi::OsString::from("любой-значение"))
        ));
        // Пустое значение NO_COLOR (нет переменной) цвет не выключает.
        assert!(color_enabled(true, Some(std::ffi::OsString::new())));
    }

    #[test]
    fn rule_repeats_unicode_dash() {
        assert_eq!(rule(3), "───");
        assert_eq!(rule(0), "");
    }

    #[test]
    fn style_wraps_only_when_color_supported() {
        // Явный флаг: коды ANSI добавляются только при включённом цвете.
        assert_eq!(style_with(true, "x", "31"), "\x1b[31mx\x1b[0m");
        assert_eq!(style_with(false, "x", "31"), "x");
        // Пустой текст никогда не оборачивается.
        assert_eq!(style_with(true, "", "31"), "");
        // Хелперы при выключенном цвете (stdout — пайп в cargo test)
        // не должны добавлять коды.
        if !supports_color() {
            assert_eq!(green("ошибка"), "ошибка");
            assert_eq!(red("ошибка"), "ошибка");
            assert_eq!(bold("итог"), "итог");
        }
    }
}
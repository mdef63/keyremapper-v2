//! Запуск внешних программ, файлов, папок и URL.

use anyhow::{bail, Result};

/// Открывает программу, файл, папку или URL.
/// Пустой путь и NUL в строках — ошибка до обращения к ОС.
pub fn launch(path: &str, args: Option<&str>, working_dir: Option<&str>) -> Result<()> {
    if path.trim().is_empty() {
        bail!("путь запуска не может быть пустым");
    }
    if path.contains('\0') {
        bail!("путь запуска содержит недопустимый символ NUL");
    }
    let args = args.map(str::trim).filter(|a| !a.is_empty());
    if args.is_some_and(|a| a.contains('\0')) {
        bail!("аргументы запуска содержат недопустимый символ NUL");
    }
    let working_dir = working_dir.map(str::trim).filter(|d| !d.is_empty());
    if working_dir.is_some_and(|d| d.contains('\0')) {
        bail!("рабочий каталог запуска содержит недопустимый символ NUL");
    }

    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let operation = windows::core::w!("open");
        let file = HSTRING::from(path);
        let parameters = args.map(HSTRING::from);
        let directory = working_dir.map(HSTRING::from);
        let empty = HSTRING::from("");
        let result = unsafe {
            ShellExecuteW(
                None,
                operation,
                &file,
                parameters.as_ref().unwrap_or(&empty),
                directory.as_ref().unwrap_or(&empty),
                SW_SHOWNORMAL,
            )
        };
        // HINSTANCE — обёртка над *mut c_void; ошибки обозначены значениями ≤ 32.
        let code = result.0 as isize;
        if code > 32 {
            Ok(())
        } else {
            bail!("не удалось запустить {path:?}: ShellExecuteW вернул код {code}")
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (args, working_dir);
        bail!("запуск внешних программ поддерживается только в Windows")
    }
}

#[cfg(test)]
mod tests {
    use super::launch;

    #[test]
    fn rejects_empty_path_and_nul_without_os_call() {
        // Проверка выполняется до обращения к ОС — работает на любой платформе.
        assert!(launch("", None, None).is_err());
        assert!(launch("   ", None, None).is_err());
        assert!(launch("notepad.exe\0", None, None).is_err());
        assert!(launch("notepad.exe", Some("a\0b"), None).is_err());
        assert!(launch("notepad.exe", None, Some("c\0d")).is_err());
    }
}

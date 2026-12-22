//! Глобальный перехват клавиш с подавлением нажатия (Windows).
//!
//! `rdev::listen` только наблюдает за клавишами и всегда пропускает их дальше
//! через `CallNextHookEx`, поэтому нажатие получало и активное окно: браузер
//! параллельно обновлял страницу по F5 или открывал DevTools по F12. Здесь
//! собственный low-level hook, который для обработанных нажатий возвращает 1 —
//! система не доставляет такое нажатие активному окну.
//!
//! Вся логика решений (какие клавиши подавлять, какие замены запускать)
//! вынесена в обработчик [`crate::hook::raw_key_handler`]; этот модуль —
//! Win32-обвязка: hook, горячая клавиша переключения, значок в трее и
//! message loop.

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use anyhow::{Context, Result};
use windows::Win32::Foundation::{
    HINSTANCE, HWND, LPARAM, LRESULT, WAIT_FAILED, WAIT_TIMEOUT, WPARAM,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, MsgWaitForMultipleObjects, PeekMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, MSG, PM_REMOVE,
    QS_ALLINPUT, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::hook::{HookEvent, PressedKeys, RawDecision, RawKeyDown};
use crate::hotkey::HotkeySpec;

/// Старший бит возврата `GetAsyncKeyState`: клавиша сейчас нажата.
const KEY_DOWN_BIT: u16 = 0x8000;

/// Флаг «событие внедрено приложением» (наши же нажатия из enigo).
/// Их не обрабатываем: иначе вставка результата автозамены сама
/// запускала бы автозамену и портила буфер.
const LLKHF_INJECTED: u32 = 0x10;

/// Callback' хука дольше этого времени — предупреждаем: система снимает
/// «тормозящий» low-level hook (LowLevelHooksTimeout), и перехват молча
/// перестаёт работать.
const SLOW_CALLBACK_MS: u128 = 150;

/// Интервал плановой пераустановки hook: если система уже сняла его,
/// перехват восстанавливается на следующей проверке.
const HOOK_REFRESH_INTERVAL_MS: u32 = 60_000;

/// О медленном callback'е предупреждаем один раз, чтобы журнал не засорялся.
static SLOW_CALLBACK_WARNED: AtomicBool = AtomicBool::new(false);

/// Состояние хука. Колбэк не может захватывать переменные, поэтому указатель
/// хранится в статике и устанавливается до установки хука.
struct HookContext {
    handler: Box<dyn Fn(RawKeyDown) -> RawDecision + Send + Sync>,
    sender: mpsc::Sender<HookEvent>,
    /// Включён ли перехват. Переключается горячей клавишей из настроек
    /// (`settings.toggle_hotkey`) и значком в трее.
    enabled: Arc<AtomicBool>,
    /// Горячая клавиша переключения: конфигурация читается под блокировкой,
    /// потому что перезагружается вместе с конфиг-файлом.
    hotkey: Arc<RwLock<HotkeySpec>>,
    /// Зажатые клавиши: нажатие уже существующей клавиши — автоповтор.
    pressed: Mutex<PressedKeys>,
}

static CONTEXT: AtomicPtr<HookContext> = AtomicPtr::new(std::ptr::null_mut());
static HOOK_HANDLE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

/// Проверяет, нажата ли клавиша с указанным виртуальным кодом прямо сейчас.
fn key_is_down(vk: u32) -> bool {
    // Приведение к u16 корректно для любой разрядности возврата: нужный бит
    // лежит в младших 16 битах.
    unsafe { (GetAsyncKeyState(vk as i32) as u16) & KEY_DOWN_BIT != 0 }
}

unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let hook = HHOOK(HOOK_HANDLE.load(Ordering::Acquire));
    let pass = || CallNextHookEx(hook, code, wparam, lparam);

    if code != HC_ACTION as i32 {
        return pass();
    }

    let message = wparam.0 as u32;
    let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);

    let context = CONTEXT.load(Ordering::Acquire);
    if context.is_null() {
        return pass();
    }
    let context = &*context;

    // Отпускание клавиши: убираем из учёта зажатых и всегда пропускаем дальше.
    if message == WM_KEYUP || message == WM_SYSKEYUP {
        context
            .pressed
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .on_up(info.vkCode);
        return pass();
    }

    // Нас интересуют только нажатия.
    if message != WM_KEYDOWN && message != WM_SYSKEYDOWN {
        return pass();
    }

    // Горячая клавиша переключения перехвата (из `settings.toggle_hotkey`).
    // Проверяем до фильтра внедрённых нажатий и подавляем, чтобы система
    // не отработала по комбинации сама (например, DevTools).
    {
        let spec = context.hotkey.read().unwrap_or_else(|err| err.into_inner());
        let modifier_vks = spec.modifier_vks();
        let key_vk = spec.key.vk();
        drop(spec);
        let pressed = info.vkCode == key_vk && modifier_vks.iter().all(|vk| key_is_down(*vk));
        if pressed {
            // Автоповтор зажатой комбинации: подавляем клавишу, но не
            // переключаем перехват — иначе удержание «мигает» режимом.
            // Отпускание обрабатывается выше (WM_KEYUP → on_up).
            let is_repeat = context
                .pressed
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .on_down(info.vkCode);
            if is_repeat {
                return LRESULT(1);
            }
            let now_enabled = context.enabled.fetch_xor(true, Ordering::AcqRel);
            // Новое значение — противоположное предыдущему. Журнал и значок
            // трея обновляет рабочий поток: запись на диск и перерисовка
            // GDI в callback'е могли затянуть обработку до снятия hook'а
            // системой (LowLevelHooksTimeout).
            if context
                .sender
                .send(HookEvent::Toggled {
                    enabled: !now_enabled,
                })
                .is_err()
            {
                log::error!("рабочий поток обработки завершился, перехват остановлен");
            }
            return LRESULT(1);
        }
    }

    // Наши собственные нажатия (вставка текста, Backspace при автозамене).
    if info.flags.0 & LLKHF_INJECTED != 0 {
        return pass();
    }

    // Перехват выключен: пропускаем все нажатия как есть.
    if !context.enabled.load(Ordering::Acquire) {
        return pass();
    }

    // Автоповтор: клавиша уже была зажата — помечаем нажатие как repeat.
    let repeat = context
        .pressed
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .on_down(info.vkCode);

    let raw = RawKeyDown {
        vk: info.vkCode,
        scan: info.scanCode,
        repeat,
    };
    // Замедление обработчика — ранний признак того, что система скоро
    // снимет hook по LowLevelHooksTimeout.
    let started = Instant::now();
    let decision = (context.handler)(raw);
    let elapsed_ms = started.elapsed().as_millis();
    if elapsed_ms >= SLOW_CALLBACK_MS && !SLOW_CALLBACK_WARNED.swap(true, Ordering::AcqRel) {
        log::warn!(
            "обработчик нажатия занял {elapsed_ms} мс — тормозящий hook система может снять автоматически (LowLevelHooksTimeout); перехват восстановится плановой пераустановкой"
        );
    }
    match decision {
        RawDecision::Pass => pass(),
        RawDecision::Key(key) => {
            // Нажатое обработано: подавляем его, чтобы активное окно не сработало
            // по собственной горячей клавише (обновление страницы, DevTools и т.п.).
            log::debug!("{key}: нажатие подавлено, активное окно его не получит");
            if context.sender.send(HookEvent::Key(key)).is_err() {
                log::error!("рабочий поток обработки завершился, перехват остановлен");
            }
            LRESULT(1)
        }
        RawDecision::Extra { keys } => {
            // Нажатое обработано: подавляем, чтобы активное окно не сработало
            // по собственному сочетанию.
            log::debug!("{keys}: нажатие подавлено, активное окно его не получит");
            if context.sender.send(HookEvent::Extra { keys }).is_err() {
                log::error!("рабочий поток обработки завершился, перехват остановлен");
            }
            LRESULT(1)
        }
        RawDecision::Expand {
            backspaces,
            text,
            send_enter,
        } => {
            // Разделитель, запустивший замену, подавляем: он будет повторён
            // рабочим потоком в составе вставленного текста.
            if context
                .sender
                .send(HookEvent::Hotstring {
                    backspaces,
                    text,
                    send_enter,
                })
                .is_err()
            {
                log::error!("рабочий поток обработки завершился, перехват остановлен");
            }
            LRESULT(1)
        }
    }
}

/// Плановая пераустановка hook'а.
///
/// Если система молча сняла «тормозящий» low-level hook
/// (LowLevelHooksTimeout), перехват до этой проверки не восстанавливался.
/// Вызывается из потока message loop'а — hook работает только в контексте
/// установившего его потока. Снятый системой hook отцепляется безвредно.
fn refresh_hook() {
    unsafe {
        let old = HHOOK(HOOK_HANDLE.load(Ordering::Acquire));
        if !old.0.is_null() {
            let _ = UnhookWindowsHookEx(old);
        }
        match SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), HINSTANCE::default(), 0) {
            Ok(hook) => {
                HOOK_HANDLE.store(hook.0, Ordering::Release);
                log::debug!("hook перехвата переустановлен (плановая проверка)");
            }
            Err(err) => {
                // Hook не установлен до следующей проверки: ошибки видны
                // по отсутствию реакции клавиш и по этой записи.
                log::error!("не удалось переустановить hook перехвата клавиш: {err}");
            }
        }
    }
}

/// Устанавливает перехватчик и блокирует поток message loop'ом до выхода.
///
/// `handler` принимает решение по каждому нажатию; `enabled` — общее
/// состояние перехвата (горячая клавиша переключения и значок в трее);
/// `hotkey` — разобранная горячая клавиша переключения; `notifications` —
/// флаг уведомления при переключении; `config_path` — путь к конфигурации
/// для пункта меню «Открыть папку с конфигурацией».
pub fn run(
    handler: impl Fn(RawKeyDown) -> RawDecision + Send + Sync + 'static,
    sender: mpsc::Sender<HookEvent>,
    enabled: Arc<AtomicBool>,
    hotkey: Arc<RwLock<HotkeySpec>>,
    notifications: Arc<AtomicBool>,
    config_path: PathBuf,
    profile_switch: Option<Box<dyn Fn(Option<String>) + Send + Sync>>,
) -> Result<()> {
    let tray_enabled = Arc::clone(&enabled);
    let tray_notifications = Arc::clone(&notifications);
    let tray_config_path = config_path.clone();

    let context = Box::new(HookContext {
        handler: Box::new(handler),
        sender,
        enabled,
        hotkey,
        pressed: Mutex::new(PressedKeys::default()),
    });
    CONTEXT.store(Box::into_raw(context), Ordering::Release);

    unsafe {
        // Значок трея обслуживается message loop'ом этого же потока,
        // поэтому создаётся до цикла разбора сообщений.
        if let Err(err) = crate::tray::install(
            tray_enabled,
            tray_notifications,
            tray_config_path,
            profile_switch,
        ) {
            log::warn!("не удалось создать значок в трее: {err:#}");
        }

        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), HINSTANCE::default(), 0)
            .context("не удалось установить перехватчик клавиш")?;
        HOOK_HANDLE.store(hook.0, Ordering::Release);

        // Low-level hook вызывается в контексте установившего его потока,
        // поэтому этот поток обязан качать сообщения. Цикл — PeekMessage
        // плюс ожидание с таймаутом: QS_ALLINPUT будит поток на новые
        // сообщения/ввод (включая доставку hook callback и сообщения трея),
        // а срабатывание таймаута служит плановой проверкой hook'а
        // (см. [`refresh_hook`]).
        let mut message = MSG::default();
        loop {
            let mut quit = false;
            while PeekMessageW(&mut message, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    quit = true;
                    break;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            if quit {
                break;
            }
            let wait =
                MsgWaitForMultipleObjects(None, false, HOOK_REFRESH_INTERVAL_MS, QS_ALLINPUT);
            if wait == WAIT_TIMEOUT {
                refresh_hook();
            } else if wait == WAIT_FAILED {
                log::error!("MsgWaitForMultipleObjects завершился с ошибкой");
                break;
            }
            // Возврат по сообщению/вводу — просто продолжаем цикл:
            // сообщения разбираются сверху.
        }

        // Снимаем hook до освобождения контекста и просим рабочий поток
        // завершиться, закрыв канал (sender живёт в HookContext).
        let handle = HOOK_HANDLE.swap(std::ptr::null_mut(), Ordering::AcqRel);
        if !handle.is_null() {
            let _ = UnhookWindowsHookEx(HHOOK(handle));
        }
        crate::tray::uninstall();
        let context = CONTEXT.swap(std::ptr::null_mut(), Ordering::AcqRel);
        if !context.is_null() {
            drop(Box::from_raw(context));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_state_starts_enabled_and_flips() {
        let enabled = Arc::new(AtomicBool::new(true));
        assert!(
            enabled.load(Ordering::Acquire),
            "по умолчанию перехват включён"
        );

        // Логика переключения из keyboard_hook: fetch_xor(true) возвращает
        // предыдущее значение.
        let was_enabled = enabled.fetch_xor(true, Ordering::AcqRel);
        assert!(was_enabled);
        assert!(
            !enabled.load(Ordering::Acquire),
            "после переключения выключен"
        );

        let was_enabled = enabled.fetch_xor(true, Ordering::AcqRel);
        assert!(!was_enabled);
        assert!(
            enabled.load(Ordering::Acquire),
            "после повторного переключения включён"
        );
    }
}

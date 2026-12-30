//! GUI-интерфейс для настройки клавиш, целевых процессов и параметров.
//!
//! Использует egui/eframe. Конфигурация держится в памяти до нажатия
//! «Сохранить и закрыть» или «Сохранить», затем пишется атомарно в файл.

mod hotstrings;
mod keys;
mod log;
mod processes;
mod settings;

use eframe::egui;

use crate::config::{
    is_key_enabled, Config, ExtraRemapping, HotkeyKey, KeyId, LoadOutcome, Modifier, Remapping,
};
use crate::ui_style::{
    apply_theme, card, danger_button, extra_keycap, hint, keycap, primary_button, semibold, tokens,
};

/// Читает текст из системного буфера обмена (нормализуя переводы строк).
pub(super) fn clipboard_text() -> Option<String> {
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.get_text())
        .ok()
        .map(|text| text.replace("\r\n", "\n"))
        .filter(|text| !text.is_empty())
}

/// Физические сочетания клавиш за кадр. Нужны как обход особенности
/// egui-winit 0.27: на нелатинской раскладке logical_key становится
/// кириллицей, и Ctrl+V/C/X/A/S/Z не доходят до egui.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct PhysicalShortcuts {
    paste: bool,
    copy: bool,
    cut: bool,
    select_all: bool,
    save: bool,
    undo: bool,
    redo: bool,
    zoom_in: bool,
    zoom_out: bool,
    zoom_reset: bool,
    tab: Option<usize>,
}

/// Опрашивает физическое состояние клавиш (только когда окно в фокусе).
#[cfg(windows)]
fn poll_physical_shortcuts(previous: &mut u32) -> PhysicalShortcuts {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    // Ctrl, Shift, Alt, V, Insert, S, Z, =, -, 0, 1..6, C, X, A.
    const KEYS: [i32; 19] = [
        0x11, 0x10, 0x12, 0x56, 0x2D, 0x53, 0x5A, 0xBB, 0xBD, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35,
        0x36, 0x43, 0x58, 0x41,
    ];
    let ours = unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            false
        } else {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            pid == std::process::id()
        }
    };
    if !ours {
        *previous = 0;
        return PhysicalShortcuts::default();
    }
    let mut now = 0u32;
    for (index, vk) in KEYS.iter().enumerate() {
        let down = (unsafe { GetAsyncKeyState(*vk) } as u16 & 0x8000) != 0;
        if down {
            now |= 1 << index;
        }
    }
    let pressed = now & !*previous;
    *previous = now;
    let down = |index: usize| now & (1 << index) != 0;
    let edge = |index: usize| pressed & (1 << index) != 0;
    let ctrl = down(0);
    let shift = down(1);
    let tab = if ctrl {
        (10..16).find(|index| edge(*index)).map(|index| index - 10)
    } else {
        None
    };
    PhysicalShortcuts {
        paste: (ctrl && edge(3)) || (shift && edge(4)),
        copy: ctrl && edge(16),
        cut: ctrl && edge(17),
        select_all: ctrl && edge(18),
        save: ctrl && edge(5),
        undo: ctrl && !shift && edge(6),
        redo: ctrl && shift && edge(6),
        zoom_in: ctrl && edge(7),
        zoom_out: ctrl && edge(8),
        zoom_reset: ctrl && edge(9),
        tab,
    }
}

#[cfg(not(windows))]
fn poll_physical_shortcuts(previous: &mut u32) -> PhysicalShortcuts {
    *previous = 0;
    PhysicalShortcuts::default()
}

/// Добавляет egui-события редактирования для физических Ctrl+V/C/X/A, если
/// egui-winit их не сгенерировал (нелатинская раскладка).
fn inject_physical_editing(ctx: &egui::Context, shortcuts: &PhysicalShortcuts) {
    if shortcuts.paste
        && !ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))))
    {
        if let Some(text) = clipboard_text() {
            ctx.input_mut(|i| i.events.push(egui::Event::Paste(text)));
        }
    }
    if shortcuts.copy && !ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
        ctx.input_mut(|i| i.events.push(egui::Event::Copy));
    }
    if shortcuts.cut && !ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Cut))) {
        ctx.input_mut(|i| i.events.push(egui::Event::Cut));
    }
    if shortcuts.select_all {
        let exists = ctx.input(|i| {
            i.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::A,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.command
                )
            })
        });
        if !exists {
            ctx.input_mut(|i| {
                i.events.push(egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: Some(egui::Key::A),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers {
                        alt: false,
                        ctrl: true,
                        shift: false,
                        mac_cmd: false,
                        command: true,
                    },
                });
            });
        }
    }
}

/// Активная вкладка центральной панели.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Key,
    Hotstrings,
    Processes,
    Settings,
    Check,
    Log,
}

impl Tab {
    const ALL: [Tab; 6] = [
        Tab::Key,
        Tab::Hotstrings,
        Tab::Processes,
        Tab::Settings,
        Tab::Check,
        Tab::Log,
    ];

    fn title(&self) -> &'static str {
        match self {
            Tab::Key => "Клавиша",
            Tab::Hotstrings => "Автозамена",
            Tab::Processes => "Приложения",
            Tab::Settings => "Параметры",
            Tab::Check => "Проверка",
            Tab::Log => "Журнал",
        }
    }
}

/// Что выбрано в списке слева: клавиша F1–F12 или строка extra_remappings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    Key(KeyId),
    Extra(usize),
}

/// Удаление, ожидающее подтверждения пользователя.
#[allow(dead_code)]
// Key: «Очистить» в редакторе не подтверждаем — отменяется Ctrl+Z
#[derive(Debug, Clone, PartialEq, Eq)]
enum PendingDelete {
    Key(KeyId),
    Hotstring(usize),
    Target(usize),
    Excluded(usize),
    Extra(usize),
}

/// Обрезает строку по середине с многоточием: длинные пути в статус-баре
/// не должны растягивать панель, а начало и конец пути остаются видны.
fn truncate_middle(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max || max < 3 {
        return text.to_string();
    }
    let head = max.div_ceil(2);
    let tail = max - head - 1;
    format!(
        "{}…{}",
        text.chars().take(head).collect::<String>(),
        text.chars().skip(count - tail).collect::<String>()
    )
}

/// Открывает папку файла в проводнике Windows.
fn open_folder_in_explorer(path: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::process::Command;
        let folder = path.parent().unwrap_or(path);
        // Explorer возвращает ненулевой код даже при успехе — игнорируем.
        let _ = Command::new("explorer").arg(folder).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

/// Пилюля статуса в статус-баре: цветная точка и текст в рамке.
fn status_pill(ui: &mut egui::Ui, dot_color: egui::Color32, text: &str) {
    let t = tokens(ui.visuals().dark_mode);
    egui::Frame::none()
        .fill(t.surface_alt)
        .rounding(egui::Rounding::same(999.0))
        .inner_margin(egui::Margin::symmetric(8.0, 2.0))
        .stroke(egui::Stroke::new(1.0_f32, t.border))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.colored_label(dot_color, "●");
                ui.label(egui::RichText::new(text).size(12.5).color(t.text_secondary));
            });
        });
}

/// Живой счётчик для вкладки навигации: `None` — пилюля не рисуется.
fn tab_count(config: &Config, tab: Tab) -> Option<usize> {
    match tab {
        Tab::Key => {
            let count = config.remappings.len();
            (count > 0).then_some(count)
        }
        Tab::Hotstrings => {
            let count = config.hotstrings.len();
            (count > 0).then_some(count)
        }
        Tab::Processes => {
            let count = config.target_processes.len() + config.excluded_processes.len();
            (count > 0).then_some(count)
        }
        _ => None,
    }
}

/// Кнопка вкладки навигации: заголовок и пилюля счётчика.
/// Активная подчёркнута акцентной полосой 2.5 px снизу; наведение
/// подсвечивает фон.
fn draw_tab_button(
    ui: &mut egui::Ui,
    tab: Tab,
    active: bool,
    count: Option<usize>,
) -> egui::Response {
    let t = tokens(ui.visuals().dark_mode);
    let text = tab.title().to_string();
    let font = egui::FontId::proportional(13.5);
    let galley = ui.fonts(|f| f.layout_no_wrap(text.clone(), font.clone(), t.text));

    // Ширина пилюли счётчика: «0»-метки не бывает, но на всякий случай.
    let pill_text = count.map(|count| count.to_string());
    let pill_width = match &pill_text {
        Some(text) => {
            let pill_galley = ui.fonts(|f| {
                f.layout_no_wrap(text.clone(), egui::FontId::proportional(11.0), t.text)
            });
            pill_galley.size().x + 12.0
        }
        None => 0.0,
    };
    let extra = if pill_width > 0.0 {
        pill_width + 6.0
    } else {
        0.0
    };
    let width = galley.size().x + 20.0 + extra;
    let (rect, response) = ui.allocate_at_least(egui::vec2(width, 32.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, active, &text));

    if active {
        ui.painter().rect(
            rect,
            egui::Rounding::same(6.0),
            t.selection_bg,
            egui::Stroke::NONE,
        );
        // Акцентная полоса снизу активной вкладки.
        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.left(), rect.bottom() - 2.5),
            egui::vec2(rect.width(), 2.5),
        );
        ui.painter().rect_filled(
            bar,
            egui::Rounding {
                nw: 0.0,
                ne: 0.0,
                sw: 2.0,
                se: 2.0,
            },
            t.accent,
        );
    } else if response.hovered() {
        ui.painter().rect(
            rect,
            egui::Rounding::same(6.0),
            t.surface_hover,
            egui::Stroke::NONE,
        );
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            egui::Rounding::same(6.0),
            egui::Stroke::new(1.5_f32, t.accent),
        );
    }

    ui.painter().text(
        egui::pos2(rect.left() + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        font,
        if active { t.text } else { t.text_secondary },
    );

    if let Some(pill_text) = pill_text {
        let pill_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 8.0 - pill_width / 2.0, rect.center().y),
            egui::vec2(pill_width, 16.0),
        );
        ui.painter().rect(
            pill_rect,
            egui::Rounding::same(8.0),
            if active { t.accent } else { t.surface_alt },
            egui::Stroke::new(1.0_f32, if active { t.accent } else { t.border }),
        );
        ui.painter().text(
            pill_rect.center(),
            egui::Align2::CENTER_CENTER,
            pill_text,
            egui::FontId::proportional(11.0),
            if active { t.on_accent } else { t.text_muted },
        );
    }
    response
}

/// Полупрозрачный фон модального окна: гасит клики по панелям
/// (модальность) и затемняет интерфейс. Рисуется слоем `Middle` —
/// под окном модального окна, но поверх панелей.
fn draw_modal_scrim(ctx: &egui::Context, id: &str) {
    egui::Area::new(egui::Id::new((id, "scrim")))
        .order(egui::Order::Middle)
        .fixed_pos(egui::pos2(0.0, 0.0))
        .show(ctx, |ui| {
            let rect = ctx.screen_rect();
            ui.painter().rect_filled(
                rect,
                egui::Rounding::ZERO,
                egui::Color32::from_black_alpha(110),
            );
            // Клики по фону гасятся, до панелей не доходят.
            ui.allocate_rect(rect, egui::Sense::click());
        });
}

/// Состояние GUI-приложения.
struct AppState {
    config: Config,
    selected: Option<Target>,
    drafts: Vec<Option<keys::KeyDraft>>,
    /// Черновики действий дополнительных сочетаний — параллельно
    /// `config.extra_remappings`.
    extra_drafts: Vec<Option<keys::KeyDraft>>,
    status: Option<(bool, String)>,
    autostart: bool,
    confirm_close: bool,
    /// Сериализованная конфигурация в момент последнего сохранения/загрузки —
    /// для определения несохранённых изменений.
    saved_config: String,
    /// Когда показано текущее сообщение статуса (для автоскрытия).
    status_shown_at: Option<std::time::Instant>,
    /// Поиск в палитре спецсимволов.
    special_search: String,
    /// Буфер ввода символа по коду (сохраняется при ошибке разбора).
    special_code_input: String,
    /// Поиск в списке автозамены.
    hotstring_search: String,
    /// Кэш списка процессов для окна «Выбрать из запущенных…».
    processes_cache: Option<Result<Vec<crate::process_info::ProcessEntry>, String>>,
    /// Удаление, ожидающее подтверждения.
    pending_delete: Option<PendingDelete>,
    /// История изменений конфигурации для Ctrl+Z (не более 50 записей).
    history: Vec<Config>,
    /// Отменённые изменения для Ctrl+Shift+Z.
    redo: Vec<Config>,
    /// Ключ последней серии правок (склейка в одну запись истории).
    history_coalesce: Option<String>,
    /// Когда отправлен сигнал перезагрузки работающему перехвату.
    reload_sent_at: Option<std::time::Instant>,
}

impl AppState {
    fn new(config: Config) -> Self {
        let saved_config = serde_json::to_string(&config).unwrap_or_default();
        let extra_drafts = vec![None; config.extra_remappings.len()];
        Self {
            config,
            selected: None,
            drafts: vec![None; KeyId::ALL.len()],
            extra_drafts,
            status: None,
            autostart: crate::autostart::is_registered().unwrap_or(false),
            confirm_close: false,
            saved_config,
            status_shown_at: None,
            special_search: String::new(),
            special_code_input: String::new(),
            hotstring_search: String::new(),
            processes_cache: None,
            pending_delete: None,
            history: Vec::new(),
            redo: Vec::new(),
            history_coalesce: None,
            reload_sent_at: None,
        }
    }

    /// Устанавливает сообщение статуса и запоминает время показа
    /// (успех автоскрывается через 5 секунд, ошибка — через 12).
    fn set_status(&mut self, status: (bool, String)) {
        self.status = Some(status);
        self.status_shown_at = Some(std::time::Instant::now());
    }

    /// Сколько времени держать статус: успех — 5 секунд, ошибка — 12,
    /// чтобы текст ошибки успели прочитать.
    fn status_duration(&self) -> std::time::Duration {
        match &self.status {
            Some((true, _)) => std::time::Duration::from_secs(5),
            _ => std::time::Duration::from_secs(12),
        }
    }

    /// Есть ли несохранённые изменения: конфигурация отличается от сохранённой
    /// или черновик клавиши расходится с тем, что следует из конфигурации.
    fn is_dirty(&self) -> bool {
        if serde_json::to_string(&self.config).ok().as_deref() != Some(self.saved_config.as_str()) {
            return true;
        }
        for (index, key) in KeyId::ALL.iter().enumerate() {
            if let Some(draft) = &self.drafts[index] {
                let derived = keys::KeyDraft::from_remapping(self.config.remappings.get(key));
                if *draft != derived {
                    return true;
                }
            }
        }
        for (index, draft) in self.extra_drafts.iter().enumerate() {
            if let Some(draft) = draft {
                let derived = keys::KeyDraft::from_remapping(
                    self.config
                        .extra_remappings
                        .get(index)
                        .map(|extra| &extra.remapping),
                );
                if *draft != derived {
                    return true;
                }
            }
        }
        false
    }

    fn draft_slot(key: KeyId) -> usize {
        KeyId::ALL
            .iter()
            .position(|item| *item == key)
            .expect("клавиша вне списка KeyId::ALL")
    }

    fn draft_mut(&mut self, key: KeyId) -> &mut keys::KeyDraft {
        let slot = Self::draft_slot(key);
        self.drafts[slot]
            .get_or_insert_with(|| keys::KeyDraft::from_remapping(self.config.remappings.get(&key)))
    }

    fn apply_draft(&mut self, key: KeyId) {
        let slot = Self::draft_slot(key);
        if let Some(draft) = self.drafts[slot].as_mut() {
            draft.normalize();
        }
        let remapping = self.drafts[slot]
            .as_ref()
            .and_then(keys::KeyDraft::to_remapping);
        // В историю кладём конфиг только если назначение действительно меняется.
        let differs = match (&remapping, self.config.remappings.get(&key)) {
            (Some(new), Some(old)) => new != old,
            (new, old) => new.is_some() != old.is_some(),
        };
        if differs {
            self.push_history();
        }
        match remapping {
            Some(remapping) => {
                self.config.remappings.insert(key, remapping);
            }
            None => {
                self.config.remappings.remove(&key);
            }
        }
    }

    fn extra_draft_mut(&mut self, index: usize) -> &mut keys::KeyDraft {
        self.extra_drafts
            .resize(self.config.extra_remappings.len(), None);
        self.extra_drafts[index].get_or_insert_with(|| {
            keys::KeyDraft::from_remapping(Some(&self.config.extra_remappings[index].remapping))
        })
    }

    /// Применяет черновик дополнительного сочетания к конфигурации —
    /// зеркало [`AppState::apply_draft`]. Пустое действие заменяется
    /// заглушкой в конфиге, но только если тип не выбран явно: иначе выбор
    /// «Спецсимвол»/«Последовательность»/«Запуск» сразу отскакивал бы
    /// обратно к «Текст».
    fn apply_extra_draft(&mut self, index: usize) {
        if index >= self.config.extra_remappings.len() {
            return;
        }
        if let Some(draft) = self
            .extra_drafts
            .get_mut(index)
            .and_then(|slot| slot.as_mut())
        {
            draft.normalize();
        }
        let remapping = self
            .extra_drafts
            .get(index)
            .and_then(|slot| slot.as_ref())
            .and_then(keys::KeyDraft::to_remapping);
        let remapping = match remapping {
            Some(remapping) => remapping,
            None => {
                let placeholder = Remapping::Text {
                    value: String::new(),
                };
                // Черновик заменяем заглушкой только при типе «Не назначено».
                // Иначе явный выбор «Спецсимвол»/«Последовательность»/«Запуск»
                // сбрасывался бы к «Текст» сразу после клика.
                let unassigned = self
                    .extra_drafts
                    .get(index)
                    .and_then(|slot| slot.as_ref())
                    .map(|draft| draft.action_type == keys::ActionType::None)
                    .unwrap_or(true);
                if unassigned {
                    if let Some(slot) = self.extra_drafts.get_mut(index) {
                        *slot = Some(keys::KeyDraft::from_remapping(Some(&placeholder)));
                    }
                }
                placeholder
            }
        };
        // В историю кладём конфиг только если действие действительно меняется.
        if self.config.extra_remappings[index].remapping != remapping {
            self.push_history();
            self.config.extra_remappings[index].remapping = remapping;
        }
    }

    /// Кладёт текущую конфигурацию в историю (не более 50 записей).
    fn push_history(&mut self) {
        // Обычная запись истории разрывает серию склейки.
        self.history_coalesce = None;
        if self.history.last() == Some(&self.config) {
            return;
        }
        self.history.push(self.config.clone());
        if self.history.len() > HISTORY_LIMIT {
            self.history.remove(0);
        }
        self.redo.clear();
    }

    /// Кладёт снимок конфига в историю, если это первая правка серии `key`.
    /// Серия — последовательные правки одного и того же поля в разные кадры;
    /// склейка не даёт каждой букве съедать лимит истории.
    fn push_history_coalesced(&mut self, key: &str) {
        if self.history_coalesce.as_deref() == Some(key) {
            return;
        }
        self.history.push(self.config.clone());
        if self.history.len() > HISTORY_LIMIT {
            self.history.remove(0);
        }
        self.redo.clear();
        self.history_coalesce = Some(key.to_string());
    }

    /// Ctrl+Z: отменить последнее изменение конфигурации.
    fn undo(&mut self) {
        let Some(config) = self.history.pop() else {
            self.set_status((false, "Нечего отменять".to_string()));
            return;
        };
        self.push_redo();
        self.history_coalesce = None;
        self.config = config;
        self.drafts = vec![None; KeyId::ALL.len()];
        self.extra_drafts = vec![None; self.config.extra_remappings.len()];
        self.drop_stale_extra_selection();
        self.set_status((true, "Отменено последнее изменение".to_string()));
    }

    /// Ctrl+Shift+Z: повторить отменённое изменение.
    fn redo(&mut self) {
        let Some(config) = self.redo.pop() else {
            self.set_status((false, "Нечего повторять".to_string()));
            return;
        };
        self.history.push(self.config.clone());
        if self.history.len() > HISTORY_LIMIT {
            self.history.remove(0);
        }
        self.history_coalesce = None;
        self.config = config;
        self.drafts = vec![None; KeyId::ALL.len()];
        self.extra_drafts = vec![None; self.config.extra_remappings.len()];
        self.drop_stale_extra_selection();
        self.set_status((true, "Изменение повторено".to_string()));
    }

    /// Сбрасывает выбор строки дополнительного сочетания, если она исчезла
    /// из конфигурации (индексы могли сдвинуться).
    fn drop_stale_extra_selection(&mut self) {
        if matches!(
            self.selected,
            Some(Target::Extra(index)) if index >= self.config.extra_remappings.len()
        ) {
            self.selected = None;
        }
    }

    fn push_redo(&mut self) {
        self.redo.push(self.config.clone());
        if self.redo.len() > HISTORY_LIMIT {
            self.redo.remove(0);
        }
    }

    /// Сообщает работающему перехвату о сохранении конфигурации и ждёт
    /// подтверждения; без перехвата просто показывает статус.
    fn request_interception_reload(&mut self, success_status: String) {
        if crate::single_instance::is_running() {
            let _ = crate::single_instance::take_reload_ack();
            crate::single_instance::signal_reload();
            self.reload_sent_at = Some(std::time::Instant::now());
            self.set_status((
                true,
                format!("{success_status}; перехват перечитывает конфигурацию…"),
            ));
        } else {
            self.set_status((true, success_status));
        }
    }

    fn save(&mut self, path: &std::path::Path) {
        // Полностью пустые строки автозамены молча отбрасываем,
        // а недополненные (триггер без текста или наоборот) отдаём на валидацию.
        self.config.hotstrings.retain(|hotstring| {
            !hotstring.trigger.trim().is_empty() || !hotstring.value.trim().is_empty()
        });
        // Фильтры процессов нормализуются при сохранении: в полях при вводе
        // пробелы важны, а на диск идут обрезанные по краям значения.
        for filter in self
            .config
            .target_processes
            .iter_mut()
            .chain(self.config.excluded_processes.iter_mut())
        {
            filter.normalize();
        }
        // Пустые заготовки дополнительных сочетаний молча отбрасываем,
        // сочетания записываются канонически. При ошибке валидации конфиг
        // уже нормализован — это допустимо (как с `hotstrings.retain`).
        normalize_extra_rows(&mut self.config.extra_remappings);
        self.extra_drafts = vec![None; self.config.extra_remappings.len()];
        if matches!(self.selected, Some(Target::Extra(_))) {
            // Индексы строк могли сдвинуться — выбор больше не актуален.
            self.selected = None;
        }
        // Показываем все проблемы сразу (до 10 строк), а не одну первую.
        let issues = self.config.validate_all();
        if !issues.is_empty() {
            let mut message = if issues.len() == 1 {
                "Не сохранено".to_string()
            } else {
                format!("Не сохранено. Найдено ошибок: {}", issues.len())
            };
            for issue in issues.iter().take(10) {
                message.push_str(&format!("\n• {}", issue.full_text()));
            }
            if issues.len() > 10 {
                message.push_str(&format!("\n… и ещё {}", issues.len() - 10));
            }
            self.set_status((false, message));
            return;
        }
        match Config::save_atomic(path, &self.config) {
            Ok(()) => {
                self.saved_config = serde_json::to_string(&self.config).unwrap_or_default();
                self.request_interception_reload("Конфигурация сохранена".to_string());
            }
            Err(err) => self.set_status((false, format!("Не сохранено: {err:#}"))),
        }
    }
}

/// Максимальный размер истории отмены (Ctrl+Z).
const HISTORY_LIMIT: usize = 50;

/// Убирает пустые заготовки и приводит сочетания к канонической записи.
/// Строки с непустым сочетанием или непустым действием остаются для
/// валидации.
pub(super) fn normalize_extra_rows(extras: &mut Vec<ExtraRemapping>) {
    extras.retain(|extra| {
        !(extra.keys.trim().is_empty()
            && matches!(&extra.remapping, Remapping::Text { value } if value.trim().is_empty()))
    });
    for extra in extras.iter_mut() {
        let trimmed = extra.keys.trim().to_string();
        extra.keys = match crate::hotkey::parse_hotkey(&trimmed) {
            Ok(spec) => spec.canonical_label(),
            Err(_) => trimmed,
        };
    }
}

/// Запускает GUI-окно настройки.
pub fn run(config: Config, config_path: std::path::PathBuf) -> eframe::Result<()> {
    let theme = config.settings.theme;
    let dark = crate::theme::resolve(theme) == Some(true);

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([960.0, 680.0])
        .with_min_inner_size([760.0, 520.0])
        .with_title("KeyRemapper — Настройка");
    #[cfg(windows)]
    {
        // Та же «F»-капсула, что и в трее, но 32×32 для окна.
        let (width, height, rgba) = crate::tray::icon_rgba(crate::tray::ICON_SIZE as u32);
        viewport = viewport.with_icon(egui::IconData {
            rgba,
            width,
            height,
        });
    }
    let options = eframe::NativeOptions {
        viewport,
        // Размер и позиция окна запоминаются между запусками;
        // `viewport` задаёт значения по умолчанию при первом запуске.
        persist_window: true,
        ..Default::default()
    };

    eframe::run_native(
        "KeyRemapper",
        options,
        Box::new(move |cc| {
            apply_theme(&cc.egui_ctx, dark);
            Box::new(GuiApp::new(config, config_path.clone()))
        }),
    )
}

struct GuiApp {
    config_path: std::path::PathBuf,
    state: AppState,
    /// Выбранный профиль; `None` — основной файл конфигурации.
    current_profile: Option<String>,
    /// Буфер имени профиля в окне создания/сохранения; `None` — окно закрыто.
    profile_dialog: Option<String>,
    /// Окно открыто в режиме «Сохранить как профиль…» (а не «Новый профиль»).
    profile_dialog_save_as: bool,
    /// Текст журнала (последние 200 строк), читается по кнопке, а не каждый кадр.
    log_text: String,
    /// Журнал уже читался хотя бы раз.
    log_loaded: bool,
    /// Автообновление журнала (перечитывать раз в секунду, пока открыта вкладка).
    log_auto_refresh: bool,
    /// Когда журнал последний раз перечитывался (для автообновления).
    log_last_refresh: Option<std::time::Instant>,
    /// Фильтр по тексту строк журнала.
    log_filter_text: String,
    /// Фильтр по минимальному уровню журнала.
    log_filter_level: log::LogLevelFilter,
    /// Переносить длинные строки журнала (иначе — горизонтальная прокрутка).
    log_wrap: bool,
    /// Держать журнал прокрученным к последним строкам.
    log_autoscroll: bool,
    /// Окно «Выбрать из запущенных…» открыто.
    processes_picker_open: bool,
    /// Куда добавляется выбранный процесс (целевой или исключение).
    process_picker_kind: processes::ProcessListKind,
    /// Поиск в окне выбора процессов.
    processes_search: String,
    /// Активная вкладка.
    active_tab: Tab,
    /// Тёмная тема сейчас — для тостов и кейкапов.
    dark: bool,
    /// Последний показанный заголовок окна (чтобы не отправлять команду каждый кадр).
    last_title: String,
    /// Поле-приёмник на вкладке «Проверка»: результаты прогонов назначений.
    check_receiver: String,
    /// Текст для проверки автозамены на вкладке «Проверка».
    check_hotstring_input: String,
    /// Отчёт «Что сработает сейчас» на вкладке «Проверка».
    check_window_result: Option<String>,
    /// Файл импорта, ожидающий подтверждения в окне предпросмотра.
    pending_import: Option<PendingImport>,
    /// Нативное закрытие окна разрешено (после подтверждения или успешного
    /// сохранения); `false` — [X] перехватывается при несохранённых правках.
    allow_close: bool,
    /// Активная запись горячей клавиши; `None` — записи нет.
    recorder: Option<keys::RecorderTarget>,
    /// Состояние физических клавиш в прошлом кадре (обход нелатинской раскладки).
    physical_keys_down: u32,
    /// Окно переименования текущего профиля; `None` — закрыто.
    profile_rename_dialog: Option<String>,
    /// Имя профиля, ожидающего подтверждения удаления.
    pending_profile_delete: Option<String>,
    /// Кэш статуса работающего перехвата (опрос не каждый кадр).
    interception_running: bool,
    /// Когда последний раз опрашивались перехват и список профилей.
    last_runtime_poll: Option<std::time::Instant>,
    /// Кэш имён профилей рядом с основным конфигом.
    profiles: Vec<String>,
}

/// Действия, выбранные в шапке окна за текущий кадр.
#[derive(Default)]
struct HeaderActions {
    new_profile: bool,
    save_as: bool,
    import: bool,
    export: bool,
    save: bool,
    launch: bool,
    rename_profile: bool,
    delete_profile: bool,
    open_folder: bool,
}

/// Импортируемая конфигурация до подтверждения пользователем.
struct PendingImport {
    path: std::path::PathBuf,
    config: Config,
    /// Версия схемы из сырого JSON файла (`None` — не указана).
    source_version: Option<u64>,
}

impl GuiApp {
    fn new(config: Config, config_path: std::path::PathBuf) -> Self {
        let dark = crate::theme::resolve(config.settings.theme) == Some(true);
        let profiles = Config::list_profiles_near(&config_path);
        Self {
            config_path,
            state: AppState::new(config),
            current_profile: None,
            profile_dialog: None,
            profile_dialog_save_as: false,
            log_text: String::new(),
            log_loaded: false,
            log_auto_refresh: false,
            log_last_refresh: None,
            log_filter_text: String::new(),
            log_filter_level: log::LogLevelFilter::All,
            log_wrap: true,
            log_autoscroll: true,
            processes_picker_open: false,
            process_picker_kind: processes::ProcessListKind::Target,
            processes_search: String::new(),
            active_tab: Tab::Key,
            dark,
            last_title: String::new(),
            check_receiver: String::new(),
            check_hotstring_input: String::new(),
            check_window_result: None,
            pending_import: None,
            allow_close: false,
            recorder: None,
            physical_keys_down: 0,
            profile_rename_dialog: None,
            pending_profile_delete: None,
            interception_running: crate::single_instance::is_running(),
            last_runtime_poll: Some(std::time::Instant::now()),
            profiles,
        }
    }

    /// Опрашивает работающий перехват и список профилей не чаще раза в секунду.
    fn poll_runtime_state(&mut self, ctx: &egui::Context) {
        let now = std::time::Instant::now();
        let due = self
            .last_runtime_poll
            .map(|at| now.duration_since(at) >= std::time::Duration::from_secs(1))
            .unwrap_or(true);
        if due {
            self.interception_running = crate::single_instance::is_running();
            self.profiles = Config::list_profiles_near(&self.config_path);
            self.last_runtime_poll = Some(now);
        }
        // Пока окно открыто, раз в секунду обновляем статус перехвата.
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
    }

    /// Проверяет подтверждение перезагрузки; обновляет статус по таймауту.
    fn poll_reload_ack(&mut self, ctx: &egui::Context) {
        let Some(sent_at) = self.state.reload_sent_at else {
            return;
        };
        if crate::single_instance::take_reload_ack() {
            self.state.reload_sent_at = None;
            self.state.set_status((
                true,
                "Сохранено: перехват применил конфигурацию".to_string(),
            ));
        } else if sent_at.elapsed() >= std::time::Duration::from_millis(1500) {
            self.state.reload_sent_at = None;
            self.state.set_status((
                false,
                "Сохранено, но перехват не подтвердил перезагрузку (см. журнал)".to_string(),
            ));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    /// Путь файла, с которым работает GUI: основной конфиг или выбранный профиль.
    fn active_path(&self) -> std::path::PathBuf {
        match &self.current_profile {
            Some(name) => Config::profile_path_near(&self.config_path, name),
            None => self.config_path.clone(),
        }
    }

    /// Обрабатывает события клавиатуры во время записи: одиночный Esc
    /// отменяет запись, первое валидное сочетание захватывается.
    fn process_recorder_input(&mut self, ctx: &egui::Context, target: keys::RecorderTarget) {
        let mut captured: Option<(Vec<Modifier>, HotkeyKey)> = None;
        let mut cancel = false;
        let events = ctx.input(|i| i.events.clone());
        for event in events {
            if let egui::Event::Key {
                key,
                physical_key,
                pressed,
                repeat,
                modifiers,
            } = event
            {
                if !pressed || repeat {
                    continue;
                }
                let key = physical_key.unwrap_or(key);
                // Одиночный Esc — отмена записи (сочетание с Esc обычное).
                if key == egui::Key::Escape
                    && !modifiers.ctrl
                    && !modifiers.shift
                    && !modifiers.alt
                    && !modifiers.mac_cmd
                {
                    cancel = true;
                    break;
                }
                if let Some(hotkey_key) = keys::hotkey_key_from_egui(key) {
                    captured = Some((keys::hotkey_modifiers_from_egui(modifiers), hotkey_key));
                    break;
                }
            }
        }
        // Пока идёт запись, нажатия принадлежат рекордеру и не должны
        // попадать в поля ввода, глобальные сочетания или активировать
        // кнопки через Enter/Space.
        ctx.input_mut(|i| {
            i.events
                .retain(|event| !matches!(event, egui::Event::Key { .. } | egui::Event::Text(_)));
        });
        if cancel {
            self.recorder = None;
            self.state
                .set_status((true, "Запись горячей клавиши отменена".to_string()));
        } else if let Some((modifiers, key)) = captured {
            self.recorder = None;
            self.apply_recorder_result(target, modifiers, key);
        }
    }

    /// Переключается на профиль (или на основной при `None`).
    /// При несохранённых изменениях переключение блокируется.
    fn switch_profile(&mut self, name: Option<String>) {
        if self.state.is_dirty() {
            self.state.set_status((
                false,
                "Сохраните изменения перед сменой профиля".to_string(),
            ));
            return;
        }
        let path = match &name {
            Some(profile) => Config::profile_path_near(&self.config_path, profile),
            None => self.config_path.clone(),
        };
        match Config::load_with_outcome(&path) {
            Ok(LoadOutcome::Loaded(config)) => {
                let describe = name
                    .as_deref()
                    .map(|n| format!("профиль {n:?}"))
                    .unwrap_or_else(|| "конфигурация".to_string());
                self.load_config(config, name, format!("{describe} загружена"));
            }
            Ok(LoadOutcome::Missing) => {
                let describe = name
                    .as_deref()
                    .map(|n| format!("профиль {n:?}"))
                    .unwrap_or_else(|| "конфигурация".to_string());
                self.load_config(
                    Config::default(),
                    name,
                    format!("{describe}: файл не найден — создан новый"),
                );
            }
            Ok(LoadOutcome::Invalid { error }) => {
                // Файл не переименовывается — просто показываем ошибку проверки.
                self.state
                    .set_status((false, format!("Файл не прошёл проверку: {error}")));
            }
            Ok(LoadOutcome::Corrupted { error, backup }) => {
                let mut message = format!("файл повреждён: {error}");
                if let Some(backup) = backup {
                    message.push_str(&format!("; резервная копия: {}", backup.display()));
                }
                self.state.set_status((false, message));
            }
            Err(err) => {
                self.state
                    .set_status((false, format!("Не удалось открыть файл: {err:#}")));
            }
        }
    }

    /// Заменяет конфигурацию в памяти (сброс черновиков и снимка сохранённого).
    /// История отмены очищается: конфиг другого профиля в истории недопустим.
    fn load_config(&mut self, config: Config, name: Option<String>, status: String) {
        self.state.config = config;
        self.state.drafts = vec![None; KeyId::ALL.len()];
        self.state.extra_drafts = vec![None; self.state.config.extra_remappings.len()];
        self.state.selected = None;
        self.state.saved_config = serde_json::to_string(&self.state.config).unwrap_or_default();
        self.state.history.clear();
        self.state.redo.clear();
        self.state.history_coalesce = None;
        self.state.pending_delete = None;
        self.current_profile = name;
        self.state.set_status((true, status));
    }

    /// Окно «Новый профиль…» / «Сохранить как профиль…».
    fn draw_profile_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut buffer) = self.profile_dialog.take() else {
            return;
        };
        let save_as = self.profile_dialog_save_as;
        let mut apply: Option<String> = None;
        let mut cancelled = false;

        draw_modal_scrim(ctx, "profile_dialog");
        egui::Window::new(if save_as {
            "Сохранить как профиль…"
        } else {
            "Новый профиль…"
        })
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .collapsible(false)
        .resizable(false)
        .movable(false)
        .show(ctx, |ui| {
            ui.label(if save_as {
                "Сохранить текущую конфигурацию в профиль с именем:"
            } else {
                "Имя нового профиля:"
            });
            ui.add(egui::TextEdit::singleline(&mut buffer));
            hint(ui, "Например: game. Enter — подтвердить, Esc — отмена.");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if primary_button(
                    ui,
                    if save_as {
                        "Сохранить"
                    } else {
                        "Создать"
                    },
                )
                .clicked()
                {
                    apply = Some(buffer.clone());
                }
                if ui.button("Отмена").clicked() {
                    cancelled = true;
                }
            });
            if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                apply = Some(buffer.clone());
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                cancelled = true;
            }
        });

        if cancelled {
            self.profile_dialog = None;
            return;
        }
        let Some(raw_name) = apply else {
            // Окно всё ещё открыто — сохраняем введённое имя.
            self.profile_dialog = Some(buffer);
            return;
        };

        let name = raw_name.trim().to_string();
        if let Err(err) = crate::config::validate_profile_name(&name) {
            self.state
                .set_status((false, format!("Неверное имя профиля: {err}")));
            self.profile_dialog = Some(name);
            return;
        }

        let path = Config::profile_path_near(&self.config_path, &name);
        if save_as {
            let result = self
                .state
                .config
                .validate()
                .and_then(|()| Config::save_atomic(&path, &self.state.config));
            match result {
                Ok(()) => {
                    self.current_profile = Some(name.clone());
                    self.state.saved_config =
                        serde_json::to_string(&self.state.config).unwrap_or_default();
                    self.profiles = Config::list_profiles_near(&self.config_path);
                    self.state
                        .request_interception_reload(format!("Сохранено в профиль {name:?}"));
                }
                Err(err) => {
                    self.state
                        .set_status((false, format!("Не сохранено: {err:#}")));
                }
            }
            return;
        }

        if path.exists() {
            self.state
                .set_status((false, format!("Профиль {name:?} уже существует")));
            self.profile_dialog = Some(name);
            return;
        }
        match Config::save_atomic(&path, &Config::default()) {
            Ok(()) => {
                self.profiles = Config::list_profiles_near(&self.config_path);
                self.load_config(
                    Config::default(),
                    Some(name.clone()),
                    format!("Профиль {name:?} создан"),
                );
            }
            Err(err) => {
                self.state
                    .set_status((false, format!("Не удалось создать профиль: {err:#}")));
            }
        }
    }

    /// Окно переименования текущего профиля.
    fn draw_profile_rename_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut buffer) = self.profile_rename_dialog.take() else {
            return;
        };
        let old_name = self.current_profile.clone();
        let mut apply: Option<String> = None;
        let mut cancelled = false;

        draw_modal_scrim(ctx, "profile_rename");
        egui::Window::new("Переименовать профиль…")
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .show(ctx, |ui| {
                ui.label("Новое имя профиля:");
                ui.add(egui::TextEdit::singleline(&mut buffer));
                hint(ui, "Например: game. Enter — подтвердить, Esc — отмена.");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Переименовать").clicked() {
                        apply = Some(buffer.clone());
                    }
                    if ui.button("Отмена").clicked() {
                        cancelled = true;
                    }
                });
                if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                    apply = Some(buffer.clone());
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancelled = true;
                }
            });

        if cancelled {
            self.profile_rename_dialog = None;
            return;
        }
        let Some(raw_name) = apply else {
            self.profile_rename_dialog = Some(buffer);
            return;
        };
        let Some(old_name) = old_name else {
            self.profile_rename_dialog = None;
            return;
        };
        let new_name = raw_name.trim().to_string();
        if new_name == old_name {
            self.profile_rename_dialog = None;
            return;
        }
        if let Err(err) = crate::config::validate_profile_name(&new_name) {
            self.state
                .set_status((false, format!("Неверное имя профиля: {err}")));
            self.profile_rename_dialog = Some(new_name);
            return;
        }
        let old_path = Config::profile_path_near(&self.config_path, &old_name);
        let new_path = Config::profile_path_near(&self.config_path, &new_name);
        if new_path.exists() {
            self.state
                .set_status((false, format!("Профиль {new_name:?} уже существует")));
            self.profile_rename_dialog = Some(new_name);
            return;
        }
        match std::fs::rename(&old_path, &new_path) {
            Ok(()) => {
                self.current_profile = Some(new_name.clone());
                self.profiles = Config::list_profiles_near(&self.config_path);
                self.profile_rename_dialog = None;
                self.state.set_status((
                    true,
                    format!("Профиль {old_name:?} переименован в {new_name:?}"),
                ));
            }
            Err(err) => {
                self.state
                    .set_status((false, format!("Не удалось переименовать профиль: {err}")));
                self.profile_rename_dialog = Some(new_name);
            }
        }
    }

    /// Подтверждение удаления текущего профиля.
    fn draw_profile_delete_dialog(&mut self, ctx: &egui::Context) {
        let Some(name) = self.pending_profile_delete.clone() else {
            return;
        };
        let mut decision: Option<bool> = None;
        draw_modal_scrim(ctx, "profile_delete");
        egui::Window::new("Удалить профиль?")
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .show(ctx, |ui| {
                ui.label(format!(
                    "Профиль «{name}» будет удалён с диска. Это действие нельзя отменить."
                ));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if danger_button(ui, "Удалить").clicked() {
                        decision = Some(true);
                    }
                    if ui.button("Отмена").clicked() {
                        decision = Some(false);
                    }
                });
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    decision = Some(false);
                }
            });
        if decision.is_none() {
            return;
        }
        self.pending_profile_delete = None;
        if decision != Some(true) {
            return;
        }
        let path = Config::profile_path_near(&self.config_path, &name);
        match std::fs::remove_file(&path) {
            Ok(()) => {
                self.profiles = Config::list_profiles_near(&self.config_path);
                let status = format!("Профиль {name:?} удалён");
                let base = match Config::load_with_outcome(&self.config_path) {
                    Ok(LoadOutcome::Loaded(config)) => config,
                    _ => Config::default(),
                };
                self.load_config(base, None, status);
                crate::single_instance::signal_reload();
            }
            Err(err) => {
                self.state
                    .set_status((false, format!("Не удалось удалить профиль: {err}")));
            }
        }
    }

    /// Выгружает текущую конфигурацию (без полностью пустых строк автозамены) в файл.
    fn export_current(&mut self) {
        self.state.config.hotstrings.retain(|hotstring| {
            !hotstring.trigger.trim().is_empty() || !hotstring.value.trim().is_empty()
        });
        if let Err(err) = self.state.config.validate() {
            self.state
                .set_status((false, format!("Не выгружено: {err:#}")));
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("config.json")
            .add_filter("Конфигурация KeyRemapper", &["json"])
            .save_file()
        else {
            return;
        };
        match Config::save_atomic(&path, &self.state.config) {
            Ok(()) => {
                self.state
                    .set_status((true, format!("Выгружено в: {}", path.display())));
            }
            Err(err) => {
                self.state
                    .set_status((false, format!("Не выгружено: {err:#}")));
            }
        }
    }

    /// Читает конфигурацию из выбранного файла и открывает окно подтверждения;
    /// замена в памяти происходит только по кнопке «Импортировать».
    fn import_from_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Конфигурация KeyRemapper", &["json"])
            .pick_file()
        else {
            return;
        };
        let raw = match std::fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(err) => {
                self.state
                    .set_status((false, format!("Не импортировано: {err}")));
                return;
            }
        };
        let raw = raw.trim_start_matches('\u{FEFF}');
        let source_version = serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .and_then(|v| v.get("version").and_then(|v| v.as_u64()));
        let parsed = match Config::from_json_str(raw) {
            Ok(config) => config,
            Err(err) => {
                self.state
                    .set_status((false, format!("Не импортировано: {err}")));
                return;
            }
        };
        if let Err(err) = parsed.validate() {
            self.state
                .set_status((false, format!("Не импортировано: {err:#}")));
            return;
        }
        self.pending_import = Some(PendingImport {
            path,
            config: parsed,
            source_version,
        });
    }

    /// Диалог подтверждения импорта с предпросмотром содержимого файла.
    pub(super) fn draw_import_confirmation(&mut self, ctx: &egui::Context) {
        let Some(pending) = &self.pending_import else {
            return;
        };
        let path_display = pending.path.display().to_string();
        let lines = import_preview_lines(&pending.config, pending.source_version);
        let mut decision: Option<bool> = None;

        draw_modal_scrim(ctx, "import_confirm");
        egui::Window::new("Импорт конфигурации")
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .show(ctx, |ui| {
                ui.label(format!("Файл: {path_display}"));
                ui.add_space(6.0);
                for line in &lines {
                    ui.label(line);
                }
                ui.add_space(6.0);
                hint(
                    ui,
                    "Текущая конфигурация будет заменена в памяти. Сохранение запишет её на диск; отменить замену можно через Ctrl+Z. Enter — импортировать, Esc — отмена.",
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Импортировать").clicked() {
                        decision = Some(true);
                    }
                    if ui.button("Отмена").clicked() {
                        decision = Some(false);
                    }
                });
                if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                    decision = Some(true);
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    decision = Some(false);
                }
            });

        match decision {
            None => {}
            Some(false) => self.pending_import = None,
            Some(true) => {
                let Some(pending) = self.pending_import.take() else {
                    return;
                };
                self.state.push_history();
                self.state.config = pending.config;
                self.state.drafts = vec![None; KeyId::ALL.len()];
                self.state.extra_drafts = vec![None; self.state.config.extra_remappings.len()];
                self.state.selected = None;
                // В импортированном конфиге может быть другая тема.
                let dark = crate::theme::resolve(self.state.config.settings.theme) == Some(true);
                apply_theme(ctx, dark);
                self.dark = dark;
                self.state
                    .set_status((true, format!("Импортировано: {}", pending.path.display())));
            }
        }
    }
}

/// Запускает перехват отдельным процессом (`run --minimized`).
///
/// Вызывать `commands::run::execute` прямо из окна нельзя: он блокирует
/// цикл событий egui до остановки перехвата, и GUI «виснет».
pub(super) fn spawn_interception(
    config_path: &std::path::Path,
    profile: Option<&str>,
) -> anyhow::Result<()> {
    use std::process::Command;

    let exe = std::env::current_exe()?;
    let mut cmd = Command::new(exe);
    cmd.args(["run", "--minimized"]);
    match profile {
        // `--profile` разрешается относительно каталога по умолчанию; если GUI
        // открыт с другим `--config`, передаём точный путь к файлу профиля.
        Some(name) => {
            let default_dir = Config::default_path()
                .parent()
                .map(std::path::Path::to_path_buf);
            let near_dir = config_path.parent().map(std::path::Path::to_path_buf);
            if default_dir == near_dir {
                cmd.arg("--profile").arg(name);
            } else {
                cmd.arg("--config")
                    .arg(Config::profile_path_near(config_path, name));
            }
        }
        None => {
            cmd.arg("--config").arg(config_path);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: не показывать консоль, если exe собран без GUI-фичи.
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn()?;
    Ok(())
}

/// Строки предпросмотра импорта: файл, версия, счётчики разделов.
pub(super) fn import_preview_lines(config: &Config, source_version: Option<u64>) -> Vec<String> {
    let version_line = match source_version {
        Some(v @ (1 | 2)) => {
            format!("Версия схемы в файле: {v} — будет обновлена до 3 при сохранении.")
        }
        Some(v) => format!("Версия схемы: {v}"),
        None => "Версия схемы: не указана".to_string(),
    };
    vec![
        version_line,
        format!("Назначений F1–F12: {}", config.remappings.len()),
        format!(
            "Дополнительных сочетаний: {}",
            config.extra_remappings.len()
        ),
        format!("Автозамен: {}", config.hotstrings.len()),
        format!("Целевых процессов: {}", config.target_processes.len()),
        format!("Исключённых процессов: {}", config.excluded_processes.len()),
        format!("Правил профилей: {}", config.settings.profile_rules.len()),
    ]
}

/// Следующий масштаб интерфейса по Ctrl+= / Ctrl+- / Ctrl+0.
/// Диапазон 0.8–1.6, шаг 0.1, сброс — 1.0.
pub(super) fn next_zoom(current: f32, zoom_in: bool, zoom_out: bool, reset: bool) -> f32 {
    if zoom_in {
        (current + 0.1).clamp(0.8, 1.6)
    } else if zoom_out {
        (current - 0.1).clamp(0.8, 1.6)
    } else if reset {
        1.0
    } else {
        current
    }
}

impl GuiApp {
    /// Верхняя панель: профиль, файл, сохранение/запуск и вкладки.
    fn draw_top_panel(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            let dirty = self.state.is_dirty();
            let interception_running = self.interception_running;
            let t = tokens(self.dark);
            let narrow = ui.available_width() < 600.0;
            let profiles = self.profiles.clone();
            let mut profile_label = self
                .current_profile
                .clone()
                .unwrap_or_else(|| "Основной".to_string());
            let mut picked: Option<Option<String>> = None;
            let has_profile = self.current_profile.is_some();
            let mut actions = HeaderActions::default();

            // Левая часть шапки: выбор профиля и компактное меню файла.
            let draw_profile_group =
                |ui: &mut egui::Ui,
                 profile_label: &mut String,
                 picked: &mut Option<Option<String>>,
                 actions: &mut HeaderActions| {
                    ui.label(egui::RichText::new("Профиль").color(t.text_secondary));
                    egui::ComboBox::from_id_source("profile")
                        .width(150.0)
                        .selected_text(profile_label.clone())
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_value(profile_label, "Основной".to_string(), "Основной")
                                .changed()
                            {
                                *picked = Some(None);
                            }
                            for name in &profiles {
                                if ui
                                    .selectable_value(profile_label, name.clone(), name.clone())
                                    .changed()
                                {
                                    *picked = Some(Some(name.clone()));
                                }
                            }
                        });
                    if ui
                        .button("+ Новый…")
                        .on_hover_text("Создать новый профиль")
                        .clicked()
                    {
                        actions.new_profile = true;
                    }
                    ui.menu_button("Файл…", |ui| {
                        if ui
                            .add_enabled(has_profile, egui::Button::new("Переименовать профиль…"))
                            .clicked()
                        {
                            actions.rename_profile = true;
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(has_profile, egui::Button::new("Удалить профиль…"))
                            .clicked()
                        {
                            actions.delete_profile = true;
                            ui.close_menu();
                        }
                        if ui.button("Открыть папку профилей").clicked() {
                            actions.open_folder = true;
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Сохранить как профиль…").clicked() {
                            actions.save_as = true;
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Импорт…").clicked() {
                            actions.import = true;
                            ui.close_menu();
                        }
                        if ui.button("Экспорт…").clicked() {
                            actions.export = true;
                            ui.close_menu();
                        }
                    })
                    .response
                    .on_hover_text("Профили, импорт и экспорт конфигурации");
                };

            // Правая часть: сохранение и запуск перехвата.
            let draw_actions = |ui: &mut egui::Ui, actions: &mut HeaderActions| {
                // RTL: первым добавленным уходит вправо — главная кнопка.
                if interception_running {
                    egui::Frame::none()
                        .fill(t.surface_alt)
                        .rounding(egui::Rounding::same(999.0))
                        .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                        .stroke(egui::Stroke::new(1.0_f32, t.border))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.colored_label(t.success, "●");
                                ui.label(
                                    egui::RichText::new("Перехват активен")
                                        .size(12.5)
                                        .color(t.text_secondary),
                                );
                            });
                        });
                } else if primary_button(ui, "▶ Запустить")
                    .on_hover_text("Сохранить конфигурацию и запустить перехват")
                    .clicked()
                {
                    actions.launch = true;
                }
                let save_label = if dirty {
                    "Сохранить •"
                } else {
                    "Сохранить"
                };
                if ui
                    .button(save_label)
                    .on_hover_text("Сохранить конфигурацию (Ctrl+S)")
                    .clicked()
                {
                    actions.save = true;
                }
            };

            if narrow {
                // Узкое окно/крупный масштаб: две строки, чтобы кнопки не наезжали.
                ui.horizontal(|ui| {
                    draw_profile_group(ui, &mut profile_label, &mut picked, &mut actions);
                });
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        draw_actions(ui, &mut actions);
                    });
                });
            } else {
                ui.horizontal(|ui| {
                    draw_profile_group(ui, &mut profile_label, &mut picked, &mut actions);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        draw_actions(ui, &mut actions);
                    });
                });
            }

            if let Some(pick) = picked {
                self.switch_profile(pick);
            }
            if actions.new_profile {
                if self.state.is_dirty() {
                    self.state.set_status((
                        false,
                        "Сохраните изменения перед созданием профиля".to_string(),
                    ));
                } else {
                    self.profile_dialog = Some(String::new());
                    self.profile_dialog_save_as = false;
                }
            }
            if actions.save_as {
                self.profile_dialog = Some(String::new());
                self.profile_dialog_save_as = true;
            }
            if actions.rename_profile {
                if let Some(name) = self.current_profile.clone() {
                    self.profile_rename_dialog = Some(name);
                }
            }
            if actions.delete_profile {
                if let Some(name) = self.current_profile.clone() {
                    self.pending_profile_delete = Some(name);
                }
            }
            if actions.open_folder {
                open_folder_in_explorer(&self.config_path);
            }
            if actions.import {
                self.import_from_dialog();
            }
            if actions.export {
                self.export_current();
            }
            if actions.save {
                let path = self.active_path();
                self.state.save(&path);
            }
            if actions.launch {
                let path = self.active_path();
                let profile = self.current_profile.clone();
                self.state.save(&path);
                if self.state.status.as_ref().is_some_and(|(ok, _)| *ok) {
                    // Разрешаем закрытие только после успешного сохранения;
                    // при ошибке окно остаётся, а [X] спрашивает подтверждение.
                    self.allow_close = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    if let Err(err) = spawn_interception(&path, profile.as_deref()) {
                        self.state
                            .set_status((false, format!("Ошибка запуска: {err:#}")));
                    } else {
                        self.interception_running = true;
                        self.last_runtime_poll = Some(std::time::Instant::now());
                    }
                }
            }

            ui.add_space(2.0);
            ui.separator();
            ui.add_space(2.0);
            // Навигация по вкладкам: переносится на вторую строку при нехватке ширины.
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for tab in Tab::ALL {
                    let count = tab_count(&self.state.config, tab);
                    if draw_tab_button(ui, tab, self.active_tab == tab, count).clicked() {
                        self.active_tab = tab;
                    }
                }
            });
        });
    }

    /// Нижняя строка статуса: пилюли, отмена/повтор, масштаб и путь файла.
    fn draw_status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let t = tokens(self.dark);
                // Слева: пилюли статуса, отмена/повтор и масштаб.
                if self.interception_running {
                    status_pill(ui, t.success, "Перехват: запущен");
                } else {
                    status_pill(ui, t.text_muted, "Перехват: остановлен");
                }
                if self.state.is_dirty() {
                    status_pill(ui, t.warning, "Не сохранено");
                }
                let undo = ui.add_enabled(
                    !self.state.history.is_empty(),
                    egui::Button::new(egui::RichText::new("Отменить").size(12.0)),
                );
                if undo.on_hover_text("Отменить (Ctrl+Z)").clicked() {
                    self.state.undo();
                }
                let redo = ui.add_enabled(
                    !self.state.redo.is_empty(),
                    egui::Button::new(egui::RichText::new("Повторить").size(12.0)),
                );
                if redo.on_hover_text("Повторить (Ctrl+Shift+Z)").clicked() {
                    self.state.redo();
                }
                // Кликабельный значок масштаба: сброс до 100% в один клик.
                let zoom = ctx.zoom_factor();
                if (zoom - 1.0).abs() > 0.01 {
                    let percent = format!("{:.0}%", zoom * 100.0);
                    let zoom_button = ui
                        .button(egui::RichText::new(percent).size(12.0))
                        .on_hover_text("Сбросить масштаб до 100% (Ctrl+0)");
                    if zoom_button.clicked() {
                        ctx.set_zoom_factor(1.0);
                    }
                }
                // Справа: путь файла — середина обрезана по оставшейся ширине,
                // полный путь в подсказке, клик открывает папку в проводнике.
                let path_max =
                    (((ui.available_width() - 52.0) / 6.2).floor() as i32).clamp(14, 56) as usize;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let path = self.active_path();
                    let display = truncate_middle(&path.display().to_string(), path_max);
                    let file_label = ui
                        .add(
                            egui::Label::new(
                                egui::RichText::new(format!("Файл: {display}"))
                                    .size(12.5)
                                    .color(t.text_muted),
                            )
                            .sense(egui::Sense::click()),
                        )
                        .on_hover_text(format!(
                            "{}\nКлик — открыть папку в проводнике",
                            path.display()
                        ));
                    if file_label.clicked() {
                        open_folder_in_explorer(&path);
                    }
                });
            });
        });
    }
}

impl eframe::App for GuiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Нативный [X]: при несохранённых изменениях отменяем закрытие
        // (CancelClose) и показываем подтверждение; чистый конфиг закрывается
        // без диалога. После подтверждения `allow_close` пропускает Close.
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_close
            && self.state.is_dirty()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.state.confirm_close = true;
        }

        self.poll_runtime_state(ctx);
        self.poll_reload_ack(ctx);

        // Запись горячей клавиши идёт до глобальных сочетаний: пока она
        // активна, ввод принадлежит рекордеру, а не Ctrl+S/Ctrl+Z/зуму.
        // Модальные окна и диалог выбора процесса запись отменяют, чтобы
        // их поля ввода не перехватывались рекордером.
        let modal_open = self.state.confirm_close
            || self.profile_dialog.is_some()
            || self.profile_rename_dialog.is_some()
            || self.pending_profile_delete.is_some()
            || self.pending_import.is_some()
            || self.state.pending_delete.is_some()
            || self.processes_picker_open;
        if modal_open {
            self.recorder = None;
        }
        let physical = poll_physical_shortcuts(&mut self.physical_keys_down);
        let was_recording = self.recorder.is_some();
        if let Some(target) = self.recorder {
            self.process_recorder_input(ctx, target);
        }
        if !was_recording && self.recorder.is_none() {
            // Ctrl+V/C/X/A на русской раскладке не приходят из egui-winit —
            // добавляем события по физическим клавишам.
            inject_physical_editing(ctx, &physical);
        }

        if !was_recording {
            // Ctrl+S — быстрое сохранение.
            if physical.save || ctx.input(|i| i.key_pressed(egui::Key::S) && i.modifiers.command) {
                let path = self.active_path();
                self.state.save(&path);
            }
            // Ctrl+1…6 — переход на вкладку по номеру.
            let tab_shortcut = physical.tab.or_else(|| {
                ctx.input(|i| {
                    if !i.modifiers.command {
                        return None;
                    }
                    [
                        egui::Key::Num1,
                        egui::Key::Num2,
                        egui::Key::Num3,
                        egui::Key::Num4,
                        egui::Key::Num5,
                        egui::Key::Num6,
                    ]
                    .iter()
                    .position(|key| i.key_pressed(*key))
                })
            });
            if let Some(index) = tab_shortcut {
                if let Some(tab) = Tab::ALL.get(index) {
                    self.active_tab = *tab;
                }
            }
            // Ctrl+Z / Ctrl+Shift+Z — отмена и повтор изменений конфигурации.
            let (z_pressed, shift) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::Z) && i.modifiers.command,
                    i.modifiers.shift,
                )
            });
            let undo = physical.undo || (z_pressed && !shift);
            let redo = physical.redo || (z_pressed && shift);
            if undo {
                self.state.undo();
            } else if redo {
                self.state.redo();
            }

            // Ctrl+= / Ctrl+- / Ctrl+0 — масштаб интерфейса (0.8–1.6, шаг 0.1;
            // Ctrl+0 — сброс до 100%). Масштаб живёт до перезапуска, в конфиг не пишется.
            // Ввод читаем сначала, затем применяем масштаб: ctx.set_zoom_factor нельзя
            // вызывать внутри ctx.input (вложенная запись во внутреннее состояние).
            let (command, equals, minus, zero) = ctx.input(|i| {
                (
                    i.modifiers.command,
                    i.key_pressed(egui::Key::Equals),
                    i.key_pressed(egui::Key::Minus),
                    i.key_pressed(egui::Key::Num0),
                )
            });
            let zoom_in = physical.zoom_in || (command && equals);
            let zoom_out = physical.zoom_out || (command && minus);
            let zoom_reset = physical.zoom_reset || (command && zero);
            if zoom_in || zoom_out || zoom_reset {
                let next = next_zoom(ctx.zoom_factor(), zoom_in, zoom_out, zoom_reset);
                ctx.set_zoom_factor(next);
                ctx.request_repaint();
            }
        }

        self.draw_top_panel(ctx);

        self.draw_status_bar(ctx);

        // Список клавиш виден только на вкладке «Клавиша».
        if self.active_tab == Tab::Key {
            egui::SidePanel::left("keys_panel")
                .resizable(false)
                .default_width(230.0)
                .show(ctx, |ui| {
                    ui.heading("Клавиши");
                    ui.add_space(4.0);

                    let previous = self.state.selected;
                    let mut selection = previous;
                    let mut add_pressed = false;

                    egui::ScrollArea::vertical().show(ui, |ui| {
                        // Кнопка «Обзор всех клавиш»: подсвечена, когда
                        // конкретная клавиша не выбрана.
                        let t = tokens(self.dark);
                        let overview_active = selection.is_none();
                        let width = ui.available_width();
                        let overview = ui.add_sized(
                            [width, 30.0],
                            egui::Button::new(
                                egui::RichText::new("Обзор всех клавиш")
                                    .font(semibold(13.5))
                                    .color(if overview_active {
                                        t.accent_text
                                    } else {
                                        t.text_secondary
                                    }),
                            )
                            .fill(if overview_active {
                                t.selection_bg
                            } else {
                                t.surface_alt
                            })
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                if overview_active { t.accent } else { t.border },
                            )),
                        );
                        if overview.clicked() {
                            selection = None;
                        }
                        ui.add_space(6.0);

                        for key in KeyId::ALL {
                            let remapping = self.state.config.remappings.get(&key);
                            let enabled =
                                is_key_enabled(key, &self.state.config.settings.disabled_keys);
                            let was_selected = selection == Some(Target::Key(key));
                            if keycap(ui, key, remapping, was_selected, enabled).clicked() {
                                // Повторный клик по выбранной клавише снимает
                                // выбор (возврат к «Обзору всех клавиш»);
                                // черновик предыдущего выбора применится ниже.
                                selection = if was_selected {
                                    None
                                } else {
                                    Some(Target::Key(key))
                                };
                            }
                            // Группы по четыре клавиши: разделитель после F4 и F8.
                            if key == KeyId::F4 || key == KeyId::F8 {
                                ui.add_space(6.0);
                            }
                        }

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.strong("Другие клавиши");
                        ui.add_space(4.0);

                        let total = self.state.config.extra_remappings.len();
                        for index in 0..total {
                            let selected_row = selection == Some(Target::Extra(index));
                            // Строка рисуется единым виджетом extra_keycap;
                            // блок завершает заимствование конфига раньше,
                            // чем ниже идёт изменение состояния.
                            let (row_response, delete_response) = {
                                let extra = &self.state.config.extra_remappings[index];
                                let combo = if extra.keys.trim().is_empty() {
                                    "Новое сочетание"
                                } else {
                                    extra.keys.as_str()
                                };
                                ui.push_id(index, |ui| {
                                    extra_keycap(ui, combo, &extra.remapping, selected_row)
                                })
                                .inner
                            };
                            if row_response.clicked() {
                                selection = Some(Target::Extra(index));
                            }
                            if delete_response.clicked() {
                                self.state.pending_delete = Some(PendingDelete::Extra(index));
                            }
                        }

                        ui.add_space(6.0);
                        if ui.button("Добавить сочетание").clicked() {
                            add_pressed = true;
                        }
                    });

                    // При добавлении строки черновик предыдущего выбора
                    // применяется до структурных изменений.
                    let mut next_selection = selection;
                    if add_pressed {
                        match previous {
                            Some(Target::Key(key)) => self.state.apply_draft(key),
                            Some(Target::Extra(index)) => self.state.apply_extra_draft(index),
                            None => {}
                        }
                        self.state.push_history();
                        let new_index = self.state.config.extra_remappings.len();
                        self.state.config.extra_remappings.push(ExtraRemapping {
                            keys: String::new(),
                            remapping: Remapping::Text {
                                value: String::new(),
                            },
                        });
                        self.state.extra_drafts.push(None);
                        next_selection = Some(Target::Extra(new_index));
                    }

                    // При смене выбора черновик предыдущего применяется, иначе
                    // введённый текст потерялся бы при переходе к другому
                    // элементу списка.
                    if next_selection != previous {
                        match previous {
                            Some(Target::Key(key)) => self.state.apply_draft(key),
                            Some(Target::Extra(index)) => self.state.apply_extra_draft(index),
                            None => {}
                        }
                    }

                    self.state.selected = next_selection;
                });
        }

        egui::CentralPanel::default().show(ctx, |ui| match self.active_tab {
            Tab::Key => self.draw_key_tab(ui),
            Tab::Hotstrings => {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    card(ui, |ui| self.draw_hotstrings(ui));
                });
            }
            Tab::Processes => {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    card(ui, |ui| self.draw_target_processes(ui));
                });
            }
            Tab::Settings => {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.draw_settings_tab(ui, ctx);
                });
            }
            Tab::Check => {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.draw_check_tab(ui);
                });
            }
            Tab::Log => {
                self.draw_log_tab(ui);
            }
        });

        // Автообновление журнала: файл перечитывается раз в секунду только
        // при открытой вкладке «Журнал» и включённом чекбоксе; на других
        // вкладках и при выключенном чекбоксе перерисовка не запрашивается.
        if log::auto_refresh_due(
            self.log_auto_refresh,
            self.active_tab == Tab::Log,
            self.log_last_refresh
                .map(|at| at.elapsed())
                .unwrap_or(log::LOG_REFRESH_INTERVAL),
        ) {
            self.reload_log();
        }
        if self.active_tab == Tab::Log && self.log_auto_refresh {
            ctx.request_repaint_after(log::LOG_REFRESH_INTERVAL);
        }

        // Тост: последнее сообщение статуса в правом верхнем углу (5 секунд).
        self.draw_toast(ctx);

        // Заголовок окна: профиль и метка несохранённых изменений.
        let profile_name = self.current_profile.as_deref().unwrap_or("основной конфиг");
        let dirty_mark = if self.state.is_dirty() { " •" } else { "" };
        let title = format!("KeyRemapper — {profile_name}{dirty_mark}");
        if title != self.last_title {
            self.last_title = title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }

        if self.state.confirm_close {
            self.draw_close_confirmation(ctx);
        }
        if self.profile_dialog.is_some() {
            self.draw_profile_dialog(ctx);
        }
        if self.profile_rename_dialog.is_some() {
            self.draw_profile_rename_dialog(ctx);
        }
        if self.pending_profile_delete.is_some() {
            self.draw_profile_delete_dialog(ctx);
        }
        if self.processes_picker_open {
            self.draw_process_picker(ctx);
        }
        if self.pending_import.is_some() {
            self.draw_import_confirmation(ctx);
        }
        if self.state.pending_delete.is_some() {
            self.draw_delete_confirmation(ctx);
        }

        // Статус автоскрывается по истечении срока (успех — 5 секунд,
        // ошибка — 12); пока он виден, запрашиваем редкие кадры. В простое
        // перерисовка не требуется — иначе CPU загружен без причины.
        if let Some(at) = self.state.status_shown_at {
            if at.elapsed() >= self.state.status_duration() {
                self.state.status = None;
                self.state.status_shown_at = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
    }
}

impl GuiApp {
    /// Диалог «Несохранённые изменения» перед закрытием окна: модальный
    /// (скрим гасит клики по панелям), по центру экрана; Esc — отмена.
    pub(super) fn draw_close_confirmation(&mut self, ctx: &egui::Context) {
        let mut decision: Option<bool> = None;
        draw_modal_scrim(ctx, "close_confirm");
        egui::Window::new("Несохранённые изменения")
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .show(ctx, |ui| {
                ui.label("Есть несохранённые изменения. Сохранить перед закрытием?");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Сохранить и закрыть").clicked() {
                        let path = self.active_path();
                        self.state.save(&path);
                        // При ошибке окно остаётся открыто — причина видна
                        // в статус-баре.
                        if self.state.status.as_ref().is_some_and(|(ok, _)| *ok) {
                            decision = Some(true);
                        }
                    }
                    if ui.button("Закрыть без сохранения").clicked() {
                        decision = Some(true);
                    }
                    if ui.button("Отмена").clicked() {
                        decision = Some(false);
                    }
                });
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    decision = Some(false);
                }
            });
        if let Some(close) = decision {
            self.state.confirm_close = false;
            if close {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Тост: последнее сообщение статуса в правом верхнем углу — с тенью,
    /// семантической полосой слева и кнопкой [×]. Ошибки живут 12 секунд,
    /// успех — 5 (см. [`AppState::status_duration`]).
    pub(super) fn draw_toast(&mut self, ctx: &egui::Context) {
        let Some((ok, message)) = &self.state.status else {
            return;
        };
        let t = tokens(self.dark);
        let accent_color = if *ok { t.success } else { t.error };
        let symbol = if *ok { "●" } else { "!" };
        let mut dismissed = false;
        egui::Area::new(egui::Id::new("toast"))
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-16.0, 96.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let frame_response = egui::Frame::none()
                    .fill(t.surface)
                    .rounding(egui::Rounding::same(10.0))
                    .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                    .stroke(egui::Stroke::new(1.0_f32, t.border))
                    .shadow(egui::epaint::Shadow {
                        offset: egui::vec2(0.0, 4.0),
                        blur: 12.0,
                        spread: 0.0,
                        color: egui::Color32::from_black_alpha(89),
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(420.0);
                        ui.horizontal_top(|ui| {
                            ui.colored_label(accent_color, egui::RichText::new(symbol).size(14.0));
                            ui.label(egui::RichText::new(message).color(t.text));
                            if ui
                                .button(egui::RichText::new("×").size(13.0))
                                .on_hover_text("Скрыть")
                                .clicked()
                            {
                                dismissed = true;
                            }
                        });
                    });
                let inner_rect = frame_response.response.rect;
                // Семантическая полоса 4 px у левого края тоста.
                let strip_rect = egui::Rect::from_min_size(
                    inner_rect.left_top(),
                    egui::vec2(4.0, inner_rect.height()),
                );
                ui.painter().rect_filled(
                    strip_rect,
                    egui::Rounding {
                        nw: 10.0,
                        ne: 0.0,
                        sw: 10.0,
                        se: 0.0,
                    },
                    accent_color,
                );
            });
        if dismissed {
            self.state.status = None;
            self.state.status_shown_at = None;
        }
    }

    /// Маленькое окно подтверждения удаления (автозамена, фильтр процесса).
    pub(super) fn draw_delete_confirmation(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.state.pending_delete.clone() else {
            return;
        };
        let description = match &pending {
            PendingDelete::Key(key) => format!("назначение клавиши {key}?"),
            PendingDelete::Hotstring(index) => self
                .state
                .config
                .hotstrings
                .get(*index)
                .map(|hotstring| format!("строку автозамены «{}»?", hotstring.trigger))
                .unwrap_or_else(|| "строку автозамены?".to_string()),
            PendingDelete::Target(index) => self
                .state
                .config
                .target_processes
                .get(*index)
                .map(|filter| format!("фильтр процесса «{}»?", filter.describe()))
                .unwrap_or_else(|| "фильтр процесса?".to_string()),
            PendingDelete::Excluded(index) => self
                .state
                .config
                .excluded_processes
                .get(*index)
                .map(|filter| format!("исключение процесса «{}»?", filter.describe()))
                .unwrap_or_else(|| "исключение процесса?".to_string()),
            PendingDelete::Extra(index) => self
                .state
                .config
                .extra_remappings
                .get(*index)
                .filter(|extra| !extra.keys.trim().is_empty())
                .map(|extra| format!("дополнительное сочетание «{}»?", extra.keys))
                .unwrap_or_else(|| "дополнительное сочетание?".to_string()),
        };

        let mut decision: Option<bool> = None;
        draw_modal_scrim(ctx, "delete_confirm");
        egui::Window::new("Подтверждение удаления")
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .show(ctx, |ui| {
                ui.label(format!("Удалить {description}"));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if danger_button(ui, "Удалить").clicked() {
                        decision = Some(true);
                    }
                    if ui.button("Отмена").clicked() {
                        decision = Some(false);
                    }
                });
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    decision = Some(false);
                }
            });

        // Окно живёт до решения пользователя: прежний безусловный сброс
        // закрывал окно через один кадр после его открытия.
        if decision.is_some() {
            self.state.pending_delete = None;
        }
        if decision == Some(true) {
            match pending {
                PendingDelete::Key(key) => {
                    self.state.push_history();
                    self.state.config.remappings.remove(&key);
                }
                PendingDelete::Hotstring(index) => {
                    if index < self.state.config.hotstrings.len() {
                        self.state.push_history();
                        self.state.config.hotstrings.remove(index);
                        self.state
                            .set_status((true, "Строка автозамены удалена".to_string()));
                    }
                }
                PendingDelete::Target(index) => {
                    if index < self.state.config.target_processes.len() {
                        self.state.push_history();
                        self.state.config.target_processes.remove(index);
                        self.state
                            .set_status((true, "Фильтр процесса удалён".to_string()));
                    }
                }
                PendingDelete::Excluded(index) => {
                    if index < self.state.config.excluded_processes.len() {
                        self.state.push_history();
                        self.state.config.excluded_processes.remove(index);
                        self.state
                            .set_status((true, "Исключение процесса удалено".to_string()));
                    }
                }
                PendingDelete::Extra(index) => {
                    if index < self.state.config.extra_remappings.len() {
                        self.state.push_history();
                        self.state.config.extra_remappings.remove(index);
                        if index < self.state.extra_drafts.len() {
                            self.state.extra_drafts.remove(index);
                        }
                        // Индексы выбранных строк могли сдвинуться.
                        match self.state.selected {
                            Some(Target::Extra(i)) if i == index => self.state.selected = None,
                            Some(Target::Extra(i)) if i > index => {
                                self.state.selected = Some(Target::Extra(i - 1))
                            }
                            _ => {}
                        }
                        self.state
                            .set_status((true, "Дополнительное сочетание удалено".to_string()));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{
        ExtraRemapping, HotkeyKey, Hotstring, Modifier, ProfileRule, Remapping, Step, StepKey,
        TargetProcess,
    };
    use crate::gui::keys::{special_combo_text, ActionType, KeyDraft, StepDraft, StepKind};
    use crate::gui::processes::{apply_process_edits, shorten_path, ProcessEdit};
    use crate::{datetime, special_chars};

    #[test]
    fn import_preview_lists_counts_and_version_note() {
        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F1,
            Remapping::Text {
                value: "тест".to_string(),
            },
        );
        config.extra_remappings.push(ExtraRemapping {
            keys: "Ctrl+Alt+K".to_string(),
            remapping: Remapping::Text {
                value: String::new(),
            },
        });
        config.hotstrings.push(Hotstring {
            trigger: ";а".to_string(),
            value: "б".to_string(),
        });
        config.hotstrings.push(Hotstring {
            trigger: ";в".to_string(),
            value: "г".to_string(),
        });
        config
            .target_processes
            .push(TargetProcess::new("notepad.exe"));
        config
            .excluded_processes
            .push(TargetProcess::new("outlook.exe"));
        config.settings.profile_rules.push(ProfileRule {
            process: TargetProcess::new("chrome.exe"),
            profile: "game".to_string(),
        });

        let joined = import_preview_lines(&config, Some(1)).join("\n");
        assert!(joined.contains("Назначений F1–F12: 1"), "{joined}");
        assert!(joined.contains("Дополнительных сочетаний: 1"), "{joined}");
        assert!(joined.contains("Автозамен: 2"), "{joined}");
        assert!(joined.contains("Целевых процессов: 1"), "{joined}");
        assert!(joined.contains("Исключённых процессов: 1"), "{joined}");
        assert!(joined.contains("Правил профилей: 1"), "{joined}");
        assert!(joined.contains("1 — будет обновлена до 3"), "{joined}");

        let joined2 = import_preview_lines(&config, Some(2)).join("\n");
        assert!(joined2.contains("2 — будет обновлена до 3"), "{joined2}");
        let joined3 = import_preview_lines(&config, Some(3)).join("\n");
        assert!(joined3.contains("Версия схемы: 3"), "{joined3}");
        let joined4 = import_preview_lines(&config, None).join("\n");
        assert!(joined4.contains("Версия схемы: не указана"), "{joined4}");
    }

    #[test]
    fn next_zoom_steps_and_clamps() {
        assert!((next_zoom(1.0, true, false, false) - 1.1).abs() < 1e-5);
        assert!((next_zoom(1.5, false, true, false) - 1.4).abs() < 1e-5);
        assert!((next_zoom(1.6, true, false, false) - 1.6).abs() < 1e-5);
        assert!((next_zoom(0.8, false, true, false) - 0.8).abs() < 1e-5);
        assert!((next_zoom(1.0, false, true, false) - 0.9).abs() < 1e-5);
    }

    #[test]
    fn next_zoom_resets_and_keeps_without_input() {
        assert!((next_zoom(1.5, false, false, true) - 1.0).abs() < 1e-5);
        // reset одновременно с zoom_in — приоритет у увеличения.
        assert!((next_zoom(1.5, true, false, true) - 1.6).abs() < 1e-5);
        assert!((next_zoom(1.3, false, false, false) - 1.3).abs() < 1e-5);
    }

    fn text_draft(value: &str) -> KeyDraft {
        KeyDraft {
            action_type: ActionType::Text,
            text: value.to_string(),
            special_value: String::new(),
            special_index: 0,
            datetime_format: "%Y".to_string(),
            steps: Vec::new(),
            hotkey_modifiers: Vec::new(),
            hotkey_key: HotkeyKey::Tab,
            launch_path: String::new(),
            launch_args: String::new(),
            launch_working_dir: String::new(),
        }
    }

    #[test]
    fn draft_without_content_stays_unassigned() {
        let draft = KeyDraft::from_remapping(None);
        assert_eq!(draft.action_type, ActionType::None);
        assert_eq!(draft.to_remapping(), None);
    }

    #[test]
    fn extra_draft_keeps_selected_type_with_empty_values() {
        let mut config = Config::default();
        config.extra_remappings.push(ExtraRemapping {
            keys: "Ctrl+Alt+K".to_string(),
            remapping: Remapping::Text {
                value: String::new(),
            },
        });
        let mut state = AppState::new(config);

        for action_type in [
            ActionType::SpecialChar,
            ActionType::Sequence,
            ActionType::Launch,
        ] {
            let mut draft = KeyDraft::new();
            draft.action_type = action_type;
            state.extra_drafts[0] = Some(draft);
            state.apply_extra_draft(0);
            assert_eq!(
                state.extra_drafts[0]
                    .as_ref()
                    .expect("черновик")
                    .action_type,
                action_type,
                "тип действия сброшен при пустом значении"
            );
        }

        // Заполненное значение применяется к конфигу как раньше.
        let mut filled = KeyDraft::new();
        filled.action_type = ActionType::SpecialChar;
        filled.special_value = "₽".to_string();
        state.extra_drafts[0] = Some(filled);
        state.apply_extra_draft(0);
        assert!(matches!(
            state.config.extra_remappings[0].remapping,
            Remapping::SpecialChar { .. }
        ));

        // При типе «Не назначено» черновик по-прежнему заменяется заглушкой.
        state.extra_drafts[0] = Some(KeyDraft::new());
        state.apply_extra_draft(0);
        assert_eq!(
            state.extra_drafts[0]
                .as_ref()
                .expect("черновик")
                .action_type,
            ActionType::Text
        );
        assert_eq!(
            state.config.extra_remappings[0].remapping,
            Remapping::Text {
                value: String::new()
            }
        );
    }

    #[test]
    fn key_draft_keeps_selected_type_with_empty_values() {
        let mut state = AppState::new(Config::default());
        let slot = AppState::draft_slot(KeyId::F1);

        for action_type in [
            ActionType::SpecialChar,
            ActionType::Sequence,
            ActionType::Launch,
        ] {
            let mut draft = KeyDraft::new();
            draft.action_type = action_type;
            state.drafts[slot] = Some(draft);
            state.apply_draft(KeyId::F1);
            assert_eq!(
                state.drafts[slot].as_ref().expect("черновик").action_type,
                action_type,
                "тип действия сброшен при пустом значении"
            );
        }
    }

    #[test]
    fn draft_reads_existing_remapping() {
        let remapping = Remapping::SpecialChar {
            value: "₽".to_string(),
            label: None,
        };
        let draft = KeyDraft::from_remapping(Some(&remapping));
        assert_eq!(draft.action_type, ActionType::SpecialChar);
        assert_eq!(draft.special_value, "₽");
        assert!(special_chars::CATALOG.iter().any(|item| item.value == "₽"));
    }

    #[test]
    fn special_char_remapping_keeps_catalog_label() {
        let item = special_chars::CATALOG.first().expect("каталог не пуст");
        let mut draft = text_draft("");
        draft.action_type = ActionType::SpecialChar;
        draft.special_value = item.value.to_string();

        match draft.to_remapping() {
            Some(Remapping::SpecialChar { value, label }) => {
                assert_eq!(value, item.value);
                assert_eq!(label.as_deref(), Some(item.name));
            }
            other => panic!("ожидался SpecialChar, получено: {other:?}"),
        }
    }

    #[test]
    fn special_char_remapping_custom_value_has_no_label() {
        let custom = "\u{E000}".to_string();
        assert!(special_chars::CATALOG
            .iter()
            .all(|item| item.value != custom));

        let mut draft = text_draft("");
        draft.action_type = ActionType::SpecialChar;
        draft.special_value = custom.clone();

        match draft.to_remapping() {
            Some(Remapping::SpecialChar { value, label }) => {
                assert_eq!(value, custom);
                assert_eq!(label, None);
            }
            other => panic!("ожидался SpecialChar, получено: {other:?}"),
        }
    }

    #[test]
    fn special_combo_text_follows_value_not_index() {
        let item = &special_chars::CATALOG[1];
        assert_eq!(
            special_combo_text(item.value),
            format!("{} — {}", item.value, item.name)
        );
        assert_eq!(special_combo_text(""), "Свой символ");
        assert_eq!(special_combo_text("\u{E000}"), "Свой символ: \u{E000}");
    }

    #[test]
    fn datetime_draft_starts_empty_until_type_is_chosen() {
        let draft = KeyDraft::new();
        assert_eq!(draft.action_type, ActionType::None);
        assert!(draft.datetime_format.is_empty());
        assert!(datetime::format_now(KeyDraft::default_datetime_format()).is_ok());
    }

    #[test]
    fn normalize_infers_type_from_filled_field() {
        let mut draft = KeyDraft::new();
        draft.text = "набор".to_string();
        draft.normalize();
        assert_eq!(draft.action_type, ActionType::Text);

        let mut draft = KeyDraft::new();
        draft.normalize();
        assert_eq!(draft.action_type, ActionType::None);
        assert_eq!(draft.to_remapping(), None);

        let mut draft = KeyDraft::new();
        draft.action_type = ActionType::Text;
        draft.special_value = "₽".to_string();
        draft.normalize();
        assert_eq!(draft.action_type, ActionType::Text);
    }

    #[test]
    fn launch_draft_roundtrip_and_empty_path() {
        let mut draft = KeyDraft::new();
        draft.action_type = ActionType::Launch;
        draft.launch_path = "  notepad.exe ".to_string();
        draft.launch_args = "   ".to_string();
        assert_eq!(
            draft.to_remapping(),
            Some(Remapping::Launch {
                path: "notepad.exe".to_string(),
                args: None,
                working_dir: None,
            })
        );

        draft.launch_args = " --new-window ".to_string();
        draft.launch_working_dir = "C:\\Tools".to_string();
        assert_eq!(
            draft.to_remapping(),
            Some(Remapping::Launch {
                path: "notepad.exe".to_string(),
                args: Some("--new-window".to_string()),
                working_dir: Some("C:\\Tools".to_string()),
            })
        );

        // Пустой путь — «не назначено», даже если тип выбран явно.
        let mut empty = KeyDraft::new();
        empty.action_type = ActionType::Launch;
        empty.launch_path = "   ".to_string();
        assert_eq!(empty.to_remapping(), None);

        // Непроставленный путь определяет тип при normalize.
        let mut inferred = KeyDraft::new();
        inferred.launch_path = "notepad.exe".to_string();
        inferred.normalize();
        assert_eq!(inferred.action_type, ActionType::Launch);

        let draft = KeyDraft::from_remapping(Some(&Remapping::Launch {
            path: "notepad.exe".to_string(),
            args: Some("--new-window".to_string()),
            working_dir: None,
        }));
        assert_eq!(draft.action_type, ActionType::Launch);
        assert_eq!(draft.launch_path, "notepad.exe");
        assert_eq!(draft.launch_args, "--new-window");
        assert!(draft.launch_working_dir.is_empty());
    }

    #[test]
    fn empty_text_is_not_saved_as_remapping() {
        let mut draft = text_draft("   ");
        assert_eq!(draft.to_remapping(), None);
        draft.text = "Здравствуйте!".to_string();
        assert_eq!(
            draft.to_remapping(),
            Some(Remapping::Text {
                value: "Здравствуйте!".to_string()
            })
        );
    }

    #[test]
    fn special_char_and_datetime_drafts_produce_remappings() {
        let mut draft = KeyDraft::new();

        draft.action_type = ActionType::SpecialChar;
        assert_eq!(draft.to_remapping(), None);
        draft.special_value = "₽".to_string();
        // Символ есть в каталоге — подпись сохраняется (см. задачу B4).
        assert_eq!(
            draft.to_remapping(),
            Some(Remapping::SpecialChar {
                value: "₽".to_string(),
                label: Some("Российский рубль".to_string()),
            })
        );

        draft.action_type = ActionType::DateTime;
        draft.datetime_format = "  ".to_string();
        assert_eq!(draft.to_remapping(), None);
        draft.datetime_format = "%d.%m.%Y".to_string();
        assert_eq!(
            draft.to_remapping(),
            Some(Remapping::DateTime {
                format: "%d.%m.%Y".to_string()
            })
        );
    }

    #[test]
    fn apply_draft_writes_and_clears_remapping() {
        let mut state = AppState::new(Config::default());
        let key = KeyId::F1;

        state.drafts[AppState::draft_slot(key)] = Some(text_draft("первый"));
        state.apply_draft(key);
        assert_eq!(
            state.config.remappings.get(&key),
            Some(&Remapping::Text {
                value: "первый".to_string()
            })
        );

        state.drafts[AppState::draft_slot(key)] = Some(text_draft("   "));
        state.apply_draft(key);
        assert!(!state.config.remappings.contains_key(&key));
    }

    #[test]
    fn switch_between_keys_keeps_typed_text() {
        let mut state = AppState::new(Config::default());
        state.selected = Some(Target::Key(KeyId::F1));

        // Пользователь печатает в отредактированной клавише: черновик живёт
        // в AppState между кадрами, а не создаётся заново на каждое нажатие.
        state.draft_mut(KeyId::F1).text = "набор".to_string();

        // Имитация переключения: черновик F1 применяется до ухода с клавиши.
        state.apply_draft(KeyId::F1);
        state.selected = Some(Target::Key(KeyId::F2));

        assert_eq!(
            state.config.remappings.get(&KeyId::F1),
            Some(&Remapping::Text {
                value: "набор".to_string()
            })
        );
        assert!(!state.config.remappings.contains_key(&KeyId::F2));
    }

    #[test]
    fn normalize_extra_rows_canonicalizes_and_drops_empty() {
        let mut extras = vec![
            ExtraRemapping {
                keys: "Alt+Ctrl+K".to_string(),
                remapping: Remapping::Text {
                    value: "a".to_string(),
                },
            },
            // Полностью пустая строка — удаляется.
            ExtraRemapping {
                keys: "  ".to_string(),
                remapping: Remapping::Text {
                    value: "   ".to_string(),
                },
            },
            // Пустое сочетание, но действие задано — остаётся для валидации.
            ExtraRemapping {
                keys: String::new(),
                remapping: Remapping::Text {
                    value: "текст".to_string(),
                },
            },
            // Неразбираемое сочетание — остаётся обрезанным (для ошибки валидации).
            ExtraRemapping {
                keys: " bad+ ".to_string(),
                remapping: Remapping::Text {
                    value: "b".to_string(),
                },
            },
            ExtraRemapping {
                keys: " ctrl+alt+shift+k ".to_string(),
                remapping: Remapping::Text {
                    value: "c".to_string(),
                },
            },
            // Пустая строка с запуском и пустым путём остаётся — удаляются
            // только пустые заготовки текста.
            ExtraRemapping {
                keys: "  ".to_string(),
                remapping: Remapping::Launch {
                    path: String::new(),
                    args: None,
                    working_dir: None,
                },
            },
        ];
        normalize_extra_rows(&mut extras);
        assert_eq!(extras.len(), 5);
        assert_eq!(extras[0].keys, "Ctrl+Alt+K");
        assert_eq!(extras[1].keys, String::new());
        assert_eq!(extras[2].keys, "bad+");
        assert_eq!(extras[3].keys, "Ctrl+Shift+Alt+K");
        assert_eq!(extras[4].keys, String::new());
    }

    #[test]
    fn extra_draft_applies_and_is_undoable() {
        let mut config = Config::default();
        config.extra_remappings.push(ExtraRemapping {
            keys: "Ctrl+Alt+K".to_string(),
            remapping: Remapping::Text {
                value: "исходное".to_string(),
            },
        });
        let mut state = AppState::new(config);
        assert!(!state.is_dirty());

        {
            let draft = state.extra_draft_mut(0);
            draft.action_type = ActionType::Text;
            draft.text = "привет".to_string();
        }
        // Расхождение черновика extra с конфигом — «грязно».
        assert!(state.is_dirty());

        let history_len = state.history.len();
        state.apply_extra_draft(0);
        assert_eq!(
            state.config.extra_remappings[0].remapping,
            Remapping::Text {
                value: "привет".to_string()
            }
        );
        assert!(state.history.len() > history_len, "правка попала в историю");

        state.undo();
        assert_eq!(
            state.config.extra_remappings[0].remapping,
            Remapping::Text {
                value: "исходное".to_string()
            }
        );
    }

    #[test]
    fn sequence_draft_builds_remapping() {
        let mut draft = KeyDraft::new();
        draft.action_type = ActionType::Sequence;

        // Пустая последовательность не сохраняется.
        assert_eq!(draft.to_remapping(), None);

        draft.steps.push(StepDraft {
            kind: StepKind::Text,
            text: "Иван".to_string(),
            special_value: String::new(),
            datetime_format: String::new(),
            delay_ms: 0,
            step_key: HotkeyKey::Tab,
            step_modifiers: Vec::new(),
        });
        draft.steps.push(StepDraft {
            kind: StepKind::Key,
            text: String::new(),
            special_value: String::new(),
            datetime_format: String::new(),
            delay_ms: 0,
            step_key: HotkeyKey::Tab,
            step_modifiers: Vec::new(),
        });

        match draft.to_remapping() {
            Some(Remapping::Sequence { steps }) => {
                assert_eq!(steps.len(), 2);
                assert_eq!(
                    steps[0],
                    Step::Text {
                        value: "Иван".to_string()
                    }
                );
                assert_eq!(steps[1], Step::Key { key: StepKey::Tab });
            }
            other => panic!("ожидалась последовательность: {other:?}"),
        }
    }

    #[test]
    fn hotkey_draft_roundtrip() {
        let remapping = Remapping::Hotkey {
            modifiers: vec![Modifier::Ctrl, Modifier::Shift],
            key: HotkeyKey::S,
        };
        let draft = KeyDraft::from_remapping(Some(&remapping));
        assert_eq!(draft.action_type, ActionType::Hotkey);
        assert_eq!(
            draft.hotkey_modifiers,
            vec![Modifier::Ctrl, Modifier::Shift]
        );
        assert_eq!(draft.hotkey_key, HotkeyKey::S);
        assert_eq!(draft.to_remapping(), Some(remapping));

        // Без модификаторов сочетание тоже сохраняется: нажатие одной клавиши.
        let single = KeyDraft::from_remapping(Some(&Remapping::Hotkey {
            modifiers: Vec::new(),
            key: HotkeyKey::Tab,
        }));
        assert_eq!(
            single.to_remapping(),
            Some(Remapping::Hotkey {
                modifiers: Vec::new(),
                key: HotkeyKey::Tab
            })
        );
    }

    #[test]
    fn clear_button_resets_draft_completely() {
        let remapping = Remapping::DateTime {
            format: "%Y".to_string(),
        };
        let mut draft = KeyDraft::from_remapping(Some(&remapping));
        draft.special_index = 3;
        draft.clear();
        assert_eq!(draft.to_remapping(), None);
        assert!(draft.datetime_format.is_empty());
        assert_eq!(draft.special_index, 0);
        assert_eq!(draft, KeyDraft::new());
    }

    #[test]
    fn clear_is_undoable_and_leaves_clean_state() {
        let mut state = AppState::new(Config::default());
        {
            let draft = state.draft_mut(KeyId::F1);
            draft.action_type = ActionType::DateTime;
            draft.datetime_format = "%Y".to_string();
        }
        state.apply_draft(KeyId::F1);
        assert!(state.config.remappings.contains_key(&KeyId::F1));

        state.draft_mut(KeyId::F1).clear();
        state.apply_draft(KeyId::F1);
        assert!(!state.config.remappings.contains_key(&KeyId::F1));
        assert!(!state.is_dirty());

        state.undo();
        assert_eq!(
            state.config.remappings.get(&KeyId::F1),
            Some(&Remapping::DateTime {
                format: "%Y".to_string()
            })
        );
    }

    #[test]
    fn sequence_roundtrip_from_remapping() {
        let remapping = Remapping::Sequence {
            steps: vec![
                Step::Text {
                    value: "Отчёт".to_string(),
                },
                Step::Key {
                    key: StepKey::Enter,
                },
                Step::Delay { ms: 100 },
            ],
        };
        let draft = KeyDraft::from_remapping(Some(&remapping));
        assert_eq!(draft.action_type, ActionType::Sequence);
        assert_eq!(draft.steps.len(), 3);
        assert_eq!(draft.to_remapping(), Some(remapping));
    }

    #[test]
    fn normalize_infers_sequence_from_filled_steps() {
        let mut draft = KeyDraft::new();
        draft.steps.push(StepDraft {
            kind: StepKind::Key,
            text: String::new(),
            special_value: String::new(),
            datetime_format: String::new(),
            delay_ms: 0,
            step_key: HotkeyKey::Enter,
            step_modifiers: Vec::new(),
        });
        draft.normalize();
        assert_eq!(draft.action_type, ActionType::Sequence);
        assert!(draft.to_remapping().is_some());
    }

    #[test]
    fn empty_hotstring_rows_are_dropped_on_save() {
        let dir = std::env::temp_dir().join("keyremapper-gui-test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("hotstrings.json");

        let mut state = AppState::new(Config::default());
        state.config.hotstrings.push(Hotstring {
            trigger: String::new(),
            value: String::new(),
        });
        state.config.hotstrings.push(Hotstring {
            trigger: ";д".to_string(),
            value: "договор".to_string(),
        });
        state.save(&path);

        assert!(state.status.as_ref().is_some_and(|(ok, _)| *ok));
        let saved = Config::load(&path).expect("конфиг должен загружаться");
        assert_eq!(saved.hotstrings.len(), 1);
        assert_eq!(saved.hotstrings[0].trigger, ";д");
    }

    #[test]
    fn dirty_tracking_detects_config_and_draft_changes() {
        let dir =
            std::env::temp_dir().join(format!("keyremapper-gui-dirty-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("config.json");

        let mut state = AppState::new(Config::default());
        assert!(!state.is_dirty());

        // Выбор клавиши без правок — не «грязно».
        state.selected = Some(Target::Key(KeyId::F1));
        state.draft_mut(KeyId::F1);
        assert!(!state.is_dirty());

        // Правка черновика — грязно.
        let draft = state.draft_mut(KeyId::F1);
        draft.action_type = ActionType::Text;
        draft.text = "привет".to_string();
        assert!(state.is_dirty());

        // Применение черновика меняет конфигурацию — всё ещё грязно (не сохранено).
        state.apply_draft(KeyId::F1);
        assert!(state.is_dirty());

        // После сохранения — чисто.
        state.save(&path);
        assert!(!state.is_dirty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_writes_valid_config_to_disk() {
        let dir = std::env::temp_dir().join("keyremapper-gui-test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("config.json");

        let mut state = AppState::new(Config::default());
        state.drafts[AppState::draft_slot(KeyId::F1)] = Some(text_draft("текст"));
        state.apply_draft(KeyId::F1);
        state
            .config
            .target_processes
            .push(TargetProcess::new("notepad.exe"));
        state.save(&path);

        assert!(state.status.as_ref().is_some_and(|(ok, _)| *ok));
        let saved = Config::load(&path).expect("конфиг должен загружаться");
        assert_eq!(saved.remappings.len(), 1);
        assert_eq!(saved.target_processes.len(), 1);
    }

    #[test]
    fn save_reports_invalid_config() {
        let dir = std::env::temp_dir().join("keyremapper-gui-test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("invalid.json");

        let mut state = AppState::new(Config::default());
        state
            .config
            .target_processes
            .push(TargetProcess::new("   "));
        state.save(&path);

        assert!(state.status.as_ref().is_some_and(|(ok, _)| !*ok));
    }

    #[test]
    fn save_lists_multiple_validation_errors() {
        let dir = std::env::temp_dir().join("keyremapper-gui-test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("multi_invalid.json");

        let mut state = AppState::new(Config::default());
        state
            .config
            .target_processes
            .push(TargetProcess::new("   "));
        state.config.hotstrings.push(Hotstring {
            trigger: String::new(),
            value: "текст".to_string(),
        });
        state.save(&path);

        let message = state
            .status
            .as_ref()
            .map(|(_, m)| m.clone())
            .unwrap_or_default();
        assert!(message.contains("Найдено ошибок: 2"), "{message}");
        assert!(message.contains("target_processes[0]"), "{message}");
        assert!(message.contains("hotstrings[0]"), "{message}");
    }

    #[test]
    fn history_undo_and_redo_restore_config() {
        let mut state = AppState::new(Config::default());
        state.config.hotstrings.push(Hotstring {
            trigger: ";д".to_string(),
            value: "один".to_string(),
        });
        state.push_history();
        state.config.hotstrings.push(Hotstring {
            trigger: ";и".to_string(),
            value: "два".to_string(),
        });
        assert_eq!(state.config.hotstrings.len(), 2);

        state.undo();
        assert_eq!(state.config.hotstrings.len(), 1);
        assert!(state.status.as_ref().is_some_and(|(ok, _)| *ok));

        state.redo();
        assert_eq!(state.config.hotstrings.len(), 2);
    }

    #[test]
    fn history_is_capped_at_fifty() {
        let mut state = AppState::new(Config::default());
        for index in 0..60 {
            state.config.hotstrings.push(Hotstring {
                trigger: format!(";t{index}"),
                value: "x".to_string(),
            });
            state.push_history();
        }
        assert_eq!(state.history.len(), HISTORY_LIMIT);
    }

    #[test]
    fn coalesced_history_merges_consecutive_edits() {
        let mut state = AppState::new(Config::default());
        // Порядок как в UI: снимок кладётся ДО применения правки кадра.
        state.push_history_coalesced("hotstring:0");
        state.config.hotstrings.push(Hotstring {
            trigger: ";д".to_string(),
            value: "один".to_string(),
        });
        // Та же серия — второй снимок не кладётся.
        state.push_history_coalesced("hotstring:0");
        state.config.hotstrings[0].value = "два".to_string();
        assert_eq!(state.history.len(), 1);

        // Другая серия — новый снимок (состояние после первой серии).
        state.push_history_coalesced("hotstring:1");
        state.config.hotstrings[0].value = "три".to_string();
        assert_eq!(state.history.len(), 2);

        // Шаг за шагом: сначала отменяется вторая серия, затем первая.
        state.undo();
        assert_eq!(state.config.hotstrings.len(), 1);
        assert_eq!(state.config.hotstrings[0].value, "два");
        state.undo();
        assert!(state.config.hotstrings.is_empty());
    }

    #[test]
    fn plain_push_history_breaks_coalescing() {
        let mut state = AppState::new(Config::default());
        state.push_history_coalesced("a");
        state.push_history();
        state.push_history_coalesced("a");
        assert_eq!(state.history.len(), 2);
    }

    #[test]
    fn apply_process_edits_stores_raw_values() {
        let mut filters = vec![TargetProcess::new("")];
        let edits = vec![ProcessEdit {
            index: 0,
            name: "notepad.exe".to_string(),
            path: "C:\\Program Files\\App\\app.exe".to_string(),
            title_regex: String::new(),
        }];
        apply_process_edits(&mut filters, &edits);
        assert_eq!(filters[0].name.as_deref(), Some("notepad.exe"));
        // Пробелы внутри пути сохранены как введены.
        assert_eq!(
            filters[0].path.as_deref(),
            Some("C:\\Program Files\\App\\app.exe")
        );
        assert_eq!(filters[0].title_regex, None);
    }

    #[test]
    fn process_edits_are_undoable() {
        let mut state = AppState::new(Config::default());
        state
            .config
            .target_processes
            .push(TargetProcess::new("notepad.exe"));
        let edits = vec![ProcessEdit {
            index: 0,
            name: "notepad.exe".to_string(),
            path: "C:\\a.exe".to_string(),
            title_regex: String::new(),
        }];
        state.push_history_coalesced("target:0");
        apply_process_edits(&mut state.config.target_processes, &edits);
        assert_eq!(
            state.config.target_processes[0].path.as_deref(),
            Some("C:\\a.exe")
        );

        state.undo();
        assert_eq!(state.config.target_processes[0].path, None);
    }

    #[test]
    fn profile_switch_clears_undo_history() {
        let mut app = GuiApp::new(Config::default(), std::path::PathBuf::from("config.json"));
        {
            let draft = app.state.draft_mut(KeyId::F1);
            draft.action_type = ActionType::Text;
            draft.text = "a".to_string();
        }
        app.state.apply_draft(KeyId::F1);
        assert!(!app.state.history.is_empty());

        app.load_config(
            Config::default(),
            Some("game".to_string()),
            "ok".to_string(),
        );
        assert!(app.state.history.is_empty());
        assert!(app.state.redo.is_empty());

        app.state.undo();
        // Конфиг нового профиля не изменился прошлой правкой.
        assert!(!app.state.config.remappings.contains_key(&KeyId::F1));
    }

    #[test]
    fn shorten_path_keeps_tail() {
        assert_eq!(shorten_path("C:\\app.exe"), "C:\\app.exe");
        let long = format!("{}end", "a".repeat(100));
        let shortened = shorten_path(&long);
        assert!(shortened.starts_with('…'));
        assert!(shortened.ends_with("end"));
        assert_eq!(shortened.chars().count(), 61);
    }

    #[test]
    fn headless_layout_fits_various_widths() {
        for (w, h) in [
            (1600.0, 900.0),
            (1000.0, 760.0),
            (780.0, 560.0),
            (500.0, 560.0),
        ] {
            let mut app = GuiApp::new(Config::default(), std::path::PathBuf::from("config.json"));
            let ctx = egui::Context::default();
            crate::ui_style::apply_theme(&ctx, true);
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w, h),
                )),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                app.draw_top_panel(ctx);
                app.draw_status_bar(ctx);
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.draw_overview(ui);
                });
            });
            let used = ctx.used_rect();
            assert!(used.left() >= -1.0, "width {w}: left overflow {used:?}");
            assert!(
                used.right() <= w + 1.0,
                "width {w}: right overflow {used:?} (w={w})"
            );
            assert!(used.top() >= -1.0, "width {w}: top overflow {used:?}");
        }
    }

    #[test]
    fn text_field_accepts_typed_text() {
        let mut app = GuiApp::new(Config::default(), std::path::PathBuf::from("config.json"));
        app.state.selected = Some(Target::Key(KeyId::F5));
        {
            let draft = app.state.draft_mut(KeyId::F5);
            draft.action_type = ActionType::Text;
        }
        let ctx = egui::Context::default();
        crate::ui_style::apply_theme(&ctx, true);
        let make_raw = |events: Vec<egui::Event>| egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 700.0),
            )),
            events,
            ..Default::default()
        };
        let draw = |ctx: &egui::Context, app: &mut GuiApp| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.draw_key_tab(ui);
            });
        };
        let output = ctx.run(make_raw(vec![]), |ctx| draw(ctx, &mut app));
        let mut label_pos = None;
        for clipped in &output.shapes {
            if let egui::Shape::Text(t) = &clipped.shape {
                if t.galley.text().contains("Текст, который вставляется") {
                    label_pos = Some(t.pos);
                }
            }
        }
        let pos = label_pos.expect("подпись поля текста не найдена") + egui::vec2(120.0, 60.0);
        let click_down = egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        };
        let click_up = egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        };
        let _ = ctx.run(
            make_raw(vec![egui::Event::PointerMoved(pos), click_down.clone()]),
            |ctx| draw(ctx, &mut app),
        );
        let _ = ctx.run(make_raw(vec![click_up]), |ctx| draw(ctx, &mut app));
        let _ = ctx.run(
            make_raw(vec![egui::Event::Text("тест".to_string())]),
            |ctx| draw(ctx, &mut app),
        );
        // Вставка из буфера приходит событием Paste (в т.ч. от обхода
        // нелатинской раскладки в update).
        let _ = ctx.run(
            make_raw(vec![egui::Event::Paste(" и вставка".to_string())]),
            |ctx| draw(ctx, &mut app),
        );
        let text = app.state.drafts[AppState::draft_slot(KeyId::F5)]
            .as_ref()
            .map(|draft| draft.text.clone())
            .unwrap_or_default();
        assert_eq!(text, "тест и вставка");
        assert_eq!(
            app.state.config.remappings.get(&KeyId::F5),
            Some(&Remapping::Text {
                value: "тест и вставка".to_string()
            })
        );
    }
}

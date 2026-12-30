//! Вкладка «Клавиша»: редактор назначений, обзор и карточка предпросмотра.

use eframe::egui;

use super::{Tab, Target};
use crate::config::{
    hotkey_label, is_key_enabled, HotkeyKey, KeyId, Modifier, Remapping, Step, MAX_DELAY_MS,
};
use crate::input::Action;
use crate::ui_style::{
    card, chip, empty_state, error_label, hint, info_label, kbd_combo, keycap, muted,
    primary_button, section_header, semibold, subcard, success_label, token_chip, tokens,
    warning_label, ACCENT, DATETIME_STRIP, HOTKEY_STRIP, LAUNCH_STRIP, SEQUENCE_STRIP,
    SYMBOL_STRIP,
};
use crate::{datetime, special_chars};

/// Тип действия, выбранное в редакторе. Отделяется от `Remapping`,
/// чтобы пользователь мог начать настройку до ввода значений.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ActionType {
    None,
    Text,
    SpecialChar,
    DateTime,
    Sequence,
    Hotkey,
    Launch,
}

impl ActionType {
    const ALL: [ActionType; 7] = [
        ActionType::None,
        ActionType::Text,
        ActionType::SpecialChar,
        ActionType::DateTime,
        ActionType::Sequence,
        ActionType::Hotkey,
        ActionType::Launch,
    ];

    fn title(self) -> &'static str {
        match self {
            ActionType::None => "Не назначено",
            ActionType::Text => "Текст",
            ActionType::SpecialChar => "Спецсимвол",
            ActionType::DateTime => "Дата/время",
            ActionType::Sequence => "Последовательность",
            ActionType::Hotkey => "Сочетание клавиш",
            ActionType::Launch => "Запуск",
        }
    }

    fn from_remapping(remapping: Option<&Remapping>) -> Self {
        match remapping {
            Some(Remapping::Text { .. }) => ActionType::Text,
            Some(Remapping::SpecialChar { .. }) => ActionType::SpecialChar,
            Some(Remapping::DateTime { .. }) => ActionType::DateTime,
            Some(Remapping::Sequence { .. }) => ActionType::Sequence,
            Some(Remapping::Hotkey { .. }) => ActionType::Hotkey,
            Some(Remapping::Launch { .. }) => ActionType::Launch,
            None => ActionType::None,
        }
    }
}

/// Тип шага последовательности в редакторе.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StepKind {
    Text,
    SpecialChar,
    DateTime,
    Key,
    Hotkey,
    Delay,
}

impl StepKind {
    const ALL: [StepKind; 6] = [
        StepKind::Text,
        StepKind::SpecialChar,
        StepKind::DateTime,
        StepKind::Key,
        StepKind::Hotkey,
        StepKind::Delay,
    ];

    fn title(self) -> &'static str {
        match self {
            StepKind::Text => "Текст",
            StepKind::SpecialChar => "Спецсимвол",
            StepKind::DateTime => "Дата/время",
            StepKind::Key => "Клавиша",
            StepKind::Hotkey => "Сочетание клавиш",
            StepKind::Delay => "Пауза",
        }
    }
}

/// Действие с порядком шага в последовательности.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StepMove {
    Up,
    Down,
    Duplicate,
    MoveTo(usize),
}

/// Содержимое карточки «Предпросмотр» на вкладке «Клавиша».
#[derive(Debug, Clone)]
enum PreviewContent {
    Text(String),
    Steps(Vec<String>),
}

/// Промежуточное состояние одного шага последовательности.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct StepDraft {
    pub(super) kind: StepKind,
    pub(super) text: String,
    pub(super) special_value: String,
    pub(super) datetime_format: String,
    pub(super) delay_ms: u64,
    /// Клавиша для `StepKind::Key` и клавиша сочетания для `StepKind::Hotkey`.
    pub(super) step_key: HotkeyKey,
    /// Модификаторы сочетания (`StepKind::Hotkey`).
    pub(super) step_modifiers: Vec<Modifier>,
}

impl StepDraft {
    fn new() -> Self {
        Self {
            kind: StepKind::Text,
            text: String::new(),
            special_value: String::new(),
            datetime_format: KeyDraft::default_datetime_format().to_string(),
            delay_ms: 50,
            step_key: HotkeyKey::Tab,
            step_modifiers: Vec::new(),
        }
    }

    fn from_step(step: &Step) -> Self {
        let mut draft = Self::new();
        match step {
            Step::Text { value } => {
                draft.kind = StepKind::Text;
                draft.text = value.clone();
            }
            Step::SpecialChar { value } => {
                draft.kind = StepKind::SpecialChar;
                draft.special_value = value.clone();
            }
            Step::DateTime { format } => {
                draft.kind = StepKind::DateTime;
                draft.datetime_format = format.clone();
            }
            Step::Key { key } => {
                draft.kind = StepKind::Key;
                draft.step_key = *key;
            }
            Step::Hotkey { modifiers, key } => {
                draft.kind = StepKind::Hotkey;
                draft.step_modifiers = modifiers.clone();
                draft.step_key = *key;
            }
            Step::Delay { ms } => {
                draft.kind = StepKind::Delay;
                draft.delay_ms = *ms;
            }
        }
        draft
    }

    /// Заполнен ли шаг так, что его можно сохранить.
    fn is_filled(&self) -> bool {
        match self.kind {
            StepKind::Text => !self.text.trim().is_empty(),
            StepKind::SpecialChar => !self.special_value.trim().is_empty(),
            StepKind::DateTime => !self.datetime_format.trim().is_empty(),
            StepKind::Key | StepKind::Hotkey => true,
            StepKind::Delay => self.delay_ms > 0,
        }
    }

    fn to_step(&self) -> Option<Step> {
        match self.kind {
            StepKind::Text if self.is_filled() => Some(Step::Text {
                value: self.text.clone(),
            }),
            StepKind::SpecialChar if self.is_filled() => Some(Step::SpecialChar {
                value: self.special_value.clone(),
            }),
            StepKind::DateTime if self.is_filled() => Some(Step::DateTime {
                format: self.datetime_format.clone(),
            }),
            StepKind::Key => Some(Step::Key { key: self.step_key }),
            StepKind::Hotkey => Some(Step::Hotkey {
                modifiers: self.step_modifiers.clone(),
                key: self.step_key,
            }),
            StepKind::Delay if self.is_filled() => Some(Step::Delay { ms: self.delay_ms }),
            _ => None,
        }
    }

    /// Строка предпросмотра шага.
    fn preview(&self) -> Option<String> {
        match self.kind {
            StepKind::Text if self.is_filled() => Some(self.text.clone()),
            StepKind::SpecialChar if self.is_filled() => Some(self.special_value.clone()),
            StepKind::DateTime if self.is_filled() => {
                datetime::format_now(&self.datetime_format).ok()
            }
            StepKind::Key => Some(format!("[{}]", self.step_key.title())),
            StepKind::Hotkey => Some(hotkey_label(&self.step_modifiers, self.step_key)),
            StepKind::Delay if self.is_filled() => Some(format!("пауза {} мс", self.delay_ms)),
            _ => None,
        }
    }
}

/// Промежуточное состояние редактора выбранной клавиши.
///
/// Хранится отдельно от `Config`, чтобы незавершённые правки не ломали
/// валидацию при переключении между клавишами.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct KeyDraft {
    pub(super) action_type: ActionType,
    pub(super) text: String,
    pub(super) special_value: String,
    pub(super) special_index: usize,
    pub(super) datetime_format: String,
    pub(super) steps: Vec<StepDraft>,
    /// Модификаторы сочетания клавиш (`ActionType::Hotkey`).
    pub(super) hotkey_modifiers: Vec<Modifier>,
    /// Клавиша сочетания клавиш (`ActionType::Hotkey`).
    pub(super) hotkey_key: HotkeyKey,
    /// Путь запуска (`ActionType::Launch`).
    pub(super) launch_path: String,
    /// Аргументы запуска (`ActionType::Launch`).
    pub(super) launch_args: String,
    /// Рабочий каталог запуска (`ActionType::Launch`).
    pub(super) launch_working_dir: String,
}

impl KeyDraft {
    pub(super) fn new() -> Self {
        Self {
            action_type: ActionType::None,
            text: String::new(),
            special_value: String::new(),
            special_index: 0,
            datetime_format: String::new(),
            steps: Vec::new(),
            hotkey_modifiers: Vec::new(),
            hotkey_key: HotkeyKey::Tab,
            launch_path: String::new(),
            launch_args: String::new(),
            launch_working_dir: String::new(),
        }
    }

    /// Первый пресет формата подставляется при выборе типа «Дата/время»,
    /// а не заранее: иначе черновик всегда выглядел бы заполненным.
    pub(super) fn default_datetime_format() -> &'static str {
        datetime::FORMATS
            .first()
            .map(|preset| preset.format)
            .unwrap_or("%Y-%m-%d")
    }

    /// Полный сброс черновика к состоянию «не назначено».
    pub(super) fn clear(&mut self) {
        *self = Self::new();
    }

    pub(super) fn from_remapping(remapping: Option<&Remapping>) -> Self {
        let mut draft = Self::new();
        draft.action_type = ActionType::from_remapping(remapping);

        match remapping {
            Some(Remapping::Text { value }) => draft.text = value.clone(),
            Some(Remapping::SpecialChar { value, .. }) => {
                draft.special_value = value.clone();
                draft.special_index = special_chars::CATALOG
                    .iter()
                    .position(|item| item.value == value)
                    .unwrap_or(0);
            }
            Some(Remapping::DateTime { format }) => draft.datetime_format = format.clone(),
            Some(Remapping::Sequence { steps }) => {
                draft.steps = steps.iter().map(StepDraft::from_step).collect();
            }
            Some(Remapping::Hotkey { modifiers, key }) => {
                draft.hotkey_modifiers = modifiers.clone();
                draft.hotkey_key = *key;
            }
            Some(Remapping::Launch {
                path,
                args,
                working_dir,
            }) => {
                draft.launch_path = path.clone();
                draft.launch_args = args.clone().unwrap_or_default();
                draft.launch_working_dir = working_dir.clone().unwrap_or_default();
            }
            None => {}
        }

        draft
    }

    /// Приводит черновик к согласованному виду: если тип не выбран, но одно
    /// из полей заполнено, тип определяется по этому полю.
    ///
    /// Без этого набранный текст молча терялся бы до явного выбора типа
    /// в выпадающем списке.
    pub(super) fn normalize(&mut self) {
        if self.action_type != ActionType::None {
            return;
        }
        if !self.text.trim().is_empty() {
            self.action_type = ActionType::Text;
        } else if !self.special_value.trim().is_empty() {
            self.action_type = ActionType::SpecialChar;
        } else if !self.datetime_format.trim().is_empty() {
            self.action_type = ActionType::DateTime;
        } else if self.steps.iter().any(StepDraft::is_filled) {
            self.action_type = ActionType::Sequence;
        } else if !self.launch_path.trim().is_empty() {
            self.action_type = ActionType::Launch;
        }
    }

    /// Собирает `Remapping` из черновика. Пустые значения означают «не назначено».
    pub(super) fn to_remapping(&self) -> Option<Remapping> {
        match self.action_type {
            ActionType::None => None,
            ActionType::Text => {
                if self.text.trim().is_empty() {
                    None
                } else {
                    Some(Remapping::Text {
                        value: self.text.clone(),
                    })
                }
            }
            ActionType::SpecialChar => {
                if self.special_value.trim().is_empty() {
                    None
                } else {
                    // Если символ есть в каталоге — сохраняем его подпись.
                    let label = special_chars::CATALOG
                        .iter()
                        .find(|item| item.value == self.special_value)
                        .map(|item| item.name.to_string());
                    Some(Remapping::SpecialChar {
                        value: self.special_value.clone(),
                        label,
                    })
                }
            }
            ActionType::DateTime => {
                if self.datetime_format.trim().is_empty() {
                    None
                } else {
                    Some(Remapping::DateTime {
                        format: self.datetime_format.clone(),
                    })
                }
            }
            ActionType::Sequence => {
                let steps: Vec<Step> = self.steps.iter().filter_map(StepDraft::to_step).collect();
                if steps.is_empty() {
                    None
                } else {
                    Some(Remapping::Sequence { steps })
                }
            }
            ActionType::Hotkey => Some(Remapping::Hotkey {
                modifiers: self.hotkey_modifiers.clone(),
                key: self.hotkey_key,
            }),
            ActionType::Launch => {
                let path = self.launch_path.trim();
                if path.is_empty() {
                    None
                } else {
                    let args = self.launch_args.trim();
                    let working_dir = self.launch_working_dir.trim();
                    Some(Remapping::Launch {
                        path: path.to_string(),
                        args: (!args.is_empty()).then(|| args.to_string()),
                        working_dir: (!working_dir.is_empty()).then(|| working_dir.to_string()),
                    })
                }
            }
        }
    }
}

/// Куда записывается результат записи горячих клавиш.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RecorderTarget {
    /// `settings.toggle_hotkey`.
    Toggle,
    /// `extra_remappings[index].keys`.
    ExtraKeys(usize),
    /// Сочетание внутри черновика: действие или шаг последовательности.
    Draft {
        /// Какой черновик: клавиша F1–F12 или дополнительное сочетание.
        owner: DraftOwner,
        /// `None` — сочетание действия, `Some(i)` — i-й шаг последовательности.
        step: Option<usize>,
    },
}

/// Владелец черновика в рекордере сочетаний клавиш.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DraftOwner {
    Key(KeyId),
    Extra(usize),
}

/// Клавиша egui → [`HotkeyKey`]; `None`, если клавишу нельзя использовать
/// в сочетаниях (пунктуация, Copy/Cut/Paste и прочее).
pub(super) fn hotkey_key_from_egui(key: egui::Key) -> Option<HotkeyKey> {
    use egui::Key as K;
    match key {
        K::ArrowLeft => Some(HotkeyKey::Left),
        K::ArrowRight => Some(HotkeyKey::Right),
        K::ArrowUp => Some(HotkeyKey::Up),
        K::ArrowDown => Some(HotkeyKey::Down),
        K::Escape => Some(HotkeyKey::Escape),
        K::Tab => Some(HotkeyKey::Tab),
        K::Backspace => Some(HotkeyKey::Backspace),
        K::Enter => Some(HotkeyKey::Enter),
        K::Space => Some(HotkeyKey::Space),
        K::Insert => Some(HotkeyKey::Insert),
        K::Delete => Some(HotkeyKey::Delete),
        K::Home => Some(HotkeyKey::Home),
        K::End => Some(HotkeyKey::End),
        K::PageUp => Some(HotkeyKey::PageUp),
        K::PageDown => Some(HotkeyKey::PageDown),
        K::F1 => Some(HotkeyKey::F1),
        K::F2 => Some(HotkeyKey::F2),
        K::F3 => Some(HotkeyKey::F3),
        K::F4 => Some(HotkeyKey::F4),
        K::F5 => Some(HotkeyKey::F5),
        K::F6 => Some(HotkeyKey::F6),
        K::F7 => Some(HotkeyKey::F7),
        K::F8 => Some(HotkeyKey::F8),
        K::F9 => Some(HotkeyKey::F9),
        K::F10 => Some(HotkeyKey::F10),
        K::F11 => Some(HotkeyKey::F11),
        K::F12 => Some(HotkeyKey::F12),
        K::Num0 => Some(HotkeyKey::Digit0),
        K::Num1 => Some(HotkeyKey::Digit1),
        K::Num2 => Some(HotkeyKey::Digit2),
        K::Num3 => Some(HotkeyKey::Digit3),
        K::Num4 => Some(HotkeyKey::Digit4),
        K::Num5 => Some(HotkeyKey::Digit5),
        K::Num6 => Some(HotkeyKey::Digit6),
        K::Num7 => Some(HotkeyKey::Digit7),
        K::Num8 => Some(HotkeyKey::Digit8),
        K::Num9 => Some(HotkeyKey::Digit9),
        K::A => Some(HotkeyKey::A),
        K::B => Some(HotkeyKey::B),
        K::C => Some(HotkeyKey::C),
        K::D => Some(HotkeyKey::D),
        K::E => Some(HotkeyKey::E),
        K::F => Some(HotkeyKey::F),
        K::G => Some(HotkeyKey::G),
        K::H => Some(HotkeyKey::H),
        K::I => Some(HotkeyKey::I),
        K::J => Some(HotkeyKey::J),
        K::K => Some(HotkeyKey::K),
        K::L => Some(HotkeyKey::L),
        K::M => Some(HotkeyKey::M),
        K::N => Some(HotkeyKey::N),
        K::O => Some(HotkeyKey::O),
        K::P => Some(HotkeyKey::P),
        K::Q => Some(HotkeyKey::Q),
        K::R => Some(HotkeyKey::R),
        K::S => Some(HotkeyKey::S),
        K::T => Some(HotkeyKey::T),
        K::U => Some(HotkeyKey::U),
        K::V => Some(HotkeyKey::V),
        K::W => Some(HotkeyKey::W),
        K::X => Some(HotkeyKey::X),
        K::Y => Some(HotkeyKey::Y),
        K::Z => Some(HotkeyKey::Z),
        _ => None,
    }
}

/// Модификаторы egui → [`Modifier`] в каноническом порядке (Ctrl, Shift, Alt, Win).
/// Win берётся из `mac_cmd`: на Windows `cmd` зеркалит `ctrl`.
pub(super) fn hotkey_modifiers_from_egui(modifiers: egui::Modifiers) -> Vec<Modifier> {
    let mut result = Vec::new();
    if modifiers.ctrl {
        result.push(Modifier::Ctrl);
    }
    if modifiers.shift {
        result.push(Modifier::Shift);
    }
    if modifiers.alt {
        result.push(Modifier::Alt);
    }
    if modifiers.mac_cmd {
        result.push(Modifier::Win);
    }
    result
}

/// Разбивает подпись сочетания на части для [`kbd_combo`]
/// («Ctrl+Shift+F12» → ["Ctrl", "Shift", "F12"]).
pub(super) fn combo_parts(label: &str) -> Vec<&str> {
    label
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect()
}

/// Чекбоксы модификаторов сочетания: не больше трёх и без повторов.
fn draw_modifier_checkboxes(ui: &mut egui::Ui, modifiers: &mut Vec<Modifier>, changed: &mut bool) {
    ui.horizontal(|ui| {
        ui.label("Модификаторы:");
        for modifier in Modifier::ALL {
            let mut checked = modifiers.contains(&modifier);
            // Когда три модификатора уже отмечены, остальные чекбоксы
            // отключаются — четвёртый просто не выбрать.
            let available = checked || modifiers.len() < 3;
            if ui
                .add_enabled(
                    available,
                    egui::Checkbox::new(&mut checked, modifier.title()),
                )
                .changed()
            {
                if checked {
                    modifiers.push(modifier);
                } else {
                    modifiers.retain(|item| *item != modifier);
                }
                *changed = true;
            }
        }
    });
}

/// Выпадающий список клавиши сочетания.
fn draw_key_combo(ui: &mut egui::Ui, key: &mut HotkeyKey, changed: &mut bool, combo_id: &str) {
    ui.horizontal(|ui| {
        ui.label("Клавиша:");
        egui::ComboBox::from_id_source(combo_id)
            .selected_text(key.title())
            .show_ui(ui, |ui| {
                for candidate in HotkeyKey::ALL {
                    if ui
                        .selectable_value(key, candidate, candidate.title())
                        .changed()
                    {
                        *changed = true;
                    }
                }
            });
    });
}

/// Подпись комбо выбора спецсимвола: из каталога или «свой символ».
pub(super) fn special_combo_text(value: &str) -> String {
    if let Some(item) = special_chars::CATALOG
        .iter()
        .find(|item| item.value == value)
    {
        return format!("{} — {}", item.value, item.name);
    }
    if value.trim().is_empty() {
        "Свой символ".to_string()
    } else {
        format!("Свой символ: {value}")
    }
}

/// Строковое представление действий для поля-приёмника вкладки «Проверка»:
/// текст как есть, Tab и Enter — настоящими служебными символами, остальное —
/// в квадратных скобках.
fn format_check_actions(actions: &[Action]) -> String {
    let mut rendered = String::new();
    for action in actions {
        match action {
            Action::Text(text) => rendered.push_str(text),
            Action::Key(enigo::Key::Tab) => rendered.push('\t'),
            Action::Key(enigo::Key::Return) => rendered.push('\n'),
            Action::Key(_) => rendered.push_str("[клавиша]"),
            Action::Hotkey(_, _) => rendered.push_str("[сочетание клавиш]"),
            Action::Delay(duration) => {
                rendered.push_str(&format!("[пауза {} мс]", duration.as_millis()));
            }
        }
    }
    rendered
}

/// Содержимое карточки-метрики обзора.
struct MetricCard<'a> {
    title: &'a str,
    value: &'a str,
    value_color: egui::Color32,
    note: Option<&'a str>,
    note_color: egui::Color32,
    /// Вся карточка кликабельна; вложенных кнопок нет, чтобы они не
    /// вылезали за пределы карточки.
    clickable: bool,
}

/// Карточка-метрика обзора: заголовок, крупное значение и заметка.
fn stat_card(ui: &mut egui::Ui, size: egui::Vec2, card: MetricCard<'_>) -> egui::Response {
    let t = tokens(ui.visuals().dark_mode);
    let sense = if card.clickable {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_at_least(size, sense);
    let hovered = card.clickable && response.hovered();
    let focused = card.clickable && response.has_focus();
    if card.clickable {
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                format!("{}: {}", card.title, card.value),
            )
        });
    }
    let fill = if hovered { t.surface_hover } else { t.surface };
    let stroke = if hovered || focused {
        egui::Stroke::new(1.5_f32, t.accent)
    } else {
        egui::Stroke::new(1.0_f32, t.border)
    };
    ui.painter()
        .rect(rect, egui::Rounding::same(10.0), fill, stroke);
    ui.painter().text(
        egui::pos2(rect.left() + 14.0, rect.top() + 10.0),
        egui::Align2::LEFT_TOP,
        card.title,
        egui::FontId::proportional(12.5),
        t.text_secondary,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 14.0, rect.top() + 29.0),
        egui::Align2::LEFT_TOP,
        card.value,
        semibold(16.0),
        card.value_color,
    );
    if let Some(note) = card.note {
        ui.painter().text(
            egui::pos2(rect.left() + 14.0, rect.bottom() - 9.0),
            egui::Align2::LEFT_BOTTOM,
            note,
            egui::FontId::proportional(11.5),
            card.note_color,
        );
    }
    response
}

impl super::GuiApp {
    /// Кнопка записи сочетания: «● Записать…» либо акцентная «Нажмите
    /// клавиши… (Esc — отмена)», пока идёт запись. Повторный клик отменяет.
    pub(super) fn draw_recorder_button(&mut self, ui: &mut egui::Ui, target: RecorderTarget) {
        if self.recorder == Some(target) {
            let t = tokens(ui.visuals().dark_mode);
            let button = egui::Button::new(
                egui::RichText::new("● Нажмите клавиши… (Esc — отмена)")
                    .font(semibold(13.0))
                    .color(t.on_accent),
            )
            .fill(t.accent_fill);
            if ui.add(button).clicked() {
                self.recorder = None;
            }
        } else if ui
            .button("● Записать…")
            .on_hover_text("Нажмите сочетание клавиш")
            .clicked()
        {
            self.recorder = Some(target);
        }
    }

    /// Записывает захваченное сочетание в цель рекордера.
    pub(super) fn apply_recorder_result(
        &mut self,
        target: RecorderTarget,
        modifiers: Vec<Modifier>,
        key: HotkeyKey,
    ) {
        let spec = crate::hotkey::HotkeySpec {
            modifiers: modifiers.clone(),
            key,
        };
        let canonical = spec.canonical_label();
        match target {
            RecorderTarget::Toggle => {
                if let Err(err) = crate::hotkey::validate_toggle_hotkey(&spec) {
                    self.state
                        .set_status((false, format!("Недопустимая горячая клавиша: {err}")));
                    return;
                }
                if self.state.config.extra_remappings.iter().any(|extra| {
                    crate::hotkey::parse_hotkey(&extra.keys)
                        .map(|other| other.canonical_label() == canonical)
                        .unwrap_or(false)
                }) {
                    self.state.set_status((
                        false,
                        format!("Сочетание {canonical} уже занято дополнительным сочетанием"),
                    ));
                    return;
                }
                self.state.push_history();
                self.state.config.settings.toggle_hotkey = canonical.clone();
                let warning = if crate::hotkey::is_common_combo(&spec) {
                    " Внимание: часто используемое сочетание — перехват заблокирует его в других окнах"
                } else {
                    ""
                };
                self.state
                    .set_status((true, format!("Горячая клавиша: {canonical}.{warning}")));
            }
            RecorderTarget::ExtraKeys(index) => {
                if let Err(err) = crate::hotkey::validate_extra_trigger(&spec) {
                    self.state
                        .set_status((false, format!("Недопустимое сочетание: {err}")));
                    return;
                }
                if crate::hotkey::parse_hotkey(&self.state.config.settings.toggle_hotkey)
                    .map(|toggle| toggle.canonical_label() == canonical)
                    .unwrap_or(false)
                {
                    self.state.set_status((
                        false,
                        format!(
                            "Сочетание {canonical} уже используется как горячая клавиша переключения"
                        ),
                    ));
                    return;
                }
                if self.state.config.extra_remappings.iter().enumerate().any(
                    |(other_index, extra)| {
                        other_index != index
                            && crate::hotkey::parse_hotkey(&extra.keys)
                                .map(|other| other.canonical_label() == canonical)
                                .unwrap_or(false)
                    },
                ) {
                    self.state.set_status((
                        false,
                        format!(
                            "Сочетание {canonical} уже задано в другом дополнительном сочетании"
                        ),
                    ));
                    return;
                }
                self.state.push_history();
                if let Some(extra) = self.state.config.extra_remappings.get_mut(index) {
                    extra.keys = canonical.clone();
                }
                let warning = if crate::hotkey::is_common_combo(&spec) {
                    " Внимание: часто используемое сочетание — перехват заблокирует его в других окнах"
                } else {
                    ""
                };
                self.state.set_status((
                    true,
                    format!("Дополнительное сочетание: {canonical}.{warning}"),
                ));
            }
            RecorderTarget::Draft { owner, step } => match owner {
                DraftOwner::Key(key_id) => {
                    let slot = super::AppState::draft_slot(key_id);
                    if let Some(draft) = self.state.drafts[slot].as_mut() {
                        match step {
                            None => {
                                draft.hotkey_modifiers = modifiers;
                                draft.hotkey_key = key;
                            }
                            Some(index) => {
                                if let Some(step) = draft.steps.get_mut(index) {
                                    step.step_modifiers = modifiers;
                                    step.step_key = key;
                                }
                            }
                        }
                    }
                    self.state.apply_draft(key_id);
                }
                DraftOwner::Extra(index) => {
                    if let Some(draft) = self.state.extra_drafts.get_mut(index) {
                        if let Some(draft) = draft.as_mut() {
                            match step {
                                None => {
                                    draft.hotkey_modifiers = modifiers;
                                    draft.hotkey_key = key;
                                }
                                Some(step_index) => {
                                    if let Some(step) = draft.steps.get_mut(step_index) {
                                        step.step_modifiers = modifiers;
                                        step.step_key = key;
                                    }
                                }
                            }
                        }
                    }
                    self.state.apply_extra_draft(index);
                }
            },
        }
    }

    fn draw_key_editor(&mut self, ui: &mut egui::Ui, key: KeyId) -> Option<PreviewContent> {
        // Чекбокс «Клавиша включена» рисуется до захвата черновика: снятие
        // не удаляет назначение, а лишь добавляет клавишу в `disabled_keys`.
        let mut key_enabled = is_key_enabled(key, &self.state.config.settings.disabled_keys);
        let enabled_toggled = ui.checkbox(&mut key_enabled, "Клавиша включена").changed();
        let enabled_value = key_enabled;
        if !enabled_value {
            muted(
                ui,
                "Клавиша отключена: нажатия проходят как обычно, назначение сохранено",
            );
        }
        ui.add_space(4.0);

        // Черновик клонируется из состояния: общий редактор получает его
        // отдельным параметром и не конфликтует с заимствованием self.state.
        let mut draft = self.state.draft_mut(key).clone();
        let (changed, preview) = self.draw_action_editor(ui, &mut draft, DraftOwner::Key(key));
        let slot = super::AppState::draft_slot(key);
        self.state.drafts[slot] = Some(draft);

        if enabled_toggled {
            self.state.push_history();
            if enabled_value {
                self.state
                    .config
                    .settings
                    .disabled_keys
                    .retain(|item| *item != key);
            } else if !self.state.config.settings.disabled_keys.contains(&key) {
                self.state.config.settings.disabled_keys.push(key);
            }
        }

        if changed {
            self.state.apply_draft(key);
        }
        preview
    }

    /// Общий редактор действия: клавишам F1–F12 и дополнительным сочетаниям.
    /// Возвращает флаг «были изменения» и содержимое предпросмотра.
    fn draw_action_editor(
        &mut self,
        ui: &mut egui::Ui,
        draft: &mut KeyDraft,
        owner: DraftOwner,
    ) -> (bool, Option<PreviewContent>) {
        let mut changed = false;
        let mut preview: Option<PreviewContent> = None;
        // Буферы палитры вынесены из AppState: на время отрисовки
        // self.state не должен быть заимствован.
        let mut special_search = std::mem::take(&mut self.state.special_search);
        let mut special_code_input = std::mem::take(&mut self.state.special_code_input);

        {
            ui.horizontal(|ui| {
                ui.label("Действие:");
                egui::ComboBox::from_id_source("action_type")
                    .selected_text(draft.action_type.title())
                    .show_ui(ui, |ui| {
                        for action_type in ActionType::ALL {
                            if ui
                                .selectable_value(
                                    &mut draft.action_type,
                                    action_type,
                                    action_type.title(),
                                )
                                .changed()
                            {
                                changed = true;
                                if action_type == ActionType::DateTime
                                    && draft.datetime_format.trim().is_empty()
                                {
                                    draft.datetime_format =
                                        KeyDraft::default_datetime_format().to_string();
                                }
                            }
                        }
                    });

                if ui.button("Очистить").clicked() {
                    draft.clear();
                    changed = true;
                }
            });

            match draft.action_type {
                ActionType::None => {
                    muted(ui, "Клавиша будет работать как обычно.");
                }
                ActionType::Text => {
                    ui.label("Текст, который вставляется при нажатии:");
                    if ui
                        .add(
                            egui::TextEdit::multiline(&mut draft.text).desired_width(f32::INFINITY),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                    let lines = draft.text.lines().count();
                    let chars = draft.text.chars().count();
                    hint(
                        ui,
                        if lines <= 1 {
                            format!("Символов: {chars}")
                        } else {
                            format!("Строк: {lines}, символов: {chars}")
                        },
                    );
                    hint(
                        ui,
                        "Можно использовать подстановки: %DATE%, %TIME%, %CLIPBOARD%, %SELECTION% (выделенный текст), формат на месте: %DATE:%d.%m.%Y%.",
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button("Вставить из буфера")
                            .on_hover_text("Добавить текст из буфера обмена в конец (Ctrl+V)")
                            .clicked()
                        {
                            if let Some(text) = super::clipboard_text() {
                                draft.text.push_str(&text);
                                changed = true;
                            }
                        }
                        for token in ["%DATE%", "%TIME%", "%CLIPBOARD%", "%SELECTION%"] {
                            if token_chip(ui, token).clicked() {
                                draft.text.push_str(token);
                                changed = true;
                            }
                        }
                    });
                    if !draft.text.trim().is_empty() {
                        preview = Some(PreviewContent::Text(draft.text.clone()));
                    }
                }
                ActionType::SpecialChar => {
                    ui.label("Символ из каталога или свой:");
                    ui.horizontal(|ui| {
                        ui.label("Поиск (имя, код или символ):");
                        ui.add(egui::TextEdit::singleline(&mut special_search));
                    });
                    let query = special_search.trim().to_lowercase();
                    let matched: Vec<usize> = special_chars::CATALOG
                        .iter()
                        .enumerate()
                        .filter(|(_, item)| {
                            query.is_empty()
                                || item.name.to_lowercase().contains(&query)
                                || item.code.to_lowercase().contains(&query)
                                || item.value.to_lowercase().contains(&query)
                        })
                        .map(|(index, _)| index)
                        .collect();
                    if matched.is_empty() {
                        empty_state(
                            ui,
                            "Ничего не найдено",
                            "Измените запрос или введите символ по коду.",
                        );
                    } else {
                        let t = tokens(ui.visuals().dark_mode);
                        let selected_value = draft.special_value.clone();
                        for category in special_chars::CATEGORIES {
                            // При поиске категории без совпадений пропускаются.
                            let category_indices: Vec<usize> = matched
                                .iter()
                                .copied()
                                .filter(|index| {
                                    special_chars::CATALOG[*index].category == *category
                                })
                                .collect();
                            if category_indices.is_empty() {
                                continue;
                            }
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(*category)
                                    .font(semibold(12.5))
                                    .color(t.text_secondary),
                            );
                            ui.horizontal_wrapped(|ui| {
                                for index in category_indices {
                                    let item = &special_chars::CATALOG[index];
                                    let mut button = egui::Button::new(
                                        egui::RichText::new(item.value).size(20.0),
                                    )
                                    .min_size(egui::vec2(44.0, 36.0));
                                    // Выбранный символ подсвечен акцентом.
                                    if selected_value == item.value {
                                        button = button
                                            .fill(t.selection_bg)
                                            .stroke(egui::Stroke::new(1.5_f32, t.accent));
                                    }
                                    let response = ui
                                        .add(button)
                                        .on_hover_text(format!("{} · {}", item.name, item.code));
                                    if response.clicked() {
                                        draft.special_value = item.value.to_string();
                                        draft.special_index = index;
                                        changed = true;
                                    }
                                }
                            });
                        }
                    }

                    ui.add_space(6.0);
                    ui.label("Ввести по коду (например, 0x20BD, 8364 или сам символ):");
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut special_code_input)
                                .desired_width(180.0),
                        );
                        if ui.button("Применить").clicked() {
                            if let Ok(character) =
                                special_chars::parse_char_input(special_code_input.trim())
                            {
                                draft.special_value = character.to_string();
                                changed = true;
                                special_code_input.clear();
                            }
                            // При ошибке поле не очищаем — причина видна ниже.
                        }
                    });
                    let code = special_code_input.trim();
                    if !code.is_empty() {
                        match special_chars::parse_char_input(code) {
                            Ok(character) => {
                                success_label(ui, format!("Будет вставлен символ: {character}"));
                            }
                            Err(err) => {
                                error_label(ui, format!("Неверный код: {err}"));
                            }
                        }
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("Свой символ:");
                        let mut custom = draft.special_value.clone();
                        if ui
                            .add(egui::TextEdit::singleline(&mut custom).desired_width(120.0))
                            .changed()
                        {
                            draft.special_value = custom;
                            changed = true;
                        }
                    });
                    muted(
                        ui,
                        format!("Выбрано: {}", special_combo_text(&draft.special_value)),
                    );
                    if !draft.special_value.trim().is_empty() {
                        preview = Some(PreviewContent::Text(draft.special_value.clone()));
                    }
                }
                ActionType::DateTime => {
                    ui.label("Формат даты и времени:");
                    let formats = datetime::FORMATS;
                    egui::ComboBox::from_id_source("datetime_format")
                        .width(340.0)
                        .selected_text(&draft.datetime_format)
                        .show_ui(ui, |ui| {
                            for preset in formats {
                                if ui
                                    .selectable_value(
                                        &mut draft.datetime_format,
                                        preset.format.to_string(),
                                        preset.description,
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        });

                    let mut format = draft.datetime_format.clone();
                    if ui.text_edit_singleline(&mut format).changed() {
                        draft.datetime_format = format;
                        changed = true;
                    }

                    match datetime::format_now(&draft.datetime_format) {
                        Ok(value) => {
                            info_label(ui, format!("Пример: {value}"));
                            preview = Some(PreviewContent::Text(value));
                        }
                        Err(err) => {
                            error_label(ui, format!("Неверный формат: {err}"));
                        }
                    }
                }
                ActionType::Sequence => {
                    ui.label("Действия выполняются по порядку при нажатии клавиши:");
                    let mut remove_index: Option<usize> = None;
                    let mut add_step = false;
                    let total_steps = draft.steps.len();
                    let mut step_action: Option<(usize, StepMove)> = None;
                    let mut step_rects: Vec<egui::Rect> = Vec::with_capacity(total_steps);

                    if draft.steps.is_empty() {
                        empty_state(
                            ui,
                            "Нет шагов",
                            "Добавьте первое действие: текст, спецсимвол, дату, клавишу или паузу.",
                        );
                    }

                    for (index, step) in draft.steps.iter_mut().enumerate() {
                        if index > 0 {
                            ui.add_space(8.0);
                        }
                        let step_rect = ui
                            .push_id(index, |ui| {
                                ui.scope(|ui| {
                                    subcard(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            // Ручка перетаскивания: порядок шагов можно менять мышью.
                                            ui.dnd_drag_source(
                                                egui::Id::new(("step_drag", index)),
                                                index,
                                                |ui| {
                                                    ui.label(egui::RichText::new("≡").size(16.0))
                                                        .on_hover_text("Перетащить шаг")
                                                },
                                            );
                                            egui::ComboBox::from_id_source(format!(
                                                "step_kind_{index}"
                                            ))
                                            .selected_text(step.kind.title())
                                            .show_ui(
                                                ui,
                                                |ui| {
                                                    for kind in StepKind::ALL {
                                                        if ui
                                                            .selectable_value(
                                                                &mut step.kind,
                                                                kind,
                                                                kind.title(),
                                                            )
                                                            .changed()
                                                        {
                                                            changed = true;
                                                        }
                                                    }
                                                },
                                            );

                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui.button("Удалить").clicked() {
                                                        remove_index = Some(index);
                                                    }
                                                    if ui
                                                        .button("Копия")
                                                        .on_hover_text("Дублировать шаг")
                                                        .clicked()
                                                    {
                                                        step_action =
                                                            Some((index, StepMove::Duplicate));
                                                    }
                                                    if ui
                                                        .add_enabled(
                                                            index + 1 < total_steps,
                                                            egui::Button::new("Ниже"),
                                                        )
                                                        .on_hover_text("Переместить шаг ниже")
                                                        .clicked()
                                                    {
                                                        step_action = Some((index, StepMove::Down));
                                                    }
                                                    if ui
                                                        .add_enabled(
                                                            index > 0,
                                                            egui::Button::new("Выше"),
                                                        )
                                                        .on_hover_text("Переместить шаг выше")
                                                        .clicked()
                                                    {
                                                        step_action = Some((index, StepMove::Up));
                                                    }
                                                },
                                            );
                                        });

                                        match step.kind {
                                            StepKind::Text => {
                                                if ui
                                                    .add(
                                                        egui::TextEdit::multiline(&mut step.text)
                                                            .desired_width(f32::INFINITY),
                                                    )
                                                    .changed()
                                                {
                                                    changed = true;
                                                }
                                            }
                                            StepKind::SpecialChar => {
                                                hint(ui, "Символ, например: —");
                                                if ui
                                                    .add(egui::TextEdit::singleline(
                                                        &mut step.special_value,
                                                    ))
                                                    .changed()
                                                {
                                                    changed = true;
                                                }
                                            }
                                            StepKind::DateTime => {
                                                let mut format = step.datetime_format.clone();
                                                hint(ui, "Формат, например: %d.%m.%Y %H:%M");
                                                if ui
                                                    .add(egui::TextEdit::singleline(&mut format))
                                                    .changed()
                                                {
                                                    step.datetime_format = format;
                                                    changed = true;
                                                }
                                                if !step.datetime_format.trim().is_empty() {
                                                    match datetime::format_now(
                                                        &step.datetime_format,
                                                    ) {
                                                        Ok(value) => {
                                                            info_label(
                                                                ui,
                                                                format!("Пример: {value}"),
                                                            );
                                                        }
                                                        Err(err) => {
                                                            error_label(
                                                                ui,
                                                                format!("Неверный формат: {err}"),
                                                            );
                                                        }
                                                    }
                                                }
                                            }
                                            StepKind::Key => {
                                                hint(ui, "Клавиша нажимается без ввода текста.");
                                                draw_key_combo(
                                                    ui,
                                                    &mut step.step_key,
                                                    &mut changed,
                                                    &format!("step_key_{index}"),
                                                );
                                            }
                                            StepKind::Hotkey => {
                                                hint(
                                            ui,
                                            "Сочетание клавиш в составе последовательности.",
                                        );
                                                draw_modifier_checkboxes(
                                                    ui,
                                                    &mut step.step_modifiers,
                                                    &mut changed,
                                                );
                                                draw_key_combo(
                                                    ui,
                                                    &mut step.step_key,
                                                    &mut changed,
                                                    &format!("step_hotkey_key_{index}"),
                                                );
                                                let combo = hotkey_label(
                                                    &step.step_modifiers,
                                                    step.step_key,
                                                );
                                                kbd_combo(ui, &combo_parts(&combo));
                                                self.draw_recorder_button(
                                                    ui,
                                                    RecorderTarget::Draft {
                                                        owner,
                                                        step: Some(index),
                                                    },
                                                );
                                            }
                                            StepKind::Delay => {
                                                let mut ms = step.delay_ms as i64;
                                                if ui
                                                    .add(
                                                        egui::DragValue::new(&mut ms)
                                                            .speed(10)
                                                            .suffix(" мс"),
                                                    )
                                                    .changed()
                                                {
                                                    step.delay_ms =
                                                        ms.clamp(0, MAX_DELAY_MS as i64) as u64;
                                                    changed = true;
                                                }
                                            }
                                        }
                                    });
                                })
                                .response
                                .rect
                            })
                            .inner;
                        step_rects.push(step_rect);
                    }

                    // Брошенный на карточку шаг переносится на её место.
                    if ui.input(|i| i.pointer.any_released()) {
                        if let Some(dragged) = egui::DragAndDrop::take_payload::<usize>(ui.ctx()) {
                            if let Some(pos) = ui.ctx().pointer_interact_pos() {
                                if let Some(target) =
                                    step_rects.iter().position(|rect| rect.contains(pos))
                                {
                                    if target != *dragged {
                                        step_action = Some((*dragged, StepMove::MoveTo(target)));
                                    }
                                }
                            }
                        }
                    }

                    if ui.button("Добавить шаг").clicked() {
                        add_step = true;
                    }
                    if let Some(index) = remove_index {
                        draft.steps.remove(index);
                        changed = true;
                    }
                    if let Some((index, move_action)) = step_action {
                        match move_action {
                            StepMove::Up if index > 0 => draft.steps.swap(index - 1, index),
                            StepMove::Down if index + 1 < draft.steps.len() => {
                                draft.steps.swap(index, index + 1)
                            }
                            StepMove::Duplicate if index < draft.steps.len() => {
                                let copy = draft.steps[index].clone();
                                draft.steps.insert(index + 1, copy);
                            }
                            StepMove::MoveTo(target)
                                if index < draft.steps.len()
                                    && target < draft.steps.len()
                                    && index != target =>
                            {
                                let step = draft.steps.remove(index);
                                draft.steps.insert(target, step);
                            }
                            _ => {}
                        }
                        changed = true;
                    }
                    if add_step {
                        draft.steps.push(StepDraft::new());
                        changed = true;
                    }

                    let parts: Vec<String> =
                        draft.steps.iter().filter_map(StepDraft::preview).collect();
                    if !parts.is_empty() {
                        preview = Some(PreviewContent::Steps(parts));
                    }
                }
                ActionType::Hotkey => {
                    ui.label("Сочетание клавиш вместо нажатия самой клавиши (модификаторы необязательны):");
                    draw_modifier_checkboxes(ui, &mut draft.hotkey_modifiers, &mut changed);
                    draw_key_combo(ui, &mut draft.hotkey_key, &mut changed, "hotkey_key");
                    let combo = hotkey_label(&draft.hotkey_modifiers, draft.hotkey_key);
                    ui.add_space(2.0);
                    kbd_combo(ui, &combo_parts(&combo));
                    ui.add_space(2.0);
                    self.draw_recorder_button(ui, RecorderTarget::Draft { owner, step: None });
                    info_label(ui, format!("Предпросмотр: {combo}"));
                }
                ActionType::Launch => {
                    // Путь вне UTF-8 нельзя сохранить в JSON-конфигурацию:
                    // показываем причину вместо тихого игнорирования.
                    let mut pick_error: Option<&'static str> = None;

                    ui.label("Путь (программа, файл, папка или URL):");
                    ui.horizontal(|ui| {
                        if ui.text_edit_singleline(&mut draft.launch_path).changed() {
                            changed = true;
                        }
                        if ui.button("Выбрать файл…").clicked() {
                            if let Some(file) = rfd::FileDialog::new().pick_file() {
                                match file.to_str() {
                                    Some(path) => {
                                        draft.launch_path = path.to_string();
                                        changed = true;
                                    }
                                    None => pick_error = Some("путь содержит символы вне UTF-8"),
                                }
                            }
                        }
                    });
                    if let Some(reason) = pick_error {
                        error_label(ui, format!("Файл не выбран: {reason}."));
                    }
                    hint(
                        ui,
                        "Например: notepad.exe, C:\\Windows\\notepad.exe или https://example.com",
                    );

                    ui.add_space(4.0);
                    ui.label("Аргументы (необязательно):");
                    if ui.text_edit_singleline(&mut draft.launch_args).changed() {
                        changed = true;
                    }
                    hint(
                        ui,
                        "Строка параметров, например: --new-window https://example.com",
                    );

                    ui.add_space(4.0);
                    ui.label("Рабочий каталог (необязательно):");
                    ui.horizontal(|ui| {
                        if ui
                            .text_edit_singleline(&mut draft.launch_working_dir)
                            .changed()
                        {
                            changed = true;
                        }
                        if ui.button("Выбрать папку…").clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                match dir.to_str() {
                                    Some(path) => {
                                        draft.launch_working_dir = path.to_string();
                                        changed = true;
                                    }
                                    None => pick_error = Some("путь содержит символы вне UTF-8"),
                                }
                            }
                        }
                    });
                    if let Some(reason) = pick_error {
                        error_label(ui, format!("Папка не выбрана: {reason}."));
                    }
                    hint(ui, "Пусто — текущий каталог");

                    if !draft.launch_path.trim().is_empty() {
                        preview = Some(PreviewContent::Text(format!(
                            "Запуск: {}{}",
                            draft.launch_path.trim(),
                            if draft.launch_args.trim().is_empty() {
                                String::new()
                            } else {
                                format!(" {}", draft.launch_args.trim())
                            }
                        )));
                    }
                }
            }
        }

        self.state.special_search = special_search;
        self.state.special_code_input = special_code_input;

        (changed, preview)
    }

    /// Редактор дополнительного сочетания: поле сочетания, живая проверка
    /// и общий редактор действия. Чекбокса «Клавиша включена» здесь нет —
    /// `disabled_keys` действует только на F1–F12.
    fn draw_extra_editor(&mut self, ui: &mut egui::Ui, index: usize) -> Option<PreviewContent> {
        section_header(ui, "Дополнительное сочетание", |ui| {
            if self.state.config.extra_trigger_error(index).is_none() {
                success_label(ui, "● настроено");
            }
        });
        ui.add_space(4.0);

        ui.label("Сочетание клавиш:");
        // Сочетание хранится прямо в конфиге; снимок в историю кладётся до
        // правки, серия склеивается по индексу строки.
        let mut buffer = self
            .state
            .config
            .extra_remappings
            .get(index)
            .map(|extra| extra.keys.clone())
            .unwrap_or_default();
        if ui.add(egui::TextEdit::singleline(&mut buffer)).changed() {
            self.state
                .push_history_coalesced(&format!("extra_keys_{index}"));
            if let Some(extra) = self.state.config.extra_remappings.get_mut(index) {
                extra.keys = buffer;
            }
        }
        ui.add_space(2.0);
        self.draw_recorder_button(ui, RecorderTarget::ExtraKeys(index));
        hint(ui, "Например: Ctrl+Alt+K");

        match self.state.config.extra_trigger_error(index) {
            Some(err) => {
                error_label(ui, format!("Неверное сочетание: {err}"));
            }
            None => {
                if let Some(spec) = self
                    .state
                    .config
                    .extra_remappings
                    .get(index)
                    .and_then(|extra| crate::hotkey::parse_hotkey(&extra.keys).ok())
                {
                    let label = spec.canonical_label();
                    kbd_combo(ui, &combo_parts(&label));
                    if crate::hotkey::is_common_combo(&spec) {
                        warning_label(
                            ui,
                            "Часто используемое сочетание: перехват заблокирует его в подходящих окнах",
                        );
                    }
                }
            }
        }
        hint(
            ui,
            "Нужен Ctrl, Alt или Win; без модификаторов допустимы только Insert, PrintScreen, Pause, CapsLock и медиа-клавиши (VolumeMute, VolumeDown, VolumeUp, MediaNextTrack, MediaPrevTrack, MediaPlayPause, MediaStop). Клавиши F1–F12 настраиваются в основной сетке.",
        );

        let mut draft = self.state.extra_draft_mut(index).clone();
        let (changed, preview) = self.draw_action_editor(ui, &mut draft, DraftOwner::Extra(index));
        self.state.extra_drafts[index] = Some(draft);
        if changed {
            self.state.apply_extra_draft(index);
        }
        preview
    }

    /// Вкладка «Клавиша»: редактор выбранной клавиши или дополнительного
    /// сочетания, обзор — когда ничего не выбрано.
    pub(super) fn draw_key_tab(&mut self, ui: &mut egui::Ui) {
        match self.state.selected {
            None => self.draw_overview(ui),
            Some(Target::Key(key)) => {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let mut preview: Option<PreviewContent> = None;
                    let configured = self.state.config.remappings.contains_key(&key);
                    card(ui, |ui| {
                        section_header(ui, &format!("Клавиша {key}"), |ui| {
                            if configured {
                                success_label(ui, "● настроена");
                            }
                        });
                        ui.add_space(4.0);
                        preview = self.draw_key_editor(ui, key);
                    });
                    if let Some(preview) = preview {
                        ui.add_space(12.0);
                        self.draw_preview_card(ui, &preview);
                    }
                });
            }
            Some(Target::Extra(index)) => {
                if index >= self.state.config.extra_remappings.len() {
                    self.state.selected = None;
                    self.draw_overview(ui);
                    return;
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let mut preview: Option<PreviewContent> = None;
                    card(ui, |ui| {
                        preview = self.draw_extra_editor(ui, index);
                    });
                    if let Some(preview) = preview {
                        ui.add_space(12.0);
                        self.draw_preview_card(ui, &preview);
                    }
                });
            }
        }
    }

    /// Домашний обзор: адаптивные карточки-метрики, сетка кейкапов F1–F12,
    /// легенда цветов, дополнительные сочетания, правила профилей и шпаргалка
    /// горячих клавиш.
    pub(super) fn draw_overview(&mut self, ui: &mut egui::Ui) {
        // Снимок данных: обработчики кликов ниже уже меняют `self`.
        let (
            configured,
            disabled_count,
            hotstring_count,
            target_count,
            excluded_count,
            running,
            autostart,
            first_free,
        ) = {
            let config = &self.state.config;
            (
                config.remappings.len(),
                config.settings.disabled_keys.len(),
                config.hotstrings.len(),
                config.target_processes.len(),
                config.excluded_processes.len(),
                self.interception_running,
                self.state.autostart,
                KeyId::ALL
                    .iter()
                    .find(|key| !config.remappings.contains_key(key))
                    .copied(),
            )
        };
        let extras: Vec<String> = self
            .state
            .config
            .extra_remappings
            .iter()
            .map(|extra| extra.keys.clone())
            .collect();
        let rules: Vec<(String, String)> = self
            .state
            .config
            .settings
            .profile_rules
            .iter()
            .map(|rule| (rule.process.describe(), rule.profile.clone()))
            .collect();
        // Подсказка показывает настроенную горячую клавишу, а не зашитую.
        let toggle_label =
            crate::hotkey::parse_hotkey(self.state.config.settings.toggle_hotkey.trim())
                .map(|spec| spec.label())
                .unwrap_or_else(|_| self.state.config.settings.toggle_hotkey.clone());
        let target = first_free.unwrap_or(KeyId::F1);
        let t = tokens(self.dark);
        let disabled_note = match (disabled_count > 0, autostart) {
            (true, false) => Some(format!("Отключено: {disabled_count}")),
            (false, true) => Some("Автозапуск включён".to_string()),
            (true, true) => Some(format!("Отключено: {disabled_count} · Автозапуск")),
            (false, false) => None,
        };
        let apps_value = if target_count > 0 {
            format!("{target_count} фильтров")
        } else {
            "Глобально".to_string()
        };
        let excluded_note = (excluded_count > 0).then(|| format!("Исключено: {excluded_count}"));
        let (running_value, running_color) = if running {
            ("● Запущен", t.success)
        } else {
            ("● Остановлен", t.text_muted)
        };

        let mut clicked_card: Option<usize> = None;
        let mut selected_key: Option<KeyId> = None;
        let mut open_log = false;
        let mut template_choice: Option<usize> = None;

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Обзор всех клавиш");
            ui.add_space(10.0);

            // Карточки-метрики: 4 колонки на широком окне, 2 или 1 на узком.
            let avail = ui.available_width().max(160.0);
            let gap = 12.0;
            let cols: usize = if avail >= 720.0 {
                4
            } else if avail >= 380.0 {
                2
            } else {
                1
            };
            let card_w = ((avail - gap * (cols - 1) as f32) / cols as f32)
                .floor()
                .max(120.0);
            let card_h = 86.0;
            let mut card_index = 0usize;
            while card_index < 4 {
                if card_index > 0 {
                    ui.add_space(gap);
                }
                let row_start = card_index;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for index in row_start..(row_start + cols).min(4) {
                        let clicked = match index {
                            0 => stat_card(
                                ui,
                                egui::vec2(card_w, card_h),
                                MetricCard {
                                    title: "Клавиши F1–F12",
                                    value: &format!("{configured} из {}", KeyId::ALL.len()),
                                    value_color: t.text,
                                    note: disabled_note.as_deref(),
                                    note_color: t.text_muted,
                                    clickable: true,
                                },
                            )
                            .clicked(),
                            1 => stat_card(
                                ui,
                                egui::vec2(card_w, card_h),
                                MetricCard {
                                    title: "Автозамена",
                                    value: &hotstring_count.to_string(),
                                    value_color: t.text,
                                    note: None,
                                    note_color: t.text_muted,
                                    clickable: true,
                                },
                            )
                            .clicked(),
                            2 => stat_card(
                                ui,
                                egui::vec2(card_w, card_h),
                                MetricCard {
                                    title: "Приложения",
                                    value: &apps_value,
                                    value_color: t.text,
                                    note: excluded_note.as_deref(),
                                    note_color: t.text_muted,
                                    clickable: true,
                                },
                            )
                            .clicked(),
                            _ => {
                                let note = if running {
                                    "Работает в фоне"
                                } else {
                                    "▶ Запустить"
                                };
                                let note_color = if running { t.text_muted } else { t.accent_text };
                                stat_card(
                                    ui,
                                    egui::vec2(card_w, card_h),
                                    MetricCard {
                                        title: "Перехват",
                                        value: running_value,
                                        value_color: running_color,
                                        note: Some(note),
                                        note_color,
                                        clickable: !running,
                                    },
                                )
                                .clicked()
                            }
                        };
                        if clicked {
                            clicked_card = Some(index);
                        }
                    }
                });
                card_index += cols;
            }

            ui.add_space(16.0);
            ui.label(egui::RichText::new("Клавиши F1–F12").font(semibold(14.0)));
            ui.add_space(6.0);

            // Сетка кейкапов: ширина столбцов подстраивается под окно,
            // поэтому клавиши не сбиваются в случайные ряды.
            let key_avail = ui.available_width().max(160.0);
            let key_gap = 8.0;
            let key_cols: usize = if key_avail >= 900.0 {
                4
            } else if key_avail >= 640.0 {
                3
            } else if key_avail >= 360.0 {
                2
            } else {
                1
            };
            let cell_w = ((key_avail - key_gap * (key_cols - 1) as f32) / key_cols as f32).floor();
            for row in KeyId::ALL.chunks(key_cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = key_gap;
                    for key in row {
                        ui.allocate_ui_with_layout(
                            egui::vec2(cell_w, 36.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_width(cell_w);
                                let remapping = self.state.config.remappings.get(key);
                                let enabled =
                                    is_key_enabled(*key, &self.state.config.settings.disabled_keys);
                                if keycap(ui, *key, remapping, false, enabled).clicked() {
                                    selected_key = Some(*key);
                                }
                            },
                        );
                    }
                });
                ui.add_space(6.0);
            }

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, &format!("Настроить {target}")).clicked() {
                    selected_key = Some(target);
                }
                if ui.button("Открыть журнал").clicked() {
                    open_log = true;
                }
            });

            // Быстрые шаблоны для первой свободной клавиши.
            ui.add_space(12.0);
            subcard(ui, |ui| {
                ui.label(egui::RichText::new("Быстрые шаблоны").font(semibold(14.0)));
                ui.add_space(4.0);
                hint(
                    ui,
                    format!("Назначается на свободную клавишу {target}; потом можно изменить."),
                );
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button("Дата (%d.%m.%Y)")
                        .on_hover_text("Вставить текущую дату")
                        .clicked()
                    {
                        template_choice = Some(0);
                    }
                    if ui
                        .button("Блокнот")
                        .on_hover_text("Запустить notepad.exe")
                        .clicked()
                    {
                        template_choice = Some(1);
                    }
                    if ui
                        .button("Текст + Enter")
                        .on_hover_text("Вставить текст и нажать Enter")
                        .clicked()
                    {
                        template_choice = Some(2);
                    }
                });
            });

            // Легенда цветов типов действий.
            ui.add_space(16.0);
            ui.label(egui::RichText::new("Типы действий").font(semibold(14.0)));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let legend = [
                    ("Текст", ACCENT),
                    ("Спецсимвол", SYMBOL_STRIP),
                    ("Дата/время", DATETIME_STRIP),
                    ("Последовательность", SEQUENCE_STRIP),
                    ("Сочетание клавиш", HOTKEY_STRIP),
                    ("Запуск", LAUNCH_STRIP),
                ];
                let muted_color = tokens(ui.visuals().dark_mode).text_secondary;
                for (name, color) in legend {
                    ui.colored_label(color, "■");
                    ui.label(egui::RichText::new(name).size(12.5).color(muted_color));
                    ui.add_space(8.0);
                }
            });

            if !extras.is_empty() {
                ui.add_space(14.0);
                subcard(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(egui::RichText::new("Дополнительные сочетания").font(semibold(14.0)));
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        for keys in &extras {
                            match crate::hotkey::parse_hotkey(keys) {
                                Ok(spec) => kbd_combo(ui, &combo_parts(&spec.canonical_label())),
                                Err(_) => {
                                    let label = if keys.trim().is_empty() {
                                        "Новое сочетание".to_string()
                                    } else {
                                        keys.clone()
                                    };
                                    muted(ui, label);
                                }
                            }
                            ui.add_space(6.0);
                        }
                    });
                });
            }

            if !rules.is_empty() {
                ui.add_space(14.0);
                subcard(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(egui::RichText::new("Правила профилей").font(semibold(14.0)));
                    ui.add_space(4.0);
                    for (process, profile) in &rules {
                        ui.label(format!("{process} — профиль «{profile}»"));
                    }
                });
            }

            // Шпаргалка горячих клавиш.
            ui.add_space(14.0);
            subcard(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(egui::RichText::new("Горячие клавиши").font(semibold(14.0)));
                ui.add_space(4.0);
                let secondary = tokens(ui.visuals().dark_mode).text_secondary;
                // Каждая подсказка — единый блок «клавиши + подпись», чтобы
                // перенос строки не отрывал подпись от сочетания.
                let hint_block = |ui: &mut egui::Ui, parts: &[&str], caption: &str| {
                    ui.horizontal(|ui| {
                        kbd_combo(ui, parts);
                        ui.label(egui::RichText::new(caption).size(12.5).color(secondary));
                    });
                };
                let blocks: Vec<(Vec<&str>, &str)> = vec![
                    (combo_parts(&toggle_label), "перехват вкл/выкл"),
                    (vec!["Ctrl", "S"], "сохранить"),
                    (vec!["Ctrl", "Z"], "отменить"),
                    (vec!["Ctrl", "Shift", "Z"], "повторить"),
                    (vec!["Ctrl", "1…6"], "вкладки"),
                    (vec!["Ctrl", "="], "увеличить масштаб"),
                    (vec!["Ctrl", "-"], "уменьшить масштаб"),
                    (vec!["Ctrl", "0"], "масштаб 100%"),
                ];
                let avail = ui.available_width().max(200.0);
                let cols: usize = if avail >= 900.0 {
                    3
                } else if avail >= 560.0 {
                    2
                } else {
                    1
                };
                let gap = 10.0;
                let col_w = ((avail - gap * (cols - 1) as f32) / cols as f32).floor();
                for row in blocks.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for (parts, caption) in row {
                            ui.allocate_ui_with_layout(
                                egui::vec2(col_w, 24.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.set_min_width(col_w);
                                    hint_block(ui, parts, caption);
                                },
                            );
                        }
                    });
                    ui.add_space(4.0);
                }
            });
            ui.add_space(8.0);
        });

        match clicked_card {
            Some(0) => {
                self.active_tab = Tab::Key;
                self.state.selected = Some(Target::Key(target));
            }
            Some(1) => self.active_tab = Tab::Hotstrings,
            Some(2) => self.active_tab = Tab::Processes,
            Some(3) => {
                let path = self.active_path();
                let profile = self.current_profile.clone();
                self.state.save(&path);
                if self.state.status.as_ref().is_some_and(|(ok, _)| *ok) {
                    if let Err(err) = super::spawn_interception(&path, profile.as_deref()) {
                        self.state
                            .set_status((false, format!("Ошибка запуска: {err:#}")));
                    } else {
                        self.interception_running = true;
                        self.last_runtime_poll = Some(std::time::Instant::now());
                        self.state
                            .set_status((true, "Перехват запущен в фоне".to_string()));
                    }
                }
            }
            _ => {}
        }
        if let Some(choice) = template_choice {
            let remapping = match choice {
                0 => Remapping::DateTime {
                    format: "%d.%m.%Y".to_string(),
                },
                1 => Remapping::Launch {
                    path: "notepad.exe".to_string(),
                    args: None,
                    working_dir: None,
                },
                _ => Remapping::Sequence {
                    steps: vec![
                        Step::Text {
                            value: "Здравствуйте!".to_string(),
                        },
                        Step::Key {
                            key: HotkeyKey::Enter,
                        },
                    ],
                },
            };
            self.state.push_history();
            self.state.config.remappings.insert(target, remapping);
            let slot = super::AppState::draft_slot(target);
            self.state.drafts[slot] = None;
            self.active_tab = Tab::Key;
            self.state.selected = Some(Target::Key(target));
            self.state
                .set_status((true, format!("Шаблон назначен на {target}")));
        }
        if let Some(key) = selected_key {
            self.active_tab = Tab::Key;
            self.state.selected = Some(Target::Key(key));
        }
        if open_log {
            self.active_tab = Tab::Log;
        }
    }

    /// Карточка «Предпросмотр» внизу вкладки «Клавиша».
    fn draw_preview_card(&mut self, ui: &mut egui::Ui, preview: &PreviewContent) {
        let settings = self.state.config.settings.clone();
        let dark = self.dark;
        card(ui, |ui| {
            match preview {
                PreviewContent::Text(text) => {
                    // Раскрываем подстановки так же, как при реальной вставке.
                    let expanded = crate::placeholders::expand(text, &settings);
                    section_header(ui, "Предпросмотр", |ui| {
                        if ui.button("Копировать").clicked() {
                            ui.ctx().copy_text(expanded.clone());
                        }
                    });
                    ui.add_space(4.0);
                    let truncated: String = expanded.chars().take(200).collect();
                    ui.label(egui::RichText::new(&truncated).monospace());
                    if expanded.chars().count() > 200 {
                        hint(ui, "…");
                    }
                    hint(
                        ui,
                        format!(
                            "Символов: {}, строк: {}",
                            expanded.chars().count(),
                            expanded.lines().count()
                        ),
                    );
                }
                PreviewContent::Steps(parts) => {
                    let joined = parts.join(" → ");
                    section_header(ui, "Предпросмотр", |ui| {
                        if ui.button("Копировать").clicked() {
                            ui.ctx().copy_text(joined.clone());
                        }
                    });
                    ui.add_space(4.0);
                    let accent = tokens(dark).accent_text;
                    ui.horizontal_wrapped(|ui| {
                        for (index, part) in parts.iter().enumerate() {
                            if index > 0 {
                                ui.label(egui::RichText::new("»").color(tokens(dark).text_muted));
                            }
                            chip(ui, part, accent);
                        }
                    });
                }
            }
        });
    }

    /// Переходит к вкладке и элементу, к которому относится проблема.
    fn focus_issue(&mut self, path: &str) {
        if let Some(rest) = path.strip_prefix("extra_remappings[") {
            if let Some(index) = rest
                .split(']')
                .next()
                .and_then(|value| value.parse::<usize>().ok())
            {
                self.active_tab = Tab::Key;
                self.state.selected = Some(Target::Extra(index));
                return;
            }
        }
        if path.starts_with("hotstrings[") {
            self.active_tab = Tab::Hotstrings;
            return;
        }
        if path.starts_with("target_processes[") || path.starts_with("excluded_processes[") {
            self.active_tab = Tab::Processes;
            return;
        }
        if path.starts_with("profile_rules[") || path.starts_with("settings.") {
            self.active_tab = Tab::Settings;
            return;
        }
        if let Some(key) = KeyId::ALL.iter().find(|key| {
            path.split('.')
                .next()
                .map(|head| key.to_string().eq_ignore_ascii_case(head))
                .unwrap_or(false)
        }) {
            self.active_tab = Tab::Key;
            self.state.selected = Some(Target::Key(*key));
            return;
        }
        self.active_tab = Tab::Settings;
    }

    /// Вкладка «Проверка»: dry run назначений клавиш и автозамены.
    pub(super) fn draw_check_tab(&mut self, ui: &mut egui::Ui) {
        // Проверка активного окна: какой фильтр/профиль/назначения сработают.
        card(ui, |ui| {
            section_header(ui, "Что сработает сейчас", |_| {});
            hint(
                ui,
                "Смотрим активное окно и разбираем, какой фильтр процесса и правило профиля совпадут, какие назначения настроены.",
            );
            ui.add_space(4.0);
            if ui.button("Проверить активное окно").clicked() {
                match crate::process_info::default_provider().foreground() {
                    Ok(info) => {
                        self.check_window_result = Some(crate::hook::describe_foreground_match(
                            &self.state.config,
                            &info,
                        ));
                    }
                    Err(err) => {
                        self.state.set_status((
                            false,
                            format!("Не удалось получить активное окно: {err:#}"),
                        ));
                    }
                }
            }
            if let Some(report) = &self.check_window_result {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(egui::RichText::new(report).monospace().size(12.0))
                        .wrap(true)
                        .selectable(true),
                );
            }
        });
        ui.add_space(12.0);

        // Все проблемы конфигурации сразу, с переходом к нужному полю.
        card(ui, |ui| {
            let issues = self.state.config.validate_all();
            section_header(ui, "Проблемы конфигурации", |ui| {
                muted(ui, format!("Найдено: {}", issues.len()));
            });
            if issues.is_empty() {
                success_label(ui, "Проблем не найдено");
                return;
            }
            let mut go_to: Option<String> = None;
            for issue in &issues {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button("Перейти")
                        .on_hover_text("Открыть вкладку с проблемным полем")
                        .clicked()
                    {
                        go_to = Some(issue.path.clone());
                    }
                    ui.label(issue.full_text());
                });
            }
            if let Some(path) = go_to {
                self.focus_issue(&path);
            }
        });
        ui.add_space(12.0);

        card(ui, |ui| {
            section_header(ui, "Проверка назначения клавиши", |_| {});
            hint(
                ui,
                "Кнопка прогоняет назначение через рендеринг ввода и дописывает результат в поле ниже — без переключения в другое приложение.",
            );
            ui.add_space(6.0);

            let mut pressed: Option<KeyId> = None;
            ui.horizontal_wrapped(|ui| {
                let mut any = false;
                for key in KeyId::ALL {
                    if self.state.config.remappings.contains_key(&key) {
                        any = true;
                        if ui.button(format!("Проверить {key}")).clicked() {
                            pressed = Some(key);
                        }
                    }
                }
                if !any {
                    muted(ui, "Клавиши ещё не настроены");
                }
            });

            if let Some(key) = pressed {
                self.append_check_result(key);
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Поле-приёмник:");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Очистить").clicked() {
                        self.check_receiver.clear();
                    }
                });
            });
            let mut receiver = std::mem::take(&mut self.check_receiver);
            hint(ui, "Здесь появятся результаты прогонов назначений");
            ui.add(egui::TextEdit::multiline(&mut receiver).desired_rows(4));
            self.check_receiver = receiver;
        });

        #[cfg(windows)]
        {
            let mut hotstring_input = std::mem::take(&mut self.check_hotstring_input);
            card(ui, |ui| {
                section_header(ui, "Проверка автозамены", |_| {});
                hint(
                    ui,
                    "Введите текст — движок прогонит его посимвольно, как при наборе, и покажет, сработал ли триггер.",
                );
                ui.add_space(4.0);
                hint(ui, "Например: ;договор");
                ui.add(egui::TextEdit::multiline(&mut hotstring_input).desired_rows(2));
                ui.add_space(4.0);
                if hotstring_input.trim().is_empty() {
                    muted(ui, "Введите текст для проверки автозамены");
                } else {
                    let hotstrings = self.state.config.hotstrings.clone();
                    let mut engine = crate::hotstring::HotstringEngine::new();
                    let mut outcome: Option<usize> = None;
                    let mut delimiter = ' ';
                    for ch in hotstring_input.chars() {
                        if let crate::hotstring::HotstringDecision::Expand(found) =
                            engine.on_char(ch, &hotstrings)
                        {
                            delimiter = found.delimiter;
                            outcome = Some(found.index);
                            break;
                        }
                    }
                    match outcome.and_then(|index| hotstrings.get(index)) {
                        Some(hotstring) => success_label(
                            ui,
                            format!(
                                "Триггер «{}» сработал на разделителе «{delimiter}»: вставить «{}»",
                                hotstring.trigger,
                                hotstring.value.chars().take(60).collect::<String>()
                            ),
                        ),
                        None => muted(ui, "Автозамена не сработала"),
                    };
                }
            });
            self.check_hotstring_input = hotstring_input;
        }
    }

    /// Прогоняет назначение клавиши через рендеринг и дописывает результат
    /// в поле-приёмник вкладки «Проверка». Ошибки — в тост статуса.
    fn append_check_result(&mut self, key: KeyId) {
        let Some(remapping) = self.state.config.remappings.get(&key).cloned() else {
            return;
        };
        let settings = self.state.config.settings.clone();
        match crate::hook::render_actions(&remapping, &settings) {
            Ok(actions) => {
                if !self.check_receiver.is_empty() {
                    self.check_receiver.push('\n');
                }
                self.check_receiver
                    .push_str(&format_check_actions(&actions));
            }
            Err(err) => {
                self.state
                    .set_status((false, format!("Не удалось проверить {key}: {err:#}")));
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn egui_keys_map_to_hotkey_keys() {
        assert_eq!(hotkey_key_from_egui(egui::Key::F12), Some(HotkeyKey::F12));
        assert_eq!(hotkey_key_from_egui(egui::Key::K), Some(HotkeyKey::K));
        assert_eq!(
            hotkey_key_from_egui(egui::Key::Num7),
            Some(HotkeyKey::Digit7)
        );
        assert_eq!(
            hotkey_key_from_egui(egui::Key::ArrowUp),
            Some(HotkeyKey::Up)
        );
        assert_eq!(
            hotkey_key_from_egui(egui::Key::PageDown),
            Some(HotkeyKey::PageDown)
        );
        assert_eq!(
            hotkey_key_from_egui(egui::Key::Enter),
            Some(HotkeyKey::Enter)
        );
        assert_eq!(
            hotkey_key_from_egui(egui::Key::Space),
            Some(HotkeyKey::Space)
        );
        assert_eq!(
            hotkey_key_from_egui(egui::Key::Delete),
            Some(HotkeyKey::Delete)
        );
        // Пунктуация и неподдерживаемые клавиши не входят в сочетания.
        assert_eq!(hotkey_key_from_egui(egui::Key::Comma), None);
        assert_eq!(hotkey_key_from_egui(egui::Key::Minus), None);
        assert_eq!(hotkey_key_from_egui(egui::Key::Copy), None);
    }

    #[test]
    fn function_keys_map_in_order() {
        let egui_keys = [
            egui::Key::F1,
            egui::Key::F2,
            egui::Key::F3,
            egui::Key::F4,
            egui::Key::F5,
            egui::Key::F6,
            egui::Key::F7,
            egui::Key::F8,
            egui::Key::F9,
            egui::Key::F10,
            egui::Key::F11,
            egui::Key::F12,
        ];
        let hotkey_keys = [
            HotkeyKey::F1,
            HotkeyKey::F2,
            HotkeyKey::F3,
            HotkeyKey::F4,
            HotkeyKey::F5,
            HotkeyKey::F6,
            HotkeyKey::F7,
            HotkeyKey::F8,
            HotkeyKey::F9,
            HotkeyKey::F10,
            HotkeyKey::F11,
            HotkeyKey::F12,
        ];
        for (egui_key, hotkey_key) in egui_keys.iter().zip(hotkey_keys) {
            assert_eq!(hotkey_key_from_egui(*egui_key), Some(hotkey_key));
        }
    }

    #[test]
    fn letters_and_digits_map_to_hotkey_keys() {
        let letters_egui = [
            egui::Key::A,
            egui::Key::B,
            egui::Key::C,
            egui::Key::D,
            egui::Key::E,
            egui::Key::F,
            egui::Key::G,
            egui::Key::H,
            egui::Key::I,
            egui::Key::J,
            egui::Key::K,
            egui::Key::L,
            egui::Key::M,
            egui::Key::N,
            egui::Key::O,
            egui::Key::P,
            egui::Key::Q,
            egui::Key::R,
            egui::Key::S,
            egui::Key::T,
            egui::Key::U,
            egui::Key::V,
            egui::Key::W,
            egui::Key::X,
            egui::Key::Y,
            egui::Key::Z,
        ];
        let letters_hotkey = [
            HotkeyKey::A,
            HotkeyKey::B,
            HotkeyKey::C,
            HotkeyKey::D,
            HotkeyKey::E,
            HotkeyKey::F,
            HotkeyKey::G,
            HotkeyKey::H,
            HotkeyKey::I,
            HotkeyKey::J,
            HotkeyKey::K,
            HotkeyKey::L,
            HotkeyKey::M,
            HotkeyKey::N,
            HotkeyKey::O,
            HotkeyKey::P,
            HotkeyKey::Q,
            HotkeyKey::R,
            HotkeyKey::S,
            HotkeyKey::T,
            HotkeyKey::U,
            HotkeyKey::V,
            HotkeyKey::W,
            HotkeyKey::X,
            HotkeyKey::Y,
            HotkeyKey::Z,
        ];
        for (egui_key, hotkey_key) in letters_egui.iter().zip(letters_hotkey) {
            assert_eq!(hotkey_key_from_egui(*egui_key), Some(hotkey_key));
        }
        let digits_egui = [
            egui::Key::Num0,
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
            egui::Key::Num7,
            egui::Key::Num8,
            egui::Key::Num9,
        ];
        let digits_hotkey = [
            HotkeyKey::Digit0,
            HotkeyKey::Digit1,
            HotkeyKey::Digit2,
            HotkeyKey::Digit3,
            HotkeyKey::Digit4,
            HotkeyKey::Digit5,
            HotkeyKey::Digit6,
            HotkeyKey::Digit7,
            HotkeyKey::Digit8,
            HotkeyKey::Digit9,
        ];
        for (egui_key, hotkey_key) in digits_egui.iter().zip(digits_hotkey) {
            assert_eq!(hotkey_key_from_egui(*egui_key), Some(hotkey_key));
        }
    }

    #[test]
    fn modifiers_map_in_canonical_order() {
        let all = egui::Modifiers {
            alt: true,
            ctrl: true,
            shift: true,
            mac_cmd: true,
            command: true,
        };
        assert_eq!(
            hotkey_modifiers_from_egui(all),
            vec![
                Modifier::Ctrl,
                Modifier::Shift,
                Modifier::Alt,
                Modifier::Win
            ]
        );
        let none = egui::Modifiers::default();
        assert!(hotkey_modifiers_from_egui(none).is_empty());
    }

    #[test]
    fn combo_parts_splits_label() {
        assert_eq!(combo_parts("Ctrl+Shift+F12"), vec!["Ctrl", "Shift", "F12"]);
        assert_eq!(combo_parts(" Tab "), vec!["Tab"]);
        assert!(combo_parts("").is_empty());
    }
}

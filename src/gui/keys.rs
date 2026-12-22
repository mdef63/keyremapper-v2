//! Вкладка «Клавиша»: редактор назначений, обзор и карточка предпросмотра.

use eframe::egui;

use crate::config::{
    hotkey_label, is_key_enabled, HotkeyKey, KeyId, MAX_DELAY_MS, Modifier, Remapping, Step,
};
use crate::input::Action;
use crate::ui_style::{
    card, chip, error_label, hint, info_label, keycap, muted, primary_button, section_header,
    success_label, tokens, warning_label,
};
use crate::{datetime, special_chars};
use super::{Tab, Target};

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
            StepKind::Text if self.is_filled() => Some(Step::Text { value: self.text.clone() }),
            StepKind::SpecialChar if self.is_filled() => {
                Some(Step::SpecialChar { value: self.special_value.clone() })
            }
            StepKind::DateTime if self.is_filled() => {
                Some(Step::DateTime { format: self.datetime_format.clone() })
            }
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
                .add_enabled(available, egui::Checkbox::new(&mut checked, modifier.title()))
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
fn draw_key_combo(
    ui: &mut egui::Ui,
    key: &mut HotkeyKey,
    changed: &mut bool,
    combo_id: &str,
) {
    ui.horizontal(|ui| {
        ui.label("Клавиша:");
        egui::ComboBox::from_id_source(combo_id)
            .selected_text(key.title())
            .show_ui(ui, |ui| {
                for candidate in HotkeyKey::ALL {
                    if ui.selectable_value(key, candidate, candidate.title()).changed() {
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

impl super::GuiApp {
    fn draw_key_editor(&mut self, ui: &mut egui::Ui, key: KeyId) -> Option<PreviewContent> {
        // Чекбокс «Клавиша включена» рисуется до захвата черновика: снятие
        // не удаляет назначение, а лишь добавляет клавишу в `disabled_keys`.
        let mut key_enabled = is_key_enabled(key, &self.state.config.settings.disabled_keys);
        let enabled_toggled = ui.checkbox(&mut key_enabled, "Клавиша включена").changed();
        let enabled_value = key_enabled;
        if !enabled_value {
            muted(ui, "Клавиша отключена: нажатия проходят как обычно, назначение сохранено");
        }
        ui.add_space(4.0);

        // Черновик клонируется из состояния: общий редактор получает его
        // отдельным параметром и не конфликтует с заимствованием self.state.
        let mut draft = self.state.draft_mut(key).clone();
        let (changed, preview) = self.draw_action_editor(ui, &mut draft);
        let slot = super::AppState::draft_slot(key);
        self.state.drafts[slot] = Some(draft);

        if enabled_toggled {
            self.state.push_history();
            if enabled_value {
                self.state.config.settings.disabled_keys.retain(|item| *item != key);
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
                                .selectable_value(&mut draft.action_type, action_type, action_type.title())
                                .changed()
                            {
                                changed = true;
                                if action_type == ActionType::DateTime && draft.datetime_format.trim().is_empty() {
                                    draft.datetime_format = KeyDraft::default_datetime_format().to_string();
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
                    if ui.text_edit_multiline(&mut draft.text).changed() {
                        changed = true;
                    }
                    let lines = draft.text.lines().count();
                    let chars = draft.text.chars().count();
                    hint(ui, if lines <= 1 {
                        format!("Символов: {chars}")
                    } else {
                        format!("Строк: {lines}, символов: {chars}")
                    });
                    hint(
                        ui,
                        "Можно использовать подстановки: %DATE%, %TIME%, %CLIPBOARD%, %SELECTION% (выделенный текст), формат на месте: %DATE:%d.%m.%Y%.",
                    );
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
                        muted(ui, "Ничего не найдено");
                    } else {
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            for index in matched {
                                let item = &special_chars::CATALOG[index];
                                let button =
                                    egui::Button::new(egui::RichText::new(item.value).size(20.0))
                                        .min_size(egui::vec2(44.0, 36.0));
                                let response = ui.add(button)
                                    .on_hover_text(format!("{} · {}", item.name, item.code));
                                if response.clicked() {
                                    draft.special_value = item.value.to_string();
                                    draft.special_index = index;
                                    changed = true;
                                }
                            }
                        });
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("Ввести по коду (например, 0x20BD, 8364 или сам символ):");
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
                                success_label(
                                    ui,
                                    format!("Будет вставлен символ: {character}"),
                                );
                            }
                            Err(err) => {
                                error_label(
                                    ui,
                                    format!("Неверный код: {err}"),
                                );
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
                                    .selectable_value(&mut draft.datetime_format, preset.format.to_string(), preset.description)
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

                    for (index, step) in draft.steps.iter_mut().enumerate() {
                        ui.push_id(index, |ui| {
                            ui.group(|ui| {
                                ui.horizontal(|ui| {
                                    egui::ComboBox::from_id_source(format!("step_kind_{index}"))
                                        .selected_text(step.kind.title())
                                        .show_ui(ui, |ui| {
                                            for kind in StepKind::ALL {
                                                if ui
                                                    .selectable_value(&mut step.kind, kind, kind.title())
                                                    .changed()
                                                {
                                                    changed = true;
                                                }
                                            }
                                        });

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.button("Удалить").clicked() {
                                                remove_index = Some(index);
                                            }
                                            if ui
                                                .button("⧉")
                                                .on_hover_text("Дублировать шаг")
                                                .clicked()
                                            {
                                                step_action = Some((index, StepMove::Duplicate));
                                            }
                                            if ui
                                                .add_enabled(index + 1 < total_steps, egui::Button::new("↓"))
                                                .clicked()
                                            {
                                                step_action = Some((index, StepMove::Down));
                                            }
                                            if ui.add_enabled(index > 0, egui::Button::new("↑")).clicked() {
                                                step_action = Some((index, StepMove::Up));
                                            }
                                        },
                                    );
                                });

                                match step.kind {
                                    StepKind::Text => {
                                        if ui.text_edit_multiline(&mut step.text).changed() {
                                            changed = true;
                                        }
                                    }
                                    StepKind::SpecialChar => {
                                        hint(ui, "Символ, например: —");
                                        if ui
                                            .add(egui::TextEdit::singleline(&mut step.special_value))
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
                                            match datetime::format_now(&step.datetime_format) {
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
                                        hint(
                                            ui,
                                            "Клавиша нажимается без ввода текста.",
                                        );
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
                                    }
                                    StepKind::Delay => {
                                        let mut ms = step.delay_ms as i64;
                                        if ui
                                            .add(egui::DragValue::new(&mut ms).speed(10).suffix(" мс"))
                                            .changed()
                                        {
                                            step.delay_ms = ms.clamp(0, MAX_DELAY_MS as i64) as u64;
                                            changed = true;
                                        }
                                    }
                                }
                            });
                        });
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
                            _ => {}
                        }
                        changed = true;
                    }
                    if add_step {
                        draft.steps.push(StepDraft::new());
                        changed = true;
                    }

                    let parts: Vec<String> = draft.steps.iter().filter_map(StepDraft::preview).collect();
                    if !parts.is_empty() {
                        preview = Some(PreviewContent::Steps(parts));
                    }
                }
                ActionType::Hotkey => {
                    ui.label("Сочетание клавиш вместо нажатия самой клавиши (модификаторы необязательны):");
                    draw_modifier_checkboxes(ui, &mut draft.hotkey_modifiers, &mut changed);
                    draw_key_combo(ui, &mut draft.hotkey_key, &mut changed, "hotkey_key");
                    info_label(
                        ui,
                        format!("Предпросмотр: {}", hotkey_label(&draft.hotkey_modifiers, draft.hotkey_key)),
                    );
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
                    hint(ui, "Строка параметров, например: --new-window https://example.com");

                    ui.add_space(4.0);
                    ui.label("Рабочий каталог (необязательно):");
                    ui.horizontal(|ui| {
                        if ui.text_edit_singleline(&mut draft.launch_working_dir).changed() {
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
                    muted(ui, format!("Срабатывает: {}", spec.canonical_label()));
                    if crate::hotkey::is_common_combo(&spec) {
                        warning_label(
                            ui,
                            "⚠ Часто используемое сочетание: перехват заблокирует его в подходящих окнах",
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
        let (changed, preview) = self.draw_action_editor(ui, &mut draft);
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

    /// Домашний обзор: метрики, сетка кейкапов и следующий шаг.
    pub(super) fn draw_overview(&mut self, ui: &mut egui::Ui) {
        ui.heading("Обзор");
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "Клавиш настроено: {} из {}",
                self.state.config.remappings.len(),
                KeyId::ALL.len()
            ));
            ui.separator();
            ui.label(format!("Автозамен: {}", self.state.config.hotstrings.len()));
            ui.separator();
            ui.label(format!(
                "Целевых процессов: {}",
                self.state.config.target_processes.len()
            ));
            ui.separator();
            ui.label(if self.state.autostart {
                "Автозапуск: включён"
            } else {
                "Автозапуск: выключен"
            });
            ui.separator();
            if crate::single_instance::is_running() {
                success_label(ui, "Перехват: запущен");
            } else {
                ui.label("Перехват: остановлен");
            }
        });
        ui.add_space(10.0);

        ui.horizontal_wrapped(|ui| {
            for key in KeyId::ALL {
                let remapping = self.state.config.remappings.get(&key);
                if keycap(ui, key, remapping, false).clicked() {
                    self.state.selected = Some(Target::Key(key));
                }
            }
        });

        let first_free = KeyId::ALL
            .iter()
            .find(|key| !self.state.config.remappings.contains_key(key))
            .copied();
        let target = first_free.unwrap_or(KeyId::F1);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if primary_button(ui, &format!("Настроить {target}")).clicked() {
                self.state.selected = Some(Target::Key(target));
            }
            if ui.button("Открыть журнал").clicked() {
                self.active_tab = Tab::Log;
            }
        });
        ui.add_space(12.0);
        // Подсказка показывает настроенную горячую клавишу, а не зашитую.
        let toggle_label =
            crate::hotkey::parse_hotkey(self.state.config.settings.toggle_hotkey.trim())
                .map(|spec| spec.label())
                .unwrap_or_else(|_| self.state.config.settings.toggle_hotkey.clone());
        hint(
            ui,
            format!(
                "{toggle_label} — включить/выключить перехват во время работы программы.\nCtrl+S — сохранить конфигурацию. Ctrl+Z / Ctrl+Shift+Z — отмена и повтор.\nCtrl+= / Ctrl+- / Ctrl+0 — масштаб интерфейса (80–160%)."
            ),
        );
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
                    hint(ui, format!(
                        "Символов: {}, строк: {}",
                        expanded.chars().count(),
                        expanded.lines().count()
                    ));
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
                                ui.label(egui::RichText::new("→").color(tokens(dark).text_muted));
                            }
                            chip(ui, part, accent);
                        }
                    });
                }
            }
        });
    }

    /// Вкладка «Проверка»: dry run назначений клавиш и автозамены.
    pub(super) fn draw_check_tab(&mut self, ui: &mut egui::Ui) {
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
                        if ui.button(format!("{key} →")).clicked() {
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
            ui.add(
                egui::TextEdit::multiline(&mut receiver)
                    .desired_rows(4),
            );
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
                ui.add(
                    egui::TextEdit::multiline(&mut hotstring_input)
                        .desired_rows(2),
                );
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
                                "✔ Триггер «{}» сработал на разделителе «{delimiter}»: вставить «{}»",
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
                self.check_receiver.push_str(&format_check_actions(&actions));
            }
            Err(err) => {
                self.state
                    .set_status((false, format!("Не удалось проверить {key}: {err:#}")));
            }
        }
    }
}
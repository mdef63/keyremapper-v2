//! Вкладка «Автозамена»: редактирование строк hotstring с живой проверкой.

use eframe::egui;

use super::PendingDelete;
use crate::config::Hotstring;
use crate::ui_style::{empty_state, error_label, hint, muted, subcard, token_chip, warning_label};

impl super::GuiApp {
    pub(super) fn draw_hotstrings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Автозамена при наборе");
        hint(
            ui,
            "Напечатали триггер и разделитель (пробел, знак препинания, Enter) — триггер заменяется текстом.",
        );
        ui.add_space(6.0);

        let mut hotstring_search = std::mem::take(&mut self.state.hotstring_search);
        let mut remove_index: Option<usize> = None;
        let mut edits: Vec<(usize, String, String)> = Vec::new();

        // Снимок настроек до цикла: внутри итерации конфиг уже занят заимствованием.
        let settings = self.state.config.settings.clone();
        let query = hotstring_search.trim().to_lowercase();
        let total = self.state.config.hotstrings.len();
        let matched: Vec<usize> = self
            .state
            .config
            .hotstrings
            .iter()
            .enumerate()
            .filter(|(_, hotstring)| {
                query.is_empty()
                    || hotstring.trigger.to_lowercase().contains(&query)
                    || hotstring.value.to_lowercase().contains(&query)
            })
            .map(|(index, _)| index)
            .collect();
        // Триггеры в нижнем регистре — для подсветки дубликатов.
        let triggers_lower: Vec<String> = self
            .state
            .config
            .hotstrings
            .iter()
            .map(|hotstring| hotstring.trigger.trim().to_lowercase())
            .collect();

        ui.horizontal_wrapped(|ui| {
            ui.label("Поиск (триггер или значение):");
            ui.add(egui::TextEdit::singleline(&mut hotstring_search).desired_width(160.0));
            muted(ui, format!("Найдено: {} из {}", matched.len(), total));
        });
        ui.add_space(4.0);

        if total == 0 {
            empty_state(
                ui,
                "Нет строк автозамены",
                "Пример: ;договор — Здравствуйте! Мы получили ваш договор. Добавьте первую строку кнопкой ниже.",
            );
        } else if matched.is_empty() {
            empty_state(
                ui,
                "Ничего не найдено",
                "Измените запрос поиска или добавьте новую строку автозамены.",
            );
        }

        let mut first_shown = true;
        for (index, hotstring) in self.state.config.hotstrings.iter().enumerate() {
            if !matched.contains(&index) {
                continue;
            }
            if !first_shown {
                ui.add_space(8.0);
            }
            first_shown = false;
            let mut trigger = hotstring.trigger.clone();
            let mut value = hotstring.value.clone();
            let trigger_key = trigger.trim().to_lowercase();
            let duplicate = !trigger_key.is_empty()
                && triggers_lower
                    .iter()
                    .filter(|item| *item == &trigger_key)
                    .count()
                    > 1;

            ui.push_id(index, |ui| {
                subcard(ui, |ui| {
                    // Живая проверка: предупреждения не блокируют редактирование,
                    // но помогают заметить проблему до сохранения.
                    if trigger.trim().is_empty() && !value.trim().is_empty() {
                        warning_label(ui, "Триггер пуст — заполните его или удалите строку");
                    }
                    if !trigger.trim().is_empty() && trigger.chars().any(char::is_whitespace) {
                        error_label(ui, "Триггер не должен содержать пробелы");
                    }
                    if !trigger.trim().is_empty() && value.trim().is_empty() {
                        warning_label(ui, "Значение пустое");
                    }
                    if duplicate {
                        error_label(ui, "Повторяющийся триггер (регистр не учитывается)");
                    }

                    ui.horizontal(|ui| {
                        let trigger_view = if trigger.trim().is_empty() {
                            "новый триггер".to_string()
                        } else {
                            trigger.clone()
                        };
                        ui.label(format!("{}. {trigger_view}", index + 1));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Удалить").clicked() {
                                remove_index = Some(index);
                            }
                        });
                    });

                    hint(ui, "Триггер, например: ;договор");
                    if ui
                        .add(egui::TextEdit::singleline(&mut trigger).desired_width(f32::INFINITY))
                        .changed()
                    {
                        edits.push((index, trigger.clone(), value.clone()));
                    }

                    hint(ui, "Текст, который вставится:");
                    if ui
                        .add(egui::TextEdit::multiline(&mut value).desired_width(f32::INFINITY))
                        .changed()
                    {
                        edits.push((index, trigger.clone(), value.clone()));
                    }

                    // Быстрая вставка из буфера и чипы подстановок.
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button("Вставить из буфера")
                            .on_hover_text("Добавить текст из буфера обмена в конец (Ctrl+V)")
                            .clicked()
                        {
                            if let Some(text) = super::clipboard_text() {
                                value.push_str(&text);
                                edits.push((index, trigger.clone(), value.clone()));
                            }
                        }
                        for token in ["%DATE%", "%TIME%", "%CLIPBOARD%", "%SELECTION%"] {
                            if token_chip(ui, token).clicked() {
                                value.push_str(token);
                                edits.push((index, trigger.clone(), value.clone()));
                            }
                        }
                    });

                    // Маленький предпросмотр значения с подстановками.
                    if !value.trim().is_empty() {
                        let expanded = crate::placeholders::expand(&value, &settings);
                        let truncated: String = expanded.chars().take(100).collect();
                        hint(ui, format!("Предпросмотр: {truncated}"));
                    }
                });
            });
        }

        // Правки в одном кадре обычно относятся к одной строке: снимок в
        // историю один, серия склеивается по индексу строки.
        if let Some((index, _, _)) = edits.first() {
            self.state
                .push_history_coalesced(&format!("hotstring:{index}"));
        }

        for (index, trigger, value) in edits {
            let Some(hotstring) = self.state.config.hotstrings.get_mut(index) else {
                continue;
            };
            hotstring.trigger = trigger;
            hotstring.value = value;
        }

        if let Some(index) = remove_index {
            self.state.pending_delete = Some(PendingDelete::Hotstring(index));
        }

        ui.add_space(6.0);
        if ui.button("Добавить строку автозамены").clicked() {
            self.state.push_history();
            self.state.config.hotstrings.push(Hotstring {
                trigger: String::new(),
                value: String::new(),
            });
        }

        ui.add_space(4.0);
        hint(
            ui,
            "Триггер — без пробелов, регистр не учитывается. Начинайте со спецсимвола (;договор), чтобы замены не срабатывали внутри обычных слов. Разделитель повторится после вставленного текста.",
        );

        self.state.hotstring_search = hotstring_search;
    }
}

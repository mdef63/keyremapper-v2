//! Вкладка «Параметры»: оформление, система, ввод и форматы.

use eframe::egui;

use crate::config::{
    ProfileRule, TargetProcess, MAX_PRE_INSERT_DELAY_MS, Settings, Theme,
};
use crate::hotkey::parse_hotkey;
use crate::ui_style::{
    apply_theme, card, error_label, hint, kbd_combo, section_header, subcard,
};
use super::keys::{combo_parts, RecorderTarget};

impl super::GuiApp {
    /// Вкладка «Параметры»: оформление, система, ввод и форматы.
    pub(super) fn draw_settings_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // Состояние до любых правок на вкладке: смена темы не должна
        // молча сохранять чужие несохранённые изменения.
        let was_dirty = self.state.is_dirty();
        card(ui, |ui| {
            section_header(ui, "Оформление", |_| {});
            ui.add_space(4.0);
            let mut theme_changed = false;
            egui::ComboBox::from_id_source("theme")
                .width(260.0)
                .selected_text(self.state.config.settings.theme.title())
                .show_ui(ui, |ui| {
                    for theme in Theme::ALL {
                        if ui
                            .selectable_value(
                                &mut self.state.config.settings.theme,
                                theme,
                                theme.title(),
                            )
                            .changed()
                        {
                            theme_changed = true;
                        }
                    }
                });
            if theme_changed {
                // Тема — настройка программы, а не черновик клавиши:
                // применяем сразу к интерфейсу.
                let theme = self.state.config.settings.theme;
                self.dark = crate::theme::resolve(theme) == Some(true);
                apply_theme(ctx, self.dark);
                if was_dirty {
                    // Файл не пишем: вместе с темой ушли бы все остальные
                    // несохранённые правки, о которых пользователь не просил.
                    self.state.set_status((
                        true,
                        format!(
                            "Тема «{}» применена. Сохраните конфигурацию (Ctrl+S), \
                             чтобы она не потерялась после перезапуска",
                            theme.title()
                        ),
                    ));
                } else {
                    let path = self.active_path();
                    self.state.save(&path);
                    // При ошибке сообщение остаётся от save — не перетираем.
                    if self.state.status.as_ref().is_some_and(|(ok, _)| *ok) {
                        self.state.set_status((
                            true,
                            format!("Тема «{}» применена и сохранена", theme.title()),
                        ));
                    }
                }
            }
            hint(
                ui,
                "Тема применяется сразу; сохраняется автоматически, только если нет других несохранённых правок",
            );
        });
        ui.add_space(12.0);

        card(ui, |ui| {
            section_header(ui, "Система", |_| {});
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Уровень журнала:");
                egui::ComboBox::from_id_source("log_level")
                    .width(260.0)
                    .selected_text(self.state.config.settings.log_level.clone())
                    .show_ui(ui, |ui| {
                        for level in Settings::LEVELS {
                            ui.selectable_value(
                                &mut self.state.config.settings.log_level,
                                level.to_string(),
                                level,
                            );
                        }
                    });
            });
            ui.add_space(4.0);
            let mut autostart = self.state.autostart;
            if ui.checkbox(&mut autostart, "Запускать вместе с Windows").changed() {
                let result = if autostart {
                    crate::autostart::register()
                } else {
                    crate::autostart::unregister()
                };
                match result {
                    Ok(()) => {
                        self.state.autostart = autostart;
                        self.state.set_status((
                            true,
                            if autostart {
                                "Автозапуск вместе с Windows включён".to_string()
                            } else {
                                "Автозапуск вместе с Windows отключён".to_string()
                            },
                        ));
                    }
                    Err(err) => {
                        self.state
                            .set_status((false, format!("Не удалось изменить автозапуск: {err:#}")));
                    }
                }
            }
            hint(ui, "Программа будет запускаться при входе в систему (тихо, в трей)");
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Горячая клавиша переключения:");
                let mut toggle_hotkey = self.state.config.settings.toggle_hotkey.clone();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut toggle_hotkey)
                            .desired_width(220.0),
                    )
                    .changed()
                {
                    self.state.config.settings.toggle_hotkey = toggle_hotkey;
                }
                self.draw_recorder_button(ui, RecorderTarget::Toggle);
            });
            hint(ui, "Например: Ctrl+Shift+F12 — или нажмите «Записать…» и введите сочетание.");
            match parse_hotkey(self.state.config.settings.toggle_hotkey.trim()) {
                Ok(spec) => match crate::hotkey::validate_toggle_hotkey(&spec) {
                    Ok(()) => {
                        let label = spec.label();
                        kbd_combo(ui, &combo_parts(&label));
                    }
                    Err(err) => {
                        error_label(ui, format!("Недопустимая горячая клавиша: {err}"));
                    }
                },
                Err(err) => {
                    error_label(ui, format!("Неверная горячая клавиша: {err}"));
                }
            }
            ui.add_space(4.0);
            ui.checkbox(
                &mut self.state.config.settings.ignore_repeat,
                "Игнорировать автоповтор при удержании клавиши",
            );
            ui.checkbox(
                &mut self.state.config.settings.tray_notifications,
                "Уведомление при переключении перехвата",
            );
            ui.checkbox(
                &mut self.state.config.settings.reload_config_on_change,
                "Перечитывать конфиг при изменении файла",
            );
            ui.checkbox(&mut self.state.config.settings.exclude_own_process, "Игнорировать своё окно");
        });
        ui.add_space(12.0);

        card(ui, |ui| {
            section_header(ui, "Ввод и форматы", |_| {});
            ui.add_space(4.0);
            let mut delay = self.state.config.settings.typing_delay_ms as i64;
            if ui
                .add(egui::DragValue::new(&mut delay).speed(1).suffix(" мс"))
                .changed()
            {
                self.state.config.settings.typing_delay_ms = delay.clamp(0, 500) as u64;
            }
            hint(ui, "Задержка печати между клавишами (0 = без задержки)");
            ui.add_space(6.0);
            let mut pre_delay = self.state.config.settings.pre_insert_delay_ms as i64;
            if ui
                .add(
                    egui::DragValue::new(&mut pre_delay)
                        .speed(10)
                        .suffix(" мс"),
                )
                .changed()
            {
                self.state.config.settings.pre_insert_delay_ms =
                    pre_delay.clamp(0, MAX_PRE_INSERT_DELAY_MS as i64) as u64;
            }
            hint(ui, "Пауза после нажатия, чтобы окно успело получить фокус (0 = без паузы)");
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Формат даты (например, %d.%m.%Y):");
                let mut date_format = self.state.config.settings.date_format.clone();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut date_format)
                            .desired_width(220.0),
                    )
                    .changed()
                {
                    self.state.config.settings.date_format = date_format;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Формат времени (например, %H:%M):");
                let mut time_format = self.state.config.settings.time_format.clone();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut time_format)
                            .desired_width(220.0),
                    )
                    .changed()
                {
                    self.state.config.settings.time_format = time_format;
                }
            });
            ui.add_space(4.0);
            hint(
                ui,
                "В текстах и автозамене: %DATE% — дата, %TIME% — время, %CLIPBOARD% — буфер обмена, %SELECTION% — выделенный текст, %% — знак %.\nФормат можно задать на месте: %DATE:%d.%m.%Y%, %TIME:%H:%M% (внутри формата % не экранируется).",
            );
        });
        ui.add_space(12.0);

        card(ui, |ui| {
            section_header(ui, "Правила профилей", |ui| {
                if ui
                    .button("Добавить правило")
                    .on_hover_text("Окна процесса будут открываться с указанным профилем")
                    .clicked()
                {
                    self.state.push_history();
                    self.state.config.settings.profile_rules.push(ProfileRule {
                        process: TargetProcess::new(""),
                        profile: String::new(),
                    });
                }
            });
            ui.add_space(4.0);
            if self.state.config.settings.profile_rules.is_empty() {
                hint(
                    ui,
                    "Правил нет: программа всегда использует основной конфиг или профиль, выбранный в шапке.",
                );
            }

            let mut remove_rule: Option<usize> = None;
            let mut rule_edits: Vec<(usize, String, String)> = Vec::new();
            let mut first_shown = true;
            for (index, rule) in self.state.config.settings.profile_rules.iter().enumerate() {
                if !first_shown {
                    ui.add_space(8.0);
                }
                first_shown = false;
                let mut name = rule.process.name.clone().unwrap_or_default();
                let mut profile = rule.profile.clone();
                let description = rule.process.describe();
                ui.push_id(index, |ui| {
                    subcard(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(format!("{}. {}", index + 1, description));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Удалить").clicked() {
                                    remove_rule = Some(index);
                                }
                            });
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Процесс:");
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut name).desired_width(180.0),
                                )
                                .changed()
                            {
                                rule_edits.push((index, name.clone(), profile.clone()));
                            }
                            ui.label("Профиль:");
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut profile).desired_width(140.0),
                                )
                                .changed()
                            {
                                rule_edits.push((index, name.clone(), profile.clone()));
                            }
                        });
                        hint(
                            ui,
                            "Окна этого процесса всегда открываются с указанным профилем настроек.",
                        );
                    });
                });
            }

            // Правки в одном кадре обычно относятся к одному правилу:
            // снимок в историю один, серия склеивается по индексу строки.
            if let Some((index, _, _)) = rule_edits.first() {
                self.state
                    .push_history_coalesced(&format!("profile_rule:{index}"));
            }
            for (index, name, profile) in rule_edits {
                if let Some(rule) = self.state.config.settings.profile_rules.get_mut(index) {
                    rule.process.name = if name.is_empty() { None } else { Some(name) };
                    rule.profile = profile;
                }
            }
            if let Some(index) = remove_rule {
                self.state.push_history();
                self.state.config.settings.profile_rules.remove(index);
            }
            hint(
                ui,
                "Процесс ищется без учёта регистра; профиль — имя из списка профилей рядом с основным конфигом.",
            );
        });
    }
}
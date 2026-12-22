//! Вкладка «Параметры»: оформление, система, ввод и форматы.

use eframe::egui;

use super::keys::{combo_parts, RecorderTarget};
use crate::config::{ProfileRule, Settings, TargetProcess, Theme, MAX_PRE_INSERT_DELAY_MS};
use crate::hotkey::parse_hotkey;
use crate::ui_style::{
    apply_theme, card, error_label, hint, kbd_combo, section_header, subcard, warning_label,
};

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
            if ui
                .checkbox(&mut autostart, "Запускать вместе с Windows")
                .changed()
            {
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
                        self.state.set_status((
                            false,
                            format!("Не удалось изменить автозапуск: {err:#}"),
                        ));
                    }
                }
            }
            hint(
                ui,
                "Программа будет запускаться при входе в систему (тихо, в трей)",
            );
            ui.add_space(4.0);
            let mut reset_hotkey = false;
            ui.horizontal_wrapped(|ui| {
                ui.label("Горячая клавиша переключения:");
                let mut toggle_hotkey = self.state.config.settings.toggle_hotkey.clone();
                if ui
                    .add(egui::TextEdit::singleline(&mut toggle_hotkey).desired_width(220.0))
                    .changed()
                {
                    self.state.config.settings.toggle_hotkey = toggle_hotkey;
                }
                self.draw_recorder_button(ui, RecorderTarget::Toggle);
                let is_default = self.state.config.settings.toggle_hotkey
                    == crate::hotkey::DEFAULT_TOGGLE_HOTKEY;
                if ui
                    .add_enabled(!is_default, egui::Button::new("Сброс"))
                    .on_hover_text(format!(
                        "Вернуть сочетание по умолчанию ({})",
                        crate::hotkey::DEFAULT_TOGGLE_HOTKEY
                    ))
                    .clicked()
                {
                    reset_hotkey = true;
                }
            });
            if reset_hotkey {
                self.state.push_history_coalesced("toggle_hotkey");
                self.state.config.settings.toggle_hotkey =
                    crate::hotkey::DEFAULT_TOGGLE_HOTKEY.to_string();
                self.state.set_status((
                    true,
                    format!(
                        "Горячая клавиша переключения: {}",
                        crate::hotkey::DEFAULT_TOGGLE_HOTKEY
                    ),
                ));
            }
            hint(
                ui,
                "Например: Ctrl+Shift+F12 — или нажмите «Записать…» и введите сочетание.",
            );
            match parse_hotkey(self.state.config.settings.toggle_hotkey.trim()) {
                Ok(spec) => {
                    let mut error: Option<String> = None;
                    if let Err(err) = crate::hotkey::validate_toggle_hotkey(&spec) {
                        error = Some(format!("Недопустимая горячая клавиша: {err}"));
                    } else {
                        let canonical = spec.canonical_label();
                        if self.state.config.extra_remappings.iter().any(|extra| {
                            parse_hotkey(&extra.keys)
                                .map(|other| other.canonical_label() == canonical)
                                .unwrap_or(false)
                        }) {
                            error = Some(format!(
                                "Сочетание {canonical:?} уже занято дополнительным сочетанием"
                            ));
                        }
                    }
                    if let Some(err) = error {
                        error_label(ui, err);
                    } else {
                        let label = spec.label();
                        kbd_combo(ui, &combo_parts(&label));
                        if crate::hotkey::is_common_combo(&spec) {
                            warning_label(
                                ui,
                                "Часто используемое сочетание: перехват заблокирует его в других окнах",
                            );
                        }
                    }
                }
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
            ui.checkbox(
                &mut self.state.config.settings.exclude_own_process,
                "Игнорировать своё окно",
            );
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
                .add(egui::DragValue::new(&mut pre_delay).speed(10).suffix(" мс"))
                .changed()
            {
                self.state.config.settings.pre_insert_delay_ms =
                    pre_delay.clamp(0, MAX_PRE_INSERT_DELAY_MS as i64) as u64;
            }
            hint(
                ui,
                "Пауза после нажатия, чтобы окно успело получить фокус (0 = без паузы)",
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Формат даты (например, %d.%m.%Y):");
                let mut date_format = self.state.config.settings.date_format.clone();
                if ui
                    .add(egui::TextEdit::singleline(&mut date_format).desired_width(220.0))
                    .changed()
                {
                    self.state.config.settings.date_format = date_format;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Формат времени (например, %H:%M):");
                let mut time_format = self.state.config.settings.time_format.clone();
                if ui
                    .add(egui::TextEdit::singleline(&mut time_format).desired_width(220.0))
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
            let mut pick_rule_process: Option<usize> = None;
            let profiles = self.profiles.clone();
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
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("Удалить").clicked() {
                                        remove_rule = Some(index);
                                    }
                                },
                            );
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Процесс:");
                            if ui
                                .add(egui::TextEdit::singleline(&mut name).desired_width(170.0))
                                .changed()
                            {
                                rule_edits.push((index, name.clone(), profile.clone()));
                            }
                            if ui
                                .button("Из запущенных…")
                                .on_hover_text("Выбрать процесс из запущенных")
                                .clicked()
                            {
                                pick_rule_process = Some(index);
                            }
                            ui.label("Профиль:");
                            let mut profile_changed = false;
                            egui::ComboBox::from_id_source(format!("profile_rule_profile_{index}"))
                                .width(150.0)
                                .selected_text(if profile.is_empty() {
                                    "—".to_string()
                                } else {
                                    profile.clone()
                                })
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_value(&mut profile, String::new(), "—")
                                        .changed()
                                    {
                                        profile_changed = true;
                                    }
                                    for name in &profiles {
                                        if ui
                                            .selectable_value(
                                                &mut profile,
                                                name.clone(),
                                                name.clone(),
                                            )
                                            .changed()
                                        {
                                            profile_changed = true;
                                        }
                                    }
                                });
                            if profile_changed {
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
            if let Some(index) = pick_rule_process {
                self.process_picker_kind = super::processes::ProcessListKind::ProfileRule(index);
                self.processes_picker_open = true;
                if self.state.processes_cache.is_none() {
                    self.state.processes_cache = Some(
                        crate::process_info::collect_running_processes().map_err(|e| e.to_string()),
                    );
                }
            }
            hint(
                ui,
                "Процесс ищется без учёта регистра; профиль выбирается из списка профилей рядом с основным конфигом.",
            );
        });
    }
}

//! Разбор горячей клавиши переключения перехвата (`Ctrl+Shift+F12`).
//!
//! Модуль чистый: без Win32 и без ввода-вывода. `parse_hotkey` разбирает
//! строку из конфига в [`HotkeySpec`], таблицы виртуальных кодов
//! ([`Modifier::vk`], [`HotkeyKey::vk`] в `config.rs`) используются хуком
//! клавиатуры для проверки нажатия.

use anyhow::{Result, anyhow};

use crate::config::{HotkeyKey, Modifier};

/// Значение `settings.toggle_hotkey` по умолчанию.
pub const DEFAULT_TOGGLE_HOTKEY: &str = "Ctrl+Shift+F12";

/// Разобранная горячая клавиша: модификаторы + одна клавиша.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeySpec {
    pub modifiers: Vec<Modifier>,
    pub key: HotkeyKey,
}

/// Канонический порядок модификаторов: Ctrl, Shift, Alt, Win.
const CANONICAL_MODIFIERS: [Modifier; 4] = [
    Modifier::Ctrl,
    Modifier::Shift,
    Modifier::Alt,
    Modifier::Win,
];

impl HotkeySpec {
    /// Метка вида `Ctrl+Shift+F12` — для подсказок в GUI.
    pub fn label(&self) -> String {
        crate::config::hotkey_label(&self.modifiers, self.key)
    }

    /// Каноническая запись: модификаторы в порядке Ctrl, Shift, Alt, Win.
    /// `Alt+Ctrl+K` → `Ctrl+Alt+K`, `Win+Shift+Ctrl+A` → `Ctrl+Shift+Win+A`.
    pub fn canonical_label(&self) -> String {
        let ordered: Vec<Modifier> = CANONICAL_MODIFIERS
            .iter()
            .copied()
            .filter(|m| self.modifiers.contains(m))
            .collect();
        crate::config::hotkey_label(&ordered, self.key)
    }

    /// Виртуальные коды модификаторов (Windows) — для проверки в хуке.
    pub fn modifier_vks(&self) -> Vec<u32> {
        self.modifiers.iter().map(|m| m.vk()).collect()
    }
}

/// Разбирает строку вида `Ctrl+Shift+F12` (регистр и пробелы вокруг
/// частей не важны, разделитель — `+`).
pub fn parse_hotkey(input: &str) -> Result<HotkeySpec> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("горячая клавиша не может быть пустой"));
    }

    let mut modifiers: Vec<Modifier> = Vec::new();
    let mut key: Option<HotkeyKey> = None;

    for part in trimmed.split('+') {
        let part = part.trim();
        if part.is_empty() {
            return Err(anyhow!(
                "в комбинации {input:?} есть пустая часть между знаками «+»"
            ));
        }
        let lower = part.to_ascii_lowercase();
        if let Some(modifier) = modifier_from_name(&lower) {
            if modifiers.contains(&modifier) {
                return Err(anyhow!(
                    "повторяющийся модификатор: {}",
                    modifier.title()
                ));
            }
            if modifiers.len() >= 3 {
                return Err(anyhow!("модификаторов больше трёх (максимум 3)"));
            }
            modifiers.push(modifier);
            continue;
        }
        if let Some(parsed_key) = key_from_name(&lower) {
            if key.is_some() {
                return Err(anyhow!(
                    "в комбинации {input:?} может быть только одна клавиша"
                ));
            }
            key = Some(parsed_key);
            continue;
        }
        return Err(anyhow!("неизвестная клавиша или модификатор: {part:?}"));
    }

    let Some(key) = key else {
        return Err(anyhow!(
            "в комбинации {input:?} не указана клавиша (пример: Ctrl+Shift+F12)"
        ));
    };
    Ok(HotkeySpec { modifiers, key })
}

fn modifier_from_name(name: &str) -> Option<Modifier> {
    match name {
        "ctrl" | "control" => Some(Modifier::Ctrl),
        "shift" => Some(Modifier::Shift),
        "alt" => Some(Modifier::Alt),
        "win" | "windows" | "super" => Some(Modifier::Win),
        _ => None,
    }
}

fn key_from_name(name: &str) -> Option<HotkeyKey> {
    match name {
        "tab" => Some(HotkeyKey::Tab),
        "enter" | "return" => Some(HotkeyKey::Enter),
        "esc" | "escape" => Some(HotkeyKey::Escape),
        "backspace" => Some(HotkeyKey::Backspace),
        "del" | "delete" => Some(HotkeyKey::Delete),
        "space" => Some(HotkeyKey::Space),
        "left" => Some(HotkeyKey::Left),
        "right" => Some(HotkeyKey::Right),
        "up" => Some(HotkeyKey::Up),
        "down" => Some(HotkeyKey::Down),
        "home" => Some(HotkeyKey::Home),
        "end" => Some(HotkeyKey::End),
        "pageup" | "page_up" => Some(HotkeyKey::PageUp),
        "pagedown" | "page_down" => Some(HotkeyKey::PageDown),
        "insert" | "ins" => Some(HotkeyKey::Insert),
        "printscreen" | "print_screen" | "prtsc" | "prtscn" | "snapshot" => {
            Some(HotkeyKey::PrintScreen)
        }
        "pause" => Some(HotkeyKey::Pause),
        "capslock" | "caps_lock" | "caps" => Some(HotkeyKey::CapsLock),
        "volume_mute" | "volumemute" | "vol_mute" | "mute" => Some(HotkeyKey::VolumeMute),
        "volume_down" | "volumedown" | "vol_down" | "voldown" => Some(HotkeyKey::VolumeDown),
        "volume_up" | "volumeup" | "vol_up" | "volup" => Some(HotkeyKey::VolumeUp),
        "media_next_track" | "medianexttrack" | "media_next" | "next_track" => {
            Some(HotkeyKey::MediaNextTrack)
        }
        "media_prev_track" | "mediaprevtrack" | "media_prev" | "prev_track" => {
            Some(HotkeyKey::MediaPrevTrack)
        }
        "media_play_pause" | "mediaplaypause" | "media_play" | "play_pause" => {
            Some(HotkeyKey::MediaPlayPause)
        }
        "media_stop" | "mediastop" => Some(HotkeyKey::MediaStop),
        "f1" => Some(HotkeyKey::F1),
        "f2" => Some(HotkeyKey::F2),
        "f3" => Some(HotkeyKey::F3),
        "f4" => Some(HotkeyKey::F4),
        "f5" => Some(HotkeyKey::F5),
        "f6" => Some(HotkeyKey::F6),
        "f7" => Some(HotkeyKey::F7),
        "f8" => Some(HotkeyKey::F8),
        "f9" => Some(HotkeyKey::F9),
        "f10" => Some(HotkeyKey::F10),
        "f11" => Some(HotkeyKey::F11),
        "f12" => Some(HotkeyKey::F12),
        other => {
            if let Some(ch) = other.chars().next().filter(|_| other.chars().count() == 1) {
                return HotkeyKey::ALL
                    .iter()
                    .copied()
                    .find(|key| key.title().eq_ignore_ascii_case(&ch.to_string()));
            }
            // Цифры: «0»..«9» и «digit0»..«digit9».
            if let Some(digit) = other.strip_prefix("digit").and_then(|d| d.chars().next()) {
                if digit.is_ascii_digit() {
                    return HotkeyKey::ALL
                        .iter()
                        .copied()
                        .find(|key| key.title() == digit.to_string());
                }
            }
            None
        }
    }
}

/// VK модификатора: общий код + левый/правый (Win: 0x5B/0x5C).
fn modifier_vks(modifier: Modifier) -> &'static [u32] {
    match modifier {
        Modifier::Ctrl => &[0x11, 0xA2, 0xA3],
        Modifier::Shift => &[0x10, 0xA0, 0xA1],
        Modifier::Alt => &[0x12, 0xA4, 0xA5],
        Modifier::Win => &[0x5B, 0x5C],
    }
}

fn modifier_down(modifier: Modifier, is_down: &dyn Fn(u32) -> bool) -> bool {
    modifier_vks(modifier).iter().any(|vk| is_down(*vk))
}

/// Все требуемые модификаторы зажаты и нет ни одного лишнего.
/// Сам триггерный ключ проверяет вызывающий код (`spec.key.vk()`).
pub fn modifiers_match(spec: &HotkeySpec, is_down: &dyn Fn(u32) -> bool) -> bool {
    Modifier::ALL
        .iter()
        .all(|m| modifier_down(*m, is_down) == spec.modifiers.contains(m))
}

/// Зажат ли хотя бы один из Ctrl/Shift/Alt/Win (любой стороны).
pub fn any_modifier_down(is_down: &dyn Fn(u32) -> bool) -> bool {
    Modifier::ALL.iter().any(|m| modifier_down(*m, is_down))
}

/// Клавиши, допустимые без модификаторов.
const SAFE_BARE_KEYS: [HotkeyKey; 11] = [
    HotkeyKey::Insert,
    HotkeyKey::PrintScreen,
    HotkeyKey::Pause,
    HotkeyKey::CapsLock,
    HotkeyKey::VolumeMute,
    HotkeyKey::VolumeDown,
    HotkeyKey::VolumeUp,
    HotkeyKey::MediaNextTrack,
    HotkeyKey::MediaPrevTrack,
    HotkeyKey::MediaPlayPause,
    HotkeyKey::MediaStop,
];

fn is_function_key(key: HotkeyKey) -> bool {
    matches!(
        key,
        HotkeyKey::F1
            | HotkeyKey::F2
            | HotkeyKey::F3
            | HotkeyKey::F4
            | HotkeyKey::F5
            | HotkeyKey::F6
            | HotkeyKey::F7
            | HotkeyKey::F8
            | HotkeyKey::F9
            | HotkeyKey::F10
            | HotkeyKey::F11
            | HotkeyKey::F12
    )
}

/// Сочетания, зарезервированные Windows (хук их не перехватит/не должен).
pub fn is_reserved_combo(spec: &HotkeySpec) -> bool {
    let exact = |set: &[Modifier]| {
        spec.modifiers.len() == set.len() && set.iter().all(|m| spec.modifiers.contains(m))
    };
    (exact(&[Modifier::Ctrl, Modifier::Alt]) && spec.key == HotkeyKey::Delete)
        || (exact(&[Modifier::Win]) && spec.key == HotkeyKey::L)
        || (exact(&[Modifier::Ctrl, Modifier::Shift]) && spec.key == HotkeyKey::Escape)
}

/// Часто используемые сочетания — только предупреждение в GUI.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn is_common_combo(spec: &HotkeySpec) -> bool {
    let only = |modifier: Modifier| spec.modifiers.len() == 1 && spec.modifiers[0] == modifier;
    (only(Modifier::Ctrl)
        && matches!(
            spec.key,
            HotkeyKey::C | HotkeyKey::V | HotkeyKey::X | HotkeyKey::Z | HotkeyKey::A
        ))
        || (only(Modifier::Alt) && matches!(spec.key, HotkeyKey::Tab | HotkeyKey::F4))
}

/// Проверка правил дополнительного сочетания (без дублей и toggle).
pub fn validate_extra_trigger(spec: &HotkeySpec) -> Result<(), String> {
    if is_reserved_combo(spec) {
        return Err("сочетание зарезервировано Windows (Ctrl+Alt+Del, Win+L, Ctrl+Shift+Esc)".to_string());
    }
    if is_function_key(spec.key) {
        return Err("клавиши F1–F12 настраиваются в основной сетке".to_string());
    }
    if spec.modifiers.contains(&Modifier::Ctrl)
        || spec.modifiers.contains(&Modifier::Alt)
        || spec.modifiers.contains(&Modifier::Win)
    {
        return Ok(());
    }
    if spec.modifiers.is_empty() && SAFE_BARE_KEYS.contains(&spec.key) {
        return Ok(());
    }
    Err("сочетание должно содержать Ctrl, Alt или Win (без модификаторов допустимы только Insert, PrintScreen, Pause, CapsLock и медиа-клавиши: VolumeMute, VolumeDown, VolumeUp, MediaNextTrack, MediaPrevTrack, MediaPlayPause, MediaStop)".to_string())
}

/// Проверка правил горячей клавиши переключения перехвата.
///
/// Как и у дополнительных сочетаний, «голые» или только с Shift клавиши
/// перехватывали бы обычный ввод; нужны Ctrl/Alt/Win либо безопасная
/// клавиша из списка без модификаторов.
pub fn validate_toggle_hotkey(spec: &HotkeySpec) -> Result<(), String> {
    if is_reserved_combo(spec) {
        return Err(
            "сочетание зарезервировано Windows (Ctrl+Alt+Del, Win+L, Ctrl+Shift+Esc)".to_string(),
        );
    }
    if spec
        .modifiers
        .iter()
        .any(|m| matches!(m, Modifier::Ctrl | Modifier::Alt | Modifier::Win))
    {
        return Ok(());
    }
    if spec.modifiers.is_empty() && SAFE_BARE_KEYS.contains(&spec.key) {
        return Ok(());
    }
    Err("горячая клавиша переключения должна содержать Ctrl, Alt или Win (без модификаторов допустимы только Insert, PrintScreen, Pause, CapsLock и медиа-клавиши)".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_hotkey_requires_modifier_or_safe_key() {
        let parse = |value: &str| parse_hotkey(value).unwrap();
        assert!(validate_toggle_hotkey(&parse("Ctrl+Shift+F12")).is_ok());
        assert!(validate_toggle_hotkey(&parse("Ctrl+Insert")).is_ok());
        assert!(validate_toggle_hotkey(&parse("VolumeUp")).is_ok());
        // Без Ctrl/Alt/Win обычные буквы и F-клавиши перехватывали бы ввод.
        assert!(validate_toggle_hotkey(&parse("A")).is_err());
        assert!(validate_toggle_hotkey(&parse("Shift+A")).is_err());
        assert!(validate_toggle_hotkey(&parse("F1")).is_err());
        assert!(validate_toggle_hotkey(&parse("Ctrl+Alt+Delete")).is_err());
    }

    #[test]
    fn parses_default_toggle_hotkey() {
        let spec = parse_hotkey(DEFAULT_TOGGLE_HOTKEY).unwrap();
        assert_eq!(spec.modifiers, vec![Modifier::Ctrl, Modifier::Shift]);
        assert_eq!(spec.key, HotkeyKey::F12);
        assert_eq!(spec.label(), "Ctrl+Shift+F12");
    }

    #[test]
    fn parses_case_insensitive_and_spaces() {
        let spec = parse_hotkey(" ctrl + f9 ").unwrap();
        assert_eq!(spec.modifiers, vec![Modifier::Ctrl]);
        assert_eq!(spec.key, HotkeyKey::F9);

        let spec = parse_hotkey("Alt+Win+Space").unwrap();
        assert_eq!(spec.modifiers, vec![Modifier::Alt, Modifier::Win]);
        assert_eq!(spec.key, HotkeyKey::Space);
    }

    #[test]
    fn parses_single_key_and_aliases() {
        let spec = parse_hotkey("Esc").unwrap();
        assert!(spec.modifiers.is_empty());
        assert_eq!(spec.key, HotkeyKey::Escape);

        let spec = parse_hotkey("ctrl+return").unwrap();
        assert_eq!(spec.key, HotkeyKey::Enter);
    }

    #[test]
    fn rejects_empty_and_unknown() {
        assert!(parse_hotkey("").is_err());
        assert!(parse_hotkey("   ").is_err());
        assert!(parse_hotkey("Ctrl+UnknownKey").is_err());
        assert!(parse_hotkey("Ctrl++S").is_err());
        // Модификаторы без клавиши.
        assert!(parse_hotkey("Ctrl+Shift").is_err());
        // Дубли модификаторов и больше трёх.
        assert!(parse_hotkey("Ctrl+Ctrl+S").is_err());
        assert!(parse_hotkey("Ctrl+Shift+Alt+Win+F1").is_err());
        // Две клавиши.
        assert!(parse_hotkey("Ctrl+A+B").is_err());
    }

    #[test]
    fn modifier_vks_match_windows_codes() {
        let spec = parse_hotkey("Ctrl+Shift+F12").unwrap();
        assert_eq!(spec.modifier_vks(), vec![0x11, 0x10]);
        assert_eq!(spec.key.vk(), 0x7B);
    }

    #[test]
    fn parses_new_key_aliases() {
        assert_eq!(parse_hotkey("Insert").unwrap().key, HotkeyKey::Insert);
        assert_eq!(parse_hotkey("ins").unwrap().key, HotkeyKey::Insert);
        assert_eq!(
            parse_hotkey("PrintScreen").unwrap().key,
            HotkeyKey::PrintScreen
        );
        assert_eq!(
            parse_hotkey("print_screen").unwrap().key,
            HotkeyKey::PrintScreen
        );
        assert_eq!(parse_hotkey("prtsc").unwrap().key, HotkeyKey::PrintScreen);
        assert_eq!(parse_hotkey("prtscn").unwrap().key, HotkeyKey::PrintScreen);
        assert_eq!(
            parse_hotkey("snapshot").unwrap().key,
            HotkeyKey::PrintScreen
        );
        assert_eq!(parse_hotkey("Pause").unwrap().key, HotkeyKey::Pause);
        assert_eq!(parse_hotkey("CapsLock").unwrap().key, HotkeyKey::CapsLock);
        assert_eq!(
            parse_hotkey("caps_lock").unwrap().key,
            HotkeyKey::CapsLock
        );
        assert_eq!(parse_hotkey("caps").unwrap().key, HotkeyKey::CapsLock);

        assert_eq!(
            parse_hotkey("alt+ctrl+k").unwrap().canonical_label(),
            "Ctrl+Alt+K"
        );
        assert_eq!(
            parse_hotkey("win+shift+ctrl+a").unwrap().canonical_label(),
            "Ctrl+Shift+Win+A"
        );
    }

    #[test]
    fn parses_media_key_aliases() {
        assert_eq!(
            parse_hotkey("volumeup").unwrap().key,
            HotkeyKey::VolumeUp
        );
        assert_eq!(parse_hotkey("vol_up").unwrap().key, HotkeyKey::VolumeUp);
        assert_eq!(parse_hotkey("mute").unwrap().key, HotkeyKey::VolumeMute);
        assert_eq!(
            parse_hotkey("media_next").unwrap().key,
            HotkeyKey::MediaNextTrack
        );
        assert_eq!(
            parse_hotkey("prev_track").unwrap().key,
            HotkeyKey::MediaPrevTrack
        );
        assert_eq!(
            parse_hotkey("play_pause").unwrap().key,
            HotkeyKey::MediaPlayPause
        );
        assert_eq!(
            parse_hotkey("media_stop").unwrap().key,
            HotkeyKey::MediaStop
        );

        assert_eq!(
            parse_hotkey("alt+ctrl+volumeup").unwrap().canonical_label(),
            "Ctrl+Alt+VolumeUp"
        );
    }

    #[test]
    fn modifiers_match_requires_exact_modifiers() {
        let spec = parse_hotkey("Ctrl+Alt+K").unwrap();
        let ctrl_alt = |vk: u32| matches!(vk, 0x11 | 0xA2 | 0xA3 | 0x12 | 0xA4 | 0xA5);
        assert!(modifiers_match(&spec, &ctrl_alt));
        let ctrl_only = |vk: u32| matches!(vk, 0x11 | 0xA2 | 0xA3);
        assert!(!modifiers_match(&spec, &ctrl_only));
        let ctrl_alt_shift = |vk: u32| {
            matches!(vk, 0x11 | 0xA2 | 0xA3 | 0x12 | 0xA4 | 0xA5 | 0x10 | 0xA0 | 0xA1)
        };
        assert!(!modifiers_match(&spec, &ctrl_alt_shift));

        // Правый Win (0x5C) засчитывается как Win.
        let win_spec = parse_hotkey("Win+K").unwrap();
        let right_win = |vk: u32| vk == 0x5C;
        assert!(modifiers_match(&win_spec, &right_win));
        // Для спеки без Win зажатый 0x5C — «лишний» модификатор.
        let no_win_spec = parse_hotkey("Ctrl+K").unwrap();
        let ctrl_and_right_win = |vk: u32| vk == 0x11 || vk == 0x5C;
        assert!(!modifiers_match(&no_win_spec, &ctrl_and_right_win));

        // Одиночный Insert: true при пустых модификаторах, false при зажатом Shift.
        let bare = parse_hotkey("Insert").unwrap();
        let nothing = |_vk: u32| false;
        assert!(modifiers_match(&bare, &nothing));
        let shift_down = |vk: u32| vk == 0x10;
        assert!(!modifiers_match(&bare, &shift_down));
    }

    #[test]
    fn any_modifier_down_checks_all_sides() {
        let nothing = |_vk: u32| false;
        assert!(!any_modifier_down(&nothing));
        for vk in [0x11, 0xA2, 0xA3, 0x10, 0xA0, 0xA1, 0x12, 0xA4, 0xA5, 0x5B, 0x5C] {
            let down = move |q: u32| q == vk;
            assert!(
                any_modifier_down(&down),
                "VK {vk:#04X} должен считаться модификатором"
            );
        }
    }

    #[test]
    fn validate_extra_trigger_enforces_rules() {
        for combo in [
            "Ctrl+Alt+K",
            "Ctrl+Shift+Insert",
            "Ctrl+Win+Left",
            "Insert",
            "PrintScreen",
            "Pause",
            "CapsLock",
            "VolumeMute",
            "VolumeDown",
            "VolumeUp",
            "MediaNextTrack",
            "MediaPrevTrack",
            "MediaPlayPause",
            "MediaStop",
        ] {
            let spec = parse_hotkey(combo).unwrap();
            assert!(
                validate_extra_trigger(&spec).is_ok(),
                "{combo} должно быть разрешено"
            );
        }

        let cases = [
            ("A", "должно содержать"),
            ("Shift+A", "должно содержать"),
            ("Shift+Insert", "должно содержать"),
            ("Shift+VolumeUp", "должно содержать"),
            ("Shift+MediaPlayPause", "должно содержать"),
            ("Tab", "должно содержать"),
            ("F5", "настраиваются в основной сетке"),
            ("Ctrl+F5", "настраиваются в основной сетке"),
            ("Ctrl+Alt+Del", "зарезервировано Windows"),
            ("Win+L", "зарезервировано Windows"),
            ("Ctrl+Shift+Esc", "зарезервировано Windows"),
        ];
        for (combo, phrase) in cases {
            let spec = parse_hotkey(combo).unwrap();
            let err = validate_extra_trigger(&spec).unwrap_err();
            assert!(err.contains(phrase), "{combo}: {err}");
        }
    }

    #[test]
    fn common_combos_are_warnings_not_errors() {
        for combo in ["Ctrl+C", "Ctrl+V", "Ctrl+X", "Ctrl+Z", "Ctrl+A", "Alt+Tab", "Alt+F4"] {
            let spec = parse_hotkey(combo).unwrap();
            assert!(
                is_common_combo(&spec),
                "{combo} должно считаться частым сочетанием"
            );
        }
        // Ok только для нетронутых правилами триггера сочетаний: Alt+F4
        // содержит F4 и отклоняется правилом «клавиши F1–F12 настраиваются
        // в основной сетке».
        for combo in ["Ctrl+C", "Alt+Tab"] {
            let spec = parse_hotkey(combo).unwrap();
            assert!(
                validate_extra_trigger(&spec).is_ok(),
                "{combo} не должно быть ошибкой"
            );
        }
        for combo in ["Ctrl+Alt+K", "Ctrl+Shift+C", "Ctrl+Alt+Tab"] {
            let spec = parse_hotkey(combo).unwrap();
            assert!(
                !is_common_combo(&spec),
                "{combo} не должно считаться частым сочетанием"
            );
        }
    }
}
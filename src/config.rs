use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::datetime;

/// Версия схемы конфигурации. Миграция v1 и v2 → v3 выполняется в памяти при
/// чтении (`Config::from_json_str`); файл на диске не переписывается до
/// следующего сохранения. Файлы с версией новее текущей отклоняются до
/// десериализации (`future_version_error`) — без переименования в `.bak`.
pub const CONFIG_VERSION: u32 = 3;
pub const CONFIG_FILE_NAME: &str = "config.json";
pub const LOG_FILE_NAME: &str = "keyremapper.log";
pub const APP_DIR_NAME: &str = "KeyRemapper";
pub const PROFILE_PREFIX: &str = "config-";
pub const PROFILE_SUFFIX: &str = ".json";
/// Каталог резервных копий рядом с целевым файлом конфигурации.
pub const BACKUP_DIR_NAME: &str = "backups";
/// Сколько последних резервных копий хранить для каждого имени файла.
pub const BACKUP_KEEP: usize = 10;

/// Клавиши F1-F12. Порядок объявления задаёт порядок сериализации в JSON,
/// поэтому в файле ключи идут как F1, F2, ... F12, а не F1, F10, F11, F2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum KeyId {
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
}

impl KeyId {
    pub const ALL: [KeyId; 12] = [
        KeyId::F1,
        KeyId::F2,
        KeyId::F3,
        KeyId::F4,
        KeyId::F5,
        KeyId::F6,
        KeyId::F7,
        KeyId::F8,
        KeyId::F9,
        KeyId::F10,
        KeyId::F11,
        KeyId::F12,
    ];

    pub fn from_index(index: usize) -> Option<KeyId> {
        KeyId::ALL.get(index).copied()
    }

    /// Номер клавиши от 1 до 12.
    pub fn number(self) -> u8 {
        (self as u8) + 1
    }
}

impl std::fmt::Display for KeyId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "F{}", self.number())
    }
}

impl std::str::FromStr for KeyId {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        let normalized = s.trim().to_ascii_uppercase();
        match normalized.as_str() {
            "F1" | "1" => Ok(KeyId::F1),
            "F2" | "2" => Ok(KeyId::F2),
            "F3" | "3" => Ok(KeyId::F3),
            "F4" | "4" => Ok(KeyId::F4),
            "F5" | "5" => Ok(KeyId::F5),
            "F6" | "6" => Ok(KeyId::F6),
            "F7" | "7" => Ok(KeyId::F7),
            "F8" | "8" => Ok(KeyId::F8),
            "F9" | "9" => Ok(KeyId::F9),
            "F10" | "10" => Ok(KeyId::F10),
            "F11" | "11" => Ok(KeyId::F11),
            "F12" | "12" => Ok(KeyId::F12),
            other => Err(anyhow!("неизвестная клавиша: {other}")),
        }
    }
}

/// Модификатор в сочетании клавиш (например, `Ctrl+Shift+S`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Modifier {
    Ctrl,
    Shift,
    Alt,
    Win,
}

impl Modifier {
    pub const ALL: [Modifier; 4] = [
        Modifier::Ctrl,
        Modifier::Shift,
        Modifier::Alt,
        Modifier::Win,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Modifier::Ctrl => "Ctrl",
            Modifier::Shift => "Shift",
            Modifier::Alt => "Alt",
            Modifier::Win => "Win",
        }
    }

    /// Виртуальный код клавиши Windows (для `GetAsyncKeyState`).
    pub fn vk(self) -> u32 {
        match self {
            Modifier::Ctrl => 0x11,
            Modifier::Shift => 0x10,
            Modifier::Alt => 0x12,
            Modifier::Win => 0x5B,
        }
    }

    /// Клавиша enigo для отправки сочетания через `TextInjector`.
    pub fn to_enigo(self) -> enigo::Key {
        match self {
            Modifier::Ctrl => enigo::Key::Control,
            Modifier::Shift => enigo::Key::Shift,
            Modifier::Alt => enigo::Key::Alt,
            Modifier::Win => enigo::Key::Meta,
        }
    }
}

/// Клавиша в сочетании или в шаге последовательности (без модификаторов).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotkeyKey {
    Tab,
    Enter,
    Escape,
    Backspace,
    Delete,
    Space,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    PrintScreen,
    Pause,
    CapsLock,
    VolumeMute,
    VolumeDown,
    VolumeUp,
    MediaNextTrack,
    MediaPrevTrack,
    MediaPlayPause,
    MediaStop,
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
}

impl HotkeyKey {
    pub const ALL: [HotkeyKey; 73] = [
        HotkeyKey::Tab,
        HotkeyKey::Enter,
        HotkeyKey::Escape,
        HotkeyKey::Backspace,
        HotkeyKey::Delete,
        HotkeyKey::Space,
        HotkeyKey::Left,
        HotkeyKey::Right,
        HotkeyKey::Up,
        HotkeyKey::Down,
        HotkeyKey::Home,
        HotkeyKey::End,
        HotkeyKey::PageUp,
        HotkeyKey::PageDown,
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

    /// Название клавиши для комбо и предпросмотра (`Ctrl+Shift+S`).
    pub fn title(self) -> &'static str {
        match self {
            HotkeyKey::Tab => "Tab",
            HotkeyKey::Enter => "Enter",
            HotkeyKey::Escape => "Esc",
            HotkeyKey::Backspace => "Backspace",
            HotkeyKey::Delete => "Delete",
            HotkeyKey::Space => "Space",
            HotkeyKey::Left => "Left",
            HotkeyKey::Right => "Right",
            HotkeyKey::Up => "Up",
            HotkeyKey::Down => "Down",
            HotkeyKey::Home => "Home",
            HotkeyKey::End => "End",
            HotkeyKey::PageUp => "PageUp",
            HotkeyKey::PageDown => "PageDown",
            HotkeyKey::Insert => "Insert",
            HotkeyKey::PrintScreen => "PrintScreen",
            HotkeyKey::Pause => "Pause",
            HotkeyKey::CapsLock => "CapsLock",
            HotkeyKey::VolumeMute => "VolumeMute",
            HotkeyKey::VolumeDown => "VolumeDown",
            HotkeyKey::VolumeUp => "VolumeUp",
            HotkeyKey::MediaNextTrack => "MediaNextTrack",
            HotkeyKey::MediaPrevTrack => "MediaPrevTrack",
            HotkeyKey::MediaPlayPause => "MediaPlayPause",
            HotkeyKey::MediaStop => "MediaStop",
            HotkeyKey::A => "A",
            HotkeyKey::B => "B",
            HotkeyKey::C => "C",
            HotkeyKey::D => "D",
            HotkeyKey::E => "E",
            HotkeyKey::F => "F",
            HotkeyKey::G => "G",
            HotkeyKey::H => "H",
            HotkeyKey::I => "I",
            HotkeyKey::J => "J",
            HotkeyKey::K => "K",
            HotkeyKey::L => "L",
            HotkeyKey::M => "M",
            HotkeyKey::N => "N",
            HotkeyKey::O => "O",
            HotkeyKey::P => "P",
            HotkeyKey::Q => "Q",
            HotkeyKey::R => "R",
            HotkeyKey::S => "S",
            HotkeyKey::T => "T",
            HotkeyKey::U => "U",
            HotkeyKey::V => "V",
            HotkeyKey::W => "W",
            HotkeyKey::X => "X",
            HotkeyKey::Y => "Y",
            HotkeyKey::Z => "Z",
            HotkeyKey::F1 => "F1",
            HotkeyKey::F2 => "F2",
            HotkeyKey::F3 => "F3",
            HotkeyKey::F4 => "F4",
            HotkeyKey::F5 => "F5",
            HotkeyKey::F6 => "F6",
            HotkeyKey::F7 => "F7",
            HotkeyKey::F8 => "F8",
            HotkeyKey::F9 => "F9",
            HotkeyKey::F10 => "F10",
            HotkeyKey::F11 => "F11",
            HotkeyKey::F12 => "F12",
            HotkeyKey::Digit0 => "0",
            HotkeyKey::Digit1 => "1",
            HotkeyKey::Digit2 => "2",
            HotkeyKey::Digit3 => "3",
            HotkeyKey::Digit4 => "4",
            HotkeyKey::Digit5 => "5",
            HotkeyKey::Digit6 => "6",
            HotkeyKey::Digit7 => "7",
            HotkeyKey::Digit8 => "8",
            HotkeyKey::Digit9 => "9",
        }
    }

    /// Виртуальный код клавиши Windows (для проверки горячей клавиши в хуке).
    pub fn vk(self) -> u32 {
        match self {
            HotkeyKey::Tab => 0x09,
            HotkeyKey::Enter => 0x0D,
            HotkeyKey::Escape => 0x1B,
            HotkeyKey::Backspace => 0x08,
            HotkeyKey::Delete => 0x2E,
            HotkeyKey::Space => 0x20,
            HotkeyKey::Left => 0x25,
            HotkeyKey::Right => 0x27,
            HotkeyKey::Up => 0x26,
            HotkeyKey::Down => 0x28,
            HotkeyKey::Home => 0x24,
            HotkeyKey::End => 0x23,
            HotkeyKey::PageUp => 0x21,
            HotkeyKey::PageDown => 0x22,
            HotkeyKey::Insert => 0x2D,
            HotkeyKey::PrintScreen => 0x2C,
            HotkeyKey::Pause => 0x13,
            HotkeyKey::CapsLock => 0x14,
            HotkeyKey::VolumeMute => 0xAD,
            HotkeyKey::VolumeDown => 0xAE,
            HotkeyKey::VolumeUp => 0xAF,
            HotkeyKey::MediaNextTrack => 0xB0,
            HotkeyKey::MediaPrevTrack => 0xB1,
            HotkeyKey::MediaStop => 0xB2,
            HotkeyKey::MediaPlayPause => 0xB3,
            HotkeyKey::A => 0x41,
            HotkeyKey::B => 0x42,
            HotkeyKey::C => 0x43,
            HotkeyKey::D => 0x44,
            HotkeyKey::E => 0x45,
            HotkeyKey::F => 0x46,
            HotkeyKey::G => 0x47,
            HotkeyKey::H => 0x48,
            HotkeyKey::I => 0x49,
            HotkeyKey::J => 0x4A,
            HotkeyKey::K => 0x4B,
            HotkeyKey::L => 0x4C,
            HotkeyKey::M => 0x4D,
            HotkeyKey::N => 0x4E,
            HotkeyKey::O => 0x4F,
            HotkeyKey::P => 0x50,
            HotkeyKey::Q => 0x51,
            HotkeyKey::R => 0x52,
            HotkeyKey::S => 0x53,
            HotkeyKey::T => 0x54,
            HotkeyKey::U => 0x55,
            HotkeyKey::V => 0x56,
            HotkeyKey::W => 0x57,
            HotkeyKey::X => 0x58,
            HotkeyKey::Y => 0x59,
            HotkeyKey::Z => 0x5A,
            HotkeyKey::F1 => 0x70,
            HotkeyKey::F2 => 0x71,
            HotkeyKey::F3 => 0x72,
            HotkeyKey::F4 => 0x73,
            HotkeyKey::F5 => 0x74,
            HotkeyKey::F6 => 0x75,
            HotkeyKey::F7 => 0x76,
            HotkeyKey::F8 => 0x77,
            HotkeyKey::F9 => 0x78,
            HotkeyKey::F10 => 0x79,
            HotkeyKey::F11 => 0x7A,
            HotkeyKey::F12 => 0x7B,
            HotkeyKey::Digit0 => 0x30,
            HotkeyKey::Digit1 => 0x31,
            HotkeyKey::Digit2 => 0x32,
            HotkeyKey::Digit3 => 0x33,
            HotkeyKey::Digit4 => 0x34,
            HotkeyKey::Digit5 => 0x35,
            HotkeyKey::Digit6 => 0x36,
            HotkeyKey::Digit7 => 0x37,
            HotkeyKey::Digit8 => 0x38,
            HotkeyKey::Digit9 => 0x39,
        }
    }

    /// Клавиша enigo для отправки нажатия (чистое отображение).
    pub fn to_enigo(self) -> enigo::Key {
        match self {
            HotkeyKey::Tab => enigo::Key::Tab,
            HotkeyKey::Enter => enigo::Key::Return,
            HotkeyKey::Escape => enigo::Key::Escape,
            HotkeyKey::Backspace => enigo::Key::Backspace,
            HotkeyKey::Delete => enigo::Key::Delete,
            HotkeyKey::Space => enigo::Key::Space,
            HotkeyKey::Left => enigo::Key::LeftArrow,
            HotkeyKey::Right => enigo::Key::RightArrow,
            HotkeyKey::Up => enigo::Key::UpArrow,
            HotkeyKey::Down => enigo::Key::DownArrow,
            HotkeyKey::Home => enigo::Key::Home,
            HotkeyKey::End => enigo::Key::End,
            HotkeyKey::PageUp => enigo::Key::PageUp,
            HotkeyKey::PageDown => enigo::Key::PageDown,
            HotkeyKey::Insert => enigo::Key::Insert,
            // PrintScreen — именно Snapshot (VK 0x2C); Key::Print — устаревший VK_PRINT.
            HotkeyKey::PrintScreen => enigo::Key::Snapshot,
            HotkeyKey::Pause => enigo::Key::Pause,
            HotkeyKey::CapsLock => enigo::Key::CapsLock,
            HotkeyKey::VolumeMute => enigo::Key::VolumeMute,
            HotkeyKey::VolumeDown => enigo::Key::VolumeDown,
            HotkeyKey::VolumeUp => enigo::Key::VolumeUp,
            HotkeyKey::MediaNextTrack => enigo::Key::MediaNextTrack,
            HotkeyKey::MediaPrevTrack => enigo::Key::MediaPrevTrack,
            HotkeyKey::MediaPlayPause => enigo::Key::MediaPlayPause,
            HotkeyKey::MediaStop => enigo::Key::MediaStop,
            HotkeyKey::A => enigo::Key::A,
            HotkeyKey::B => enigo::Key::B,
            HotkeyKey::C => enigo::Key::C,
            HotkeyKey::D => enigo::Key::D,
            HotkeyKey::E => enigo::Key::E,
            HotkeyKey::F => enigo::Key::F,
            HotkeyKey::G => enigo::Key::G,
            HotkeyKey::H => enigo::Key::H,
            HotkeyKey::I => enigo::Key::I,
            HotkeyKey::J => enigo::Key::J,
            HotkeyKey::K => enigo::Key::K,
            HotkeyKey::L => enigo::Key::L,
            HotkeyKey::M => enigo::Key::M,
            HotkeyKey::N => enigo::Key::N,
            HotkeyKey::O => enigo::Key::O,
            HotkeyKey::P => enigo::Key::P,
            HotkeyKey::Q => enigo::Key::Q,
            HotkeyKey::R => enigo::Key::R,
            HotkeyKey::S => enigo::Key::S,
            HotkeyKey::T => enigo::Key::T,
            HotkeyKey::U => enigo::Key::U,
            HotkeyKey::V => enigo::Key::V,
            HotkeyKey::W => enigo::Key::W,
            HotkeyKey::X => enigo::Key::X,
            HotkeyKey::Y => enigo::Key::Y,
            HotkeyKey::Z => enigo::Key::Z,
            HotkeyKey::F1 => enigo::Key::F1,
            HotkeyKey::F2 => enigo::Key::F2,
            HotkeyKey::F3 => enigo::Key::F3,
            HotkeyKey::F4 => enigo::Key::F4,
            HotkeyKey::F5 => enigo::Key::F5,
            HotkeyKey::F6 => enigo::Key::F6,
            HotkeyKey::F7 => enigo::Key::F7,
            HotkeyKey::F8 => enigo::Key::F8,
            HotkeyKey::F9 => enigo::Key::F9,
            HotkeyKey::F10 => enigo::Key::F10,
            HotkeyKey::F11 => enigo::Key::F11,
            HotkeyKey::F12 => enigo::Key::F12,
            HotkeyKey::Digit0 => enigo::Key::Num0,
            HotkeyKey::Digit1 => enigo::Key::Num1,
            HotkeyKey::Digit2 => enigo::Key::Num2,
            HotkeyKey::Digit3 => enigo::Key::Num3,
            HotkeyKey::Digit4 => enigo::Key::Num4,
            HotkeyKey::Digit5 => enigo::Key::Num5,
            HotkeyKey::Digit6 => enigo::Key::Num6,
            HotkeyKey::Digit7 => enigo::Key::Num7,
            HotkeyKey::Digit8 => enigo::Key::Num8,
            HotkeyKey::Digit9 => enigo::Key::Num9,
        }
    }
}

/// Метка сочетания для предпросмотра и журнала: `Ctrl+Shift+S`.
pub fn hotkey_label(modifiers: &[Modifier], key: HotkeyKey) -> String {
    let mut parts: Vec<&str> = modifiers.iter().map(|modifier| modifier.title()).collect();
    parts.push(key.title());
    parts.join("+")
}

/// Проверка списка модификаторов: не больше трёх и без дублей.
fn validate_modifiers(modifiers: &[Modifier]) -> Option<String> {
    if modifiers.len() > 3 {
        return Some(format!(
            "модификаторов больше трёх (получено {})",
            modifiers.len()
        ));
    }
    let mut seen = std::collections::HashSet::new();
    for modifier in modifiers {
        if !seen.insert(*modifier) {
            return Some(format!("повторяющийся модификатор: {}", modifier.title()));
        }
    }
    None
}

/// Клавиша внутри шага последовательности.
///
/// Набор вариантов совпадает с [`HotkeyKey`]: псевдоним сохраняет совместимость
/// JSON — `"key": "tab"` и `"key": "enter"` читаются как раньше.
pub type StepKey = HotkeyKey;

/// Один шаг последовательности: вставка текста или нажатие клавиши.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Step {
    /// Текст (поддерживает подстановки %DATE%, %TIME%, %CLIPBOARD%).
    Text { value: String },
    /// Спецсимвол.
    SpecialChar { value: String },
    /// Дата/время по формату.
    DateTime { format: String },
    /// Нажатие клавиши (Tab, Enter, буква и т.п.).
    Key { key: StepKey },
    /// Сочетание клавиш с модификаторами (например, Ctrl+C).
    Hotkey {
        #[serde(default)]
        modifiers: Vec<Modifier>,
        key: HotkeyKey,
    },
    /// Пауза в миллисекундах.
    Delay { ms: u64 },
}

impl Step {
    /// Короткое описание для консоли и предпросмотра в GUI.
    pub fn describe(&self) -> String {
        match self {
            Step::Text { value } => format!("текст: {}", truncate(value, 40)),
            Step::SpecialChar { value } => format!("символ {value}"),
            Step::DateTime { format } => format!("дата/время: {format}"),
            Step::Key { key } => format!("клавиша {}", key.title()),
            Step::Hotkey { modifiers, key } => {
                format!("сочетание: {}", hotkey_label(modifiers, *key))
            }
            Step::Delay { ms } => format!("пауза {ms} мс"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Remapping {
    #[serde(rename = "text")]
    Text { value: String },

    #[serde(rename = "special_char")]
    SpecialChar {
        value: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },

    #[serde(rename = "datetime")]
    DateTime { format: String },

    #[serde(rename = "hotkey")]
    Hotkey {
        #[serde(default)]
        modifiers: Vec<Modifier>,
        key: HotkeyKey,
    },

    #[serde(rename = "sequence")]
    Sequence { steps: Vec<Step> },

    #[serde(rename = "launch")]
    Launch {
        /// Путь к программе, файлу, папке или URL.
        path: String,
        /// Аргументы командной строки (необязательно).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        args: Option<String>,
        /// Рабочий каталог (необязательно).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        working_dir: Option<String>,
    },
}

impl Remapping {
    /// Короткое описание для вывода в консоль.
    pub fn describe(&self) -> String {
        match self {
            Remapping::Text { value } => {
                let lines = value.lines().count();
                if lines <= 1 {
                    format!("текст: {}", truncate(value, 60))
                } else {
                    format!("текст (строк: {lines})")
                }
            }
            Remapping::SpecialChar { value, label } => match label {
                Some(l) if !l.is_empty() => format!("символ {value} ({l})"),
                _ => format!("символ {value}"),
            },
            Remapping::DateTime { format } => format!("дата/время: {format}"),
            Remapping::Hotkey { modifiers, key } => {
                format!("сочетание клавиш: {}", hotkey_label(modifiers, *key))
            }
            Remapping::Sequence { steps } => {
                format!("последовательность (шагов: {})", steps.len())
            }
            Remapping::Launch { path, .. } => format!("запуск: {}", truncate(path, 60)),
        }
    }
}

/// Дополнительное сочетание клавиш (за пределами F1–F12) и его действие.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtraRemapping {
    /// Сочетание, например `Ctrl+Alt+K` (разбирается `hotkey::parse_hotkey`).
    pub keys: String,
    /// Действие, выполняемое при нажатии сочетания.
    pub remapping: Remapping,
}

#[derive(serde::Deserialize)]
struct VersionProbe {
    version: u64,
}

/// Текст ошибки, если в JSON указана версия новее поддерживаемой.
/// Остальные случаи (нет поля, не число, битый JSON) — `None`.
fn future_version_error(text: &str) -> Option<String> {
    let probe: VersionProbe = serde_json::from_str(text).ok()?;
    (probe.version > CONFIG_VERSION as u64).then(|| {
        format!(
            "неподдерживаемая версия конфигурации: {} (ожидается {CONFIG_VERSION})",
            probe.version
        )
    })
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}

/// Максимальная допустимая пауза в шаге последовательности.
pub const MAX_DELAY_MS: u64 = 10_000;

/// Максимальная пауза перед вставкой (`settings.pre_insert_delay_ms`).
pub const MAX_PRE_INSERT_DELAY_MS: u64 = 5_000;

fn validate_step(
    prefix: &str,
    index: usize,
    step: &Step,
    now: &chrono::DateTime<chrono::Local>,
) -> Option<ConfigIssue> {
    let issue = |text: String| ConfigIssue::from_text(&format!("{prefix}: {text}"));
    match step {
        Step::Text { value } => {
            if value.is_empty() {
                return Some(issue(format!(
                    "шаг {index} последовательности — пустой текст"
                )));
            }
        }
        Step::SpecialChar { value } => {
            if value.is_empty() {
                return Some(issue(format!(
                    "шаг {index} последовательности — пустой символ"
                )));
            }
        }
        Step::DateTime { format } => {
            if format.trim().is_empty() {
                return Some(issue(format!(
                    "шаг {index} последовательности — пустой формат даты/времени"
                )));
            }
            if let Err(e) = datetime::render_datetime(format, now) {
                return Some(issue(format!(
                    "шаг {index}: неверный формат даты/времени {format:?}: {e}"
                )));
            }
        }
        Step::Key { .. } => {}
        Step::Hotkey { modifiers, .. } => {
            if let Some(text) = validate_modifiers(modifiers) {
                return Some(issue(format!("шаг {index}: {text}")));
            }
        }
        Step::Delay { ms } => {
            if *ms > MAX_DELAY_MS {
                return Some(issue(format!(
                    "шаг {index}: пауза {ms} мс превышает максимум {MAX_DELAY_MS} мс"
                )));
            }
        }
    }
    None
}

/// Проверка действия назначения: `prefix` — путь ошибки (`F1` или
/// `extra_remappings[0].remapping`). Тексты совпадают с прежней inline-
/// проверкой в `validate_all`.
fn validate_remapping_actions(
    prefix: &str,
    remapping: &Remapping,
    now: &chrono::DateTime<chrono::Local>,
) -> Vec<ConfigIssue> {
    let mut issues: Vec<ConfigIssue> = Vec::new();
    match remapping {
        Remapping::Text { value } => {
            if value.is_empty() {
                issues.push(ConfigIssue::from_text(&format!(
                    "{prefix}: текст не может быть пустым"
                )));
            }
        }
        Remapping::SpecialChar { value, .. } => {
            if value.is_empty() {
                issues.push(ConfigIssue::from_text(&format!(
                    "{prefix}: символ не может быть пустым"
                )));
            }
        }
        Remapping::DateTime { format } => {
            if format.trim().is_empty() {
                issues.push(ConfigIssue::from_text(&format!(
                    "{prefix}: формат даты/времени не может быть пустым"
                )));
            } else if let Err(e) = datetime::render_datetime(format, now) {
                issues.push(ConfigIssue::from_text(&format!(
                    "{prefix}: неверный формат даты/времени {format:?}: {e}"
                )));
            }
        }
        Remapping::Hotkey { modifiers, .. } => {
            if let Some(text) = validate_modifiers(modifiers) {
                issues.push(ConfigIssue::from_text(&format!("{prefix}: {text}")));
            }
        }
        Remapping::Sequence { steps } => {
            if steps.is_empty() {
                issues.push(ConfigIssue::from_text(&format!(
                    "{prefix}: последовательность не может быть пустой"
                )));
            }
            for (i, step) in steps.iter().enumerate() {
                if let Some(issue) = validate_step(prefix, i, step, now) {
                    issues.push(issue);
                }
            }
        }
        Remapping::Launch {
            path,
            args,
            working_dir,
        } => {
            if path.trim().is_empty() {
                issues.push(ConfigIssue::from_text(&format!(
                    "{prefix}: путь запуска не может быть пустым"
                )));
            }
            if path.contains('\0') {
                issues.push(ConfigIssue::from_text(&format!(
                    "{prefix}: путь запуска содержит недопустимый символ NUL"
                )));
            }
            if args.as_deref().is_some_and(|a| a.contains('\0')) {
                issues.push(ConfigIssue::from_text(&format!(
                    "{prefix}: аргументы запуска содержат недопустимый символ NUL"
                )));
            }
            if working_dir.as_deref().is_some_and(|d| d.contains('\0')) {
                issues.push(ConfigIssue::from_text(&format!(
                    "{prefix}: рабочий каталог запуска содержит недопустимый символ NUL"
                )));
            }
        }
    }
    issues
}

/// Строка автозамены: при вводе триггера и разделителя (пробел, знак
/// препинания, Enter) триггер заменяется на значение.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hotstring {
    /// Триггер, например `;договор`. Пробелы внутри не допускаются.
    pub trigger: String,
    /// Текст, который вставится вместо триггера.
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetProcess {
    /// Имя процесса, например `notepad.exe`. Сравнение без учёта регистра.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,

    /// Полный путь к исполняемому файлу.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,

    /// Регулярное выражение к заголовку окна.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_regex: Option<String>,
}

impl TargetProcess {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: Some(name.into()),
            path: None,
            title_regex: None,
        }
    }

    /// Фильтр без единого заполненного поля совпал бы с любым процессом.
    pub fn is_empty(&self) -> bool {
        Self::field_is_empty(&self.name)
            && Self::field_is_empty(&self.path)
            && Self::field_is_empty(&self.title_regex)
    }

    fn field_is_empty(field: &Option<String>) -> bool {
        field.as_deref().map(str::trim).unwrap_or("").is_empty()
    }

    /// Нормализует поля перед сохранением: trim и пустые значения → None.
    // Вызывается только сохранением GUI-редактора.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub fn normalize(&mut self) {
        fn clean(value: &Option<String>) -> Option<String> {
            value
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        }
        self.name = clean(&self.name);
        self.path = clean(&self.path);
        self.title_regex = clean(&self.title_regex);
    }

    /// Человекочитаемое описание фильтра.
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if let Some(n) = self
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            parts.push(format!("имя: {n}"));
        }
        if let Some(p) = self
            .path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            parts.push(format!("путь: {p}"));
        }
        if let Some(t) = self
            .title_regex
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            parts.push(format!("заголовок: /{t}/"));
        }
        if parts.is_empty() {
            "пустой фильтр".to_string()
        } else {
            parts.join(", ")
        }
    }
}

/// Правило привязки профиля к приложению: когда активное окно совпадает
/// с `process`, вместо базовой конфигурации загружается профиль `profile`.
/// Правила проверяются по порядку, побеждает первое совпавшее.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileRule {
    pub process: TargetProcess,
    pub profile: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub log_level: String,
    pub reload_config_on_change: bool,
    pub exclude_own_process: bool,
    /// Задержка между символами при вставке текста, в миллисекундах.
    /// 0 — без задержки (максимальная скорость).
    pub typing_delay_ms: u64,
    /// Формат даты для подстановки `%DATE%` в текстах и автозамене.
    pub date_format: String,
    /// Формат времени для подстановки `%TIME%` в текстах и автозамене.
    pub time_format: String,
    /// Тема оформления GUI-редактора.
    pub theme: Theme,
    /// Горячая клавиша переключения перехвата, например `Ctrl+Shift+F12`.
    #[serde(default = "default_toggle_hotkey")]
    pub toggle_hotkey: String,
    /// Не повторять вставку при удержании клавиши.
    #[serde(default = "default_true")]
    pub ignore_repeat: bool,
    /// Клавиши, исключённые из перехвата (назначение сохраняется).
    pub disabled_keys: Vec<KeyId>,
    /// Пауза перед вставкой в мс (максимум [`MAX_PRE_INSERT_DELAY_MS`]).
    pub pre_insert_delay_ms: u64,
    /// Показывать уведомление при переключении перехвата из трея.
    #[serde(default = "default_true")]
    pub tray_notifications: bool,
    /// Привязка профилей к приложениям: перехват сам переключает
    /// конфигурацию при смене активного окна.
    #[serde(default)]
    pub profile_rules: Vec<ProfileRule>,
}

fn default_toggle_hotkey() -> String {
    crate::hotkey::DEFAULT_TOGGLE_HOTKEY.to_string()
}

fn default_true() -> bool {
    true
}

/// Вариант темы GUI-редактора.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Как в системных настройках Windows.
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    #[cfg(feature = "gui")]
    pub const ALL: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];

    #[cfg(feature = "gui")]
    pub fn title(self) -> &'static str {
        match self {
            Theme::System => "Как в Windows",
            Theme::Light => "Светлая",
            Theme::Dark => "Тёмная",
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            log_level: "info".to_string(),
            reload_config_on_change: false,
            exclude_own_process: true,
            typing_delay_ms: 0,
            date_format: "%d.%m.%Y".to_string(),
            time_format: "%H:%M".to_string(),
            theme: Theme::default(),
            toggle_hotkey: crate::hotkey::DEFAULT_TOGGLE_HOTKEY.to_string(),
            ignore_repeat: true,
            disabled_keys: Vec::new(),
            pre_insert_delay_ms: 0,
            tray_notifications: true,
            profile_rules: Vec::new(),
        }
    }
}

impl Settings {
    pub const LEVELS: [&'static str; 5] = ["error", "warn", "info", "debug", "trace"];

    pub fn is_valid_level(level: &str) -> bool {
        Settings::LEVELS.contains(&level.trim().to_ascii_lowercase().as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub version: u32,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub target_processes: Vec<TargetProcess>,
    /// Процессы, в которых перехват и автозамена запрещены, даже если
    /// процесс одновременно есть в `target_processes`.
    #[serde(default)]
    pub excluded_processes: Vec<TargetProcess>,
    #[serde(default)]
    pub remappings: BTreeMap<KeyId, Remapping>,
    #[serde(default)]
    pub hotstrings: Vec<Hotstring>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_remappings: Vec<ExtraRemapping>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            settings: Settings::default(),
            target_processes: Vec::new(),
            excluded_processes: Vec::new(),
            remappings: BTreeMap::new(),
            hotstrings: Vec::new(),
            extra_remappings: Vec::new(),
        }
    }
}

/// Одна проблема конфигурации: где (префикс до двоеточия) и что (описание).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigIssue {
    pub path: String,
    pub message: String,
}

impl ConfigIssue {
    fn from_text(text: &str) -> Self {
        match text.split_once(':') {
            Some((path, message)) => Self {
                path: path.to_string(),
                message: message.trim_start().to_string(),
            },
            None => Self {
                path: String::new(),
                message: text.to_string(),
            },
        }
    }

    /// Полное сообщение в том же виде, что и старое `bail!`.
    pub fn full_text(&self) -> String {
        if self.path.is_empty() {
            self.message.clone()
        } else {
            format!("{}: {}", self.path, self.message)
        }
    }
}

impl Config {
    /// Разбирает JSON конфигурации и применяет миграции схемы в памяти.
    /// v1 и v2 → v3: поднимает версию до текущей (новые поля получают
    /// значения по умолчанию через `#[serde(default)]`). Версии 0 и больше
    /// текущей не трогает — их отклонит `validate_all`; будущие версии
    /// отсекает `future_version_error` ещё до десериализации.
    pub fn from_json_str(text: &str) -> Result<Config, serde_json::Error> {
        let mut config: Config = serde_json::from_str(text)?;
        if config.version == 1 || config.version == 2 {
            config.version = CONFIG_VERSION;
        }
        Ok(config)
    }

    pub fn validate(&self) -> Result<()> {
        if let Some(issue) = self.validate_all().into_iter().next() {
            bail!("{}", issue.full_text());
        }
        Ok(())
    }

    /// Все проблемы конфигурации сразу. Порядок проверок:
    /// версия → целевые процессы → исключённые → profile_rules → назначения
    /// клавиш → автозамена → toggle_hotkey → дополнительные сочетания → задержка.
    pub fn validate_all(&self) -> Vec<ConfigIssue> {
        let mut issues: Vec<ConfigIssue> = Vec::new();

        if self.version != CONFIG_VERSION {
            issues.push(ConfigIssue::from_text(&format!(
                "неподдерживаемая версия конфигурации: {} (ожидается {CONFIG_VERSION})",
                self.version
            )));
        }

        for (i, filter) in self.target_processes.iter().enumerate() {
            if filter.is_empty() {
                issues.push(ConfigIssue::from_text(&format!(
                    "target_processes[{i}]: фильтр пуст, укажите name, path или title_regex"
                )));
            }
            if let Some(pattern) = filter
                .title_regex
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if let Err(e) = regex::Regex::new(pattern) {
                    issues.push(ConfigIssue::from_text(&format!(
                        "target_processes[{i}]: неверное title_regex {pattern:?}: {e}"
                    )));
                }
            }
        }

        for (i, filter) in self.excluded_processes.iter().enumerate() {
            if filter.is_empty() {
                issues.push(ConfigIssue::from_text(&format!(
                    "excluded_processes[{i}]: фильтр пуст, укажите name, path или title_regex"
                )));
            }
            if let Some(pattern) = filter
                .title_regex
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if let Err(e) = regex::Regex::new(pattern) {
                    issues.push(ConfigIssue::from_text(&format!(
                        "excluded_processes[{i}]: неверное title_regex {pattern:?}: {e}"
                    )));
                }
            }
        }

        for (i, rule) in self.settings.profile_rules.iter().enumerate() {
            if rule.process.is_empty() {
                issues.push(ConfigIssue::from_text(&format!(
                    "profile_rules[{i}].process: фильтр пуст, укажите name, path или title_regex"
                )));
            }
            if let Some(pattern) = rule
                .process
                .title_regex
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if let Err(e) = regex::Regex::new(pattern) {
                    issues.push(ConfigIssue::from_text(&format!(
                        "profile_rules[{i}].process: неверное title_regex {pattern:?}: {e}"
                    )));
                }
            }
            if let Err(err) = validate_profile_name(&rule.profile) {
                issues.push(ConfigIssue::from_text(&format!(
                    "profile_rules[{i}].profile: {err}"
                )));
            }
        }

        let now = chrono::Local::now();
        for (key, remapping) in &self.remappings {
            issues.extend(validate_remapping_actions(
                &key.to_string(),
                remapping,
                &now,
            ));
        }

        let mut seen_triggers: std::collections::BTreeSet<String> =
            std::collections::BTreeSet::new();
        for (i, hotstring) in self.hotstrings.iter().enumerate() {
            let trigger = hotstring.trigger.trim();
            if trigger.is_empty() {
                issues.push(ConfigIssue::from_text(&format!(
                    "hotstrings[{i}]: триггер не может быть пустым"
                )));
            } else if trigger.chars().any(char::is_whitespace) {
                issues.push(ConfigIssue::from_text(&format!(
                    "hotstrings[{i}]: триггер не должен содержать пробелы: {trigger:?}"
                )));
            }
            if hotstring.value.trim().is_empty() {
                issues.push(ConfigIssue::from_text(&format!(
                    "hotstrings[{i}]: значение автозамены не может быть пустым"
                )));
            }
            if !trigger.is_empty() && !seen_triggers.insert(trigger.to_lowercase()) {
                issues.push(ConfigIssue::from_text(&format!(
                    "hotstrings[{i}]: повторяющийся триггер {trigger:?}"
                )));
            }
        }

        match crate::hotkey::parse_hotkey(&self.settings.toggle_hotkey) {
            Ok(spec) => {
                if let Err(err) = crate::hotkey::validate_toggle_hotkey(&spec) {
                    issues.push(ConfigIssue::from_text(&format!(
                        "settings.toggle_hotkey: {err}"
                    )));
                }
            }
            Err(err) => {
                issues.push(ConfigIssue::from_text(&format!(
                    "settings.toggle_hotkey: {err}"
                )));
            }
        }

        for i in 0..self.extra_remappings.len() {
            if let Some(err) = self.extra_trigger_error(i) {
                issues.push(ConfigIssue::from_text(&format!(
                    "extra_remappings[{i}].keys: {err}"
                )));
            }
            issues.extend(validate_remapping_actions(
                &format!("extra_remappings[{i}].remapping"),
                &self.extra_remappings[i].remapping,
                &now,
            ));
        }

        if self.settings.pre_insert_delay_ms > MAX_PRE_INSERT_DELAY_MS {
            issues.push(ConfigIssue::from_text(&format!(
                "settings.pre_insert_delay_ms: задержка {} мс превышает максимум {MAX_PRE_INSERT_DELAY_MS} мс",
                self.settings.pre_insert_delay_ms
            )));
        }

        issues
    }

    /// Ошибка сочетания строки `extra_remappings[index]` без префикса пути.
    /// `None` — сочетание корректно.
    pub fn extra_trigger_error(&self, index: usize) -> Option<String> {
        let item = self.extra_remappings.get(index)?;
        let spec = match crate::hotkey::parse_hotkey(&item.keys) {
            Ok(spec) => spec,
            Err(err) => return Some(err.to_string()),
        };
        if let Err(err) = crate::hotkey::validate_extra_trigger(&spec) {
            return Some(err);
        }
        let canonical = spec.canonical_label();
        // Дубль: ошибку сообщает только строка с большим индексом — на пару
        // приходится ровно одна ошибка.
        for (j, other) in self.extra_remappings.iter().enumerate() {
            if j >= index {
                continue;
            }
            if let Ok(other_spec) = crate::hotkey::parse_hotkey(&other.keys) {
                if other_spec.canonical_label() == canonical {
                    return Some(format!(
                        "повторяющееся сочетание {canonical:?} (уже задано в extra_remappings[{j}])"
                    ));
                }
            }
        }
        if let Ok(toggle) = crate::hotkey::parse_hotkey(&self.settings.toggle_hotkey) {
            if toggle.canonical_label() == canonical {
                return Some(format!(
                    "сочетание {canonical:?} уже используется как горячая клавиша переключения (settings.toggle_hotkey)"
                ));
            }
        }
        None
    }

    /// Путь к конфигурационному файлу по умолчанию.
    ///
    /// Рядом с исполняемым файлом, если каталог доступен для записи,
    /// иначе в `%APPDATA%\KeyRemapper\config.json`.
    pub fn default_path() -> PathBuf {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if is_writable_dir(dir) {
                    return dir.join(CONFIG_FILE_NAME);
                }
            }
        }
        appdata_config_path()
    }

    /// Путь к файлу профиля с указанным именем.
    ///
    /// Профили лежат в том же каталоге, что и основной конфиг:
    /// `config-<name>.json` рядом с `config.json`.
    pub fn profile_path(name: &str) -> PathBuf {
        let default = Config::default_path();
        Self::profile_path_near(&default, name)
    }

    /// Путь к профилю рядом с указанным файлом конфигурации.
    pub fn profile_path_near(config_path: &Path, name: &str) -> PathBuf {
        let dir = config_path.parent().unwrap_or(Path::new("."));
        dir.join(format!("{PROFILE_PREFIX}{name}{PROFILE_SUFFIX}"))
    }

    /// Список имён всех профилей в каталоге основного конфига.
    pub fn list_profiles() -> Vec<String> {
        let default = Config::default_path();
        Self::list_profiles_near(&default)
    }

    /// Имена профилей рядом с указанным файлом конфигурации.
    pub fn list_profiles_near(config_path: &Path) -> Vec<String> {
        let Some(dir) = config_path.parent() else {
            return Vec::new();
        };
        let Ok(entries) = fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().to_string();
                name.strip_prefix(PROFILE_PREFIX)
                    .and_then(|s| s.strip_suffix(PROFILE_SUFFIX))
                    .map(String::from)
            })
            .collect();
        names.sort();
        names
    }

    pub fn load(path: &Path) -> Result<Config> {
        match Config::load_with_outcome(path)? {
            LoadOutcome::Loaded(config) => Ok(config),
            LoadOutcome::Missing => {
                let config = Config::default();
                config.validate()?;
                Config::save_atomic(path, &config).with_context(|| {
                    format!("не удалось создать конфигурацию {}", path.display())
                })?;
                log::info!("создан новый файл конфигурации: {}", path.display());
                Ok(config)
            }
            LoadOutcome::Invalid { error } => {
                Err(anyhow!("файл конфигурации не прошёл проверку: {error}"))
            }
            LoadOutcome::Corrupted { error, backup } => {
                let mut message = format!("файл конфигурации повреждён: {error}");
                match backup {
                    Some(path) => {
                        message
                            .push_str(&format!("\nРезервная копия сохранена: {}", path.display()));
                    }
                    None => message.push_str("\nРезервную копию создать не удалось."),
                }
                Err(anyhow!(message))
            }
        }
    }

    /// Читает конфигурацию без побочных эффектов: файл не переименовывается,
    /// `.bak` и каталоги не создаются. Классификация та же, что у
    /// `load_with_outcome`, но `Corrupted` возвращается с `backup: None`.
    pub fn inspect_file(path: &Path) -> Result<LoadOutcome> {
        let raw = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Ok(LoadOutcome::Missing)
            }
            Err(err) => return Err(anyhow!("не удалось прочитать {}: {err}", path.display())),
        };
        let text = strip_bom(&raw);

        if text.trim().is_empty() {
            return Ok(LoadOutcome::Corrupted {
                error: "файл пуст".to_string(),
                backup: None,
            });
        }

        // Файл будущей версии: отклоняем до десериализации —
        // неизвестные поля/варианты не должны приводить к «Corrupted».
        if let Some(error) = future_version_error(text) {
            return Ok(LoadOutcome::Invalid { error });
        }

        match Config::from_json_str(text) {
            Ok(config) => match config.validate() {
                Ok(()) => Ok(LoadOutcome::Loaded(config)),
                // Валидный JSON, но конфиг не прошёл проверку: это не «повреждение» —
                // файл не трогаем.
                Err(err) => Ok(LoadOutcome::Invalid {
                    error: err.to_string(),
                }),
            },
            Err(err) => Ok(LoadOutcome::Corrupted {
                error: err.to_string(),
                backup: None,
            }),
        }
    }

    pub fn load_with_outcome(path: &Path) -> Result<LoadOutcome> {
        match Config::inspect_file(path)? {
            // При обычном чтении повреждённый файл переименовывается в .bak;
            // диагностика (`inspect_file`) этого не делает.
            LoadOutcome::Corrupted { error, .. } => {
                let backup = backup_corrupted_file(path);
                Ok(LoadOutcome::Corrupted { error, backup })
            }
            other => Ok(other),
        }
    }

    /// Количество резервных копий этого файла в `<каталог>/backups`
    /// (`<stem>-ГГГГММДД-ЧЧММСС[_N].json`). Копии других stem не считаются;
    /// если каталога нет или его не удалось прочитать — 0.
    pub(crate) fn backup_count_for(path: &Path) -> usize {
        let dir = backup_dir_for(path);
        let Ok(entries) = fs::read_dir(dir) else {
            return 0;
        };
        let stem = backup_stem(path);
        entries
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().to_str().map(String::from))
            .filter(|name| parse_backup_name(name, &stem).is_some())
            .count()
    }

    /// Атомарная запись: резервная копия существующего файла в
    /// `backups/`, затем временный файл, затем переименование. Для нового
    /// файла бэкап не создаётся; если копию создать не удалось, сохранение
    /// отменяется и старый файл остаётся нетронутым.
    pub fn save_atomic(path: &Path, config: &Config) -> Result<()> {
        backup_before_overwrite(path)?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("не удалось создать каталог {}", parent.display()))?;
            }
        }

        let json = serde_json::to_string_pretty(config)
            .context("не удалось сериализовать конфигурацию в JSON")?;

        let mut tmp_name = OsString::from(path.as_os_str());
        tmp_name.push(".tmp");
        let tmp_path = PathBuf::from(tmp_name);

        let mut file = File::create(&tmp_path)
            .with_context(|| format!("не удалось создать временный файл {}", tmp_path.display()))?;
        file.write_all(json.as_bytes())
            .with_context(|| format!("не удалось записать {}", tmp_path.display()))?;
        file.write_all(b"\n")
            .context("не удалось завершить запись файла")?;
        file.sync_all()
            .context("не удалось сбросить данные файла на диск")?;
        drop(file);

        if fs::rename(&tmp_path, path).is_err() {
            // На Windows переименование поверх существующего файла может не сработать.
            let _ = fs::remove_file(path);
            fs::rename(&tmp_path, path)
                .with_context(|| format!("не удалось заменить файл {}", path.display()))?;
        }

        log::debug!("конфигурация сохранена: {}", path.display());
        Ok(())
    }

    pub fn is_global(&self) -> bool {
        self.target_processes.is_empty()
    }
}

/// Включена ли клавиша: не входит ли она в список отключённых.
/// Чистая проверка — используется в `hook::resolve_action` и в GUI.
pub fn is_key_enabled(key: KeyId, disabled: &[KeyId]) -> bool {
    !disabled.contains(&key)
}

/// Символы, запрещённые в именах файлов Windows.
const FORBIDDEN_NAME_CHARS: &str = "\\/:*?\"<>|";

/// Проверяет имя профиля: непустое, до 40 символов, без запрещённых
/// символов, без пробелов по краям, не «.» и не «..».
/// Возвращает описание ошибки на русском или `Ok(())`.
pub fn validate_profile_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("имя профиля не может быть пустым".to_string());
    }
    if name != name.trim() {
        return Err("имя профиля не должно начинаться или заканчиваться пробелом".to_string());
    }
    if name.chars().count() > 40 {
        return Err("имя профиля слишком длинное (не более 40 символов)".to_string());
    }
    if name == "." || name == ".." {
        return Err("имя профиля не может быть «.» или «..»".to_string());
    }
    if name.chars().any(|c| FORBIDDEN_NAME_CHARS.contains(c)) {
        return Err("имя профиля не должно содержать \\ / : * ? \" < > |".to_string());
    }
    Ok(())
}

#[allow(clippy::large_enum_variant)]
pub enum LoadOutcome {
    Loaded(Config),
    Missing,
    /// JSON прочитан, но конфигурация не прошла валидацию.
    /// Файл НЕ переименовывается и НЕ изменяется.
    Invalid {
        error: String,
    },
    Corrupted {
        error: String,
        backup: Option<PathBuf>,
    },
}

/// Убирает BOM в начале файла: некоторые редакторы сохраняют UTF-8
/// с меткой порядка байтов, а serde_json на неё ругается.
fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{FEFF}').unwrap_or(text)
}

/// Каталог резервных копий рядом с файлом: `<родитель>/backups`.
fn backup_dir_for(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or(Path::new("."));
    parent.join(BACKUP_DIR_NAME)
}

/// Имя файла без расширения для копии: `config` вместо `config.json`.
fn backup_stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "config".to_string())
}

/// Сохраняет копию существующего файла в
/// `<каталог>/backups/<stem>-ГГГГММДД-ЧЧММСС.json` и оставляет не больше
/// BACKUP_KEEP последних копий для этого stem. Несуществующий файл —
/// `Ok(None)`, каталог `backups` не создаётся.
pub fn backup_before_overwrite(path: &Path) -> Result<Option<PathBuf>> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    backup_before_overwrite_with_stamp(path, &stamp)
}

/// То же с явной меткой времени — для тестов.
pub(crate) fn backup_before_overwrite_with_stamp(
    path: &Path,
    stamp: &str,
) -> Result<Option<PathBuf>> {
    if !path.exists() {
        return Ok(None);
    }
    let dir = backup_dir_for(path);
    fs::create_dir_all(&dir).with_context(|| {
        format!(
            "не удалось создать каталог резервных копий {}",
            dir.display()
        )
    })?;
    let stem = backup_stem(path);
    let backup = unique_backup_path(&dir, &stem, stamp);
    fs::copy(path, &backup).with_context(|| {
        format!(
            "не удалось скопировать {} в {}",
            path.display(),
            backup.display()
        )
    })?;
    rotate_backups(&dir, &stem, &backup);
    log::debug!("резервная копия конфигурации: {}", backup.display());
    Ok(Some(backup))
}

/// Свободное имя копии: при совпадении секунды — суффикс `_2`, `_3`, …
fn unique_backup_path(dir: &Path, stem: &str, stamp: &str) -> PathBuf {
    let first = dir.join(format!("{stem}-{stamp}.json"));
    if !first.exists() {
        return first;
    }
    let mut suffix = 2;
    loop {
        let candidate = dir.join(format!("{stem}-{stamp}_{suffix}.json"));
        if !candidate.exists() {
            return candidate;
        }
        suffix += 1;
    }
}

/// Разбирает имя копии `<stem>-ГГГГММДД-ЧЧММСС[_N].json` в (метку, суффикс).
fn parse_backup_name(name: &str, stem: &str) -> Option<(String, u32)> {
    let rest = name
        .strip_prefix(&format!("{stem}-"))
        .and_then(|r| r.strip_suffix(".json"))?;
    let (body, suffix) = match rest.find('_') {
        Some(pos) => {
            let (b, s) = rest.split_at(pos);
            let s = &s[1..];
            if s.is_empty() || !s.chars().all(|c| c.is_ascii_digit()) {
                (rest, 0)
            } else {
                (b, s.parse().unwrap_or(0))
            }
        }
        None => (rest, 0),
    };
    let (date, time) = body.split_once('-')?;
    if date.len() != 8 || !date.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if time.len() != 6 || !time.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((body.to_string(), suffix))
}

/// Ротация: удаляет самые старые копии этого stem, оставляя BACKUP_KEEP.
/// Fresh-копию не удаляет никогда; ошибки удаления — только в `log::warn!`.
fn rotate_backups(dir: &Path, stem: &str, fresh: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut found: Vec<(String, u32, PathBuf)> = Vec::new();
    for entry in entries.filter_map(|e| e.ok()) {
        let Some(name) = entry.file_name().to_str().map(String::from) else {
            continue;
        };
        if let Some((stamp, suffix)) = parse_backup_name(&name, stem) {
            found.push((stamp, suffix, entry.path()));
        }
    }
    if found.len() <= BACKUP_KEEP {
        return;
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    let excess = found.len() - BACKUP_KEEP;
    for (_, _, path) in found.into_iter().take(excess) {
        if path == fresh {
            continue;
        }
        if let Err(err) = fs::remove_file(&path) {
            log::warn!(
                "не удалось удалить старую резервную копию {}: {err}",
                path.display()
            );
        }
    }
}

fn backup_corrupted_file(path: &Path) -> Option<PathBuf> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let backup = path.with_file_name(format!(
        "{}.{stamp}.bak",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config")
    ));
    match fs::rename(path, &backup) {
        Ok(()) => {
            log::warn!("повреждённый файл сохранён как {}", backup.display());
            Some(backup)
        }
        Err(err) => {
            log::error!(
                "не удалось создать резервную копию {}: {err}",
                path.display()
            );
            None
        }
    }
}

fn appdata_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".to_string()))
        });
    base.join(APP_DIR_NAME)
}

pub fn appdata_config_path() -> PathBuf {
    appdata_dir().join(CONFIG_FILE_NAME)
}

/// Путь к файлу журнала: рядом с исполняемым файлом, иначе в `%APPDATA%`.
///
/// Рядом с exe — чтобы журнал лежал там же, где конфигурация; в `%APPDATA%`
/// он уходит, когда каталог программы недоступен для записи.
pub fn default_log_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if is_writable_dir(dir) {
                return dir.join(LOG_FILE_NAME);
            }
        }
    }
    appdata_dir().join(LOG_FILE_NAME)
}

fn is_writable_dir(dir: &Path) -> bool {
    let probe = dir.join(".keyremapper-write-test");
    match OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repository_example_config_is_valid() {
        let config = Config::from_json_str(include_str!("../config.json")).unwrap();
        assert!(
            config.validate_all().is_empty(),
            "{:?}",
            config.validate_all()
        );
        assert_eq!(config.version, CONFIG_VERSION);
    }

    #[test]
    fn key_ordering_is_natural() {
        let keys = vec![KeyId::F10, KeyId::F2, KeyId::F12, KeyId::F1, KeyId::F11];
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(
            sorted,
            vec![KeyId::F1, KeyId::F2, KeyId::F10, KeyId::F11, KeyId::F12]
        );
    }

    #[test]
    fn keyid_parses_from_string() {
        assert_eq!("F5".parse::<KeyId>().unwrap(), KeyId::F5);
        assert_eq!(" f7 ".parse::<KeyId>().unwrap(), KeyId::F7);
        assert_eq!("9".parse::<KeyId>().unwrap(), KeyId::F9);
        assert!("F13".parse::<KeyId>().is_err());
        assert!("".parse::<KeyId>().is_err());
    }

    #[test]
    fn roundtrip_json() {
        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F5,
            Remapping::Text {
                value: "Первая строка\nВторая строка\nРусский текст".to_string(),
            },
        );
        config.remappings.insert(
            KeyId::F6,
            Remapping::SpecialChar {
                value: "₽".to_string(),
                label: Some("Российский рубль".to_string()),
            },
        );
        config.remappings.insert(
            KeyId::F7,
            Remapping::DateTime {
                format: "%d.%m.%Y %H:%M".to_string(),
            },
        );

        let json = serde_json::to_string_pretty(&config).unwrap();
        let parsed: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, config);
    }

    #[test]
    fn serializes_with_expected_shape() {
        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F2,
            Remapping::SpecialChar {
                value: "₽".to_string(),
                label: None,
            },
        );

        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("\"version\":3"), "{json}");
        // Пустой extra_remappings не записывается.
        assert!(!json.contains("extra_remappings"), "{json}");
        assert!(json.contains("\"type\":\"special_char\""), "{json}");
        assert!(json.contains("\"₽\""), "{json}");
        // label отсутствует, если не задан
        assert!(!json.contains("\"label\""), "{json}");
    }

    #[test]
    fn deserializes_documented_schema() {
        let json = r#"{
            "version": 3,
            "settings": {
                "log_level": "info",
                "reload_config_on_change": false,
                "exclude_own_process": true
            },
            "target_processes": [
                { "name": "notepad.exe", "path": "C:\\Windows\\System32\\notepad.exe", "title_regex": null }
            ],
            "remappings": {
                "F1": { "type": "text", "value": "Первая строка\nВторая строка\nРусский текст" },
                "F2": { "type": "special_char", "value": "₽", "label": "Российский рубль" },
                "F3": { "type": "datetime", "format": "%d.%m.%Y %H:%M" }
            }
        }"#;

        let config: Config = serde_json::from_str(json).unwrap();
        assert_eq!(config.version, 3);
        assert_eq!(config.target_processes.len(), 1);
        assert_eq!(
            config.target_processes[0].name.as_deref(),
            Some("notepad.exe")
        );
        assert!(config.target_processes[0].title_regex.is_none());
        assert_eq!(config.remappings.len(), 3);
        assert!(matches!(
            config.remappings[&KeyId::F1],
            Remapping::Text { .. }
        ));
        assert!(matches!(
            config.remappings[&KeyId::F2],
            Remapping::SpecialChar { .. }
        ));
        assert!(matches!(
            config.remappings[&KeyId::F3],
            Remapping::DateTime { .. }
        ));
        assert!(config.validate().is_ok());
    }

    #[test]
    fn default_settings_are_used_when_missing() {
        let json = r#"{"version": 3}"#;
        let config: Config = serde_json::from_str(json).unwrap();
        assert_eq!(config.settings, Settings::default());
        assert!(config.target_processes.is_empty());
        assert!(config.remappings.is_empty());
    }

    #[test]
    fn validation_rejects_empty_filter() {
        let mut config = Config::default();
        config.target_processes.push(TargetProcess {
            name: None,
            path: None,
            title_regex: None,
        });
        assert!(config.validate().is_err());
    }

    #[test]
    fn target_process_normalize_trims_edges_and_keeps_inner_spaces() {
        let mut filter = TargetProcess {
            name: Some("  notepad.exe ".to_string()),
            path: Some(" C:\\Program Files\\App\\app.exe ".to_string()),
            title_regex: Some("   ".to_string()),
        };
        filter.normalize();
        assert_eq!(filter.name.as_deref(), Some("notepad.exe"));
        // Пробелы внутри пути сохранены — обрезаны только края.
        assert_eq!(
            filter.path.as_deref(),
            Some("C:\\Program Files\\App\\app.exe")
        );
        assert_eq!(filter.title_regex, None);
    }

    #[test]
    fn filter_with_edge_spaces_is_still_treated_as_empty() {
        // До сохранения в полях могут остаться пробелы по краям —
        // is_empty и describe должны считать их пустыми.
        let filter = TargetProcess {
            name: Some("   ".to_string()),
            path: Some("\t".to_string()),
            title_regex: None,
        };
        assert!(filter.is_empty());
        assert_eq!(filter.describe(), "пустой фильтр");
    }

    #[test]
    fn validation_rejects_bad_regex() {
        let mut config = Config::default();
        config.target_processes.push(TargetProcess {
            name: Some("notepad.exe".to_string()),
            path: None,
            title_regex: Some("([unclosed".to_string()),
        });
        let err = config.validate().unwrap_err();
        assert!(err.to_string().contains("title_regex"), "{err}");
    }

    #[test]
    fn validation_rejects_bad_datetime_format() {
        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F1,
            Remapping::DateTime {
                format: "%Q-not-a-format".to_string(),
            },
        );
        assert!(config.validate().is_err());
    }

    #[test]
    fn validation_rejects_unknown_version() {
        let config = Config {
            version: 99,
            ..Config::default()
        };
        assert!(config.validate().is_err());
    }

    #[test]
    fn validation_rejects_empty_text() {
        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F1,
            Remapping::Text {
                value: String::new(),
            },
        );
        assert!(config.validate().is_err());
    }

    #[test]
    fn hotstrings_roundtrip_json() {
        let mut config = Config::default();
        config.hotstrings.push(Hotstring {
            trigger: ";договор".to_string(),
            value: "Здравствуйте!\n\nС уважением".to_string(),
        });

        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("\"hotstrings\""), "{json}");
        let parsed: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, config);
        assert!(parsed.validate().is_ok());
    }

    #[test]
    fn hotstrings_missing_field_is_empty() {
        let config: Config = serde_json::from_str(r#"{"version": 3}"#).unwrap();
        assert!(config.hotstrings.is_empty());
        assert!(config.validate().is_ok());
    }

    #[test]
    fn theme_defaults_to_system_and_roundtrips() {
        let config: Config = serde_json::from_str(r#"{"version": 3}"#).unwrap();
        assert_eq!(config.settings.theme, Theme::System);

        let mut config = Config::default();
        config.settings.theme = Theme::Dark;
        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("\"theme\":\"dark\""), "{json}");
        let loaded: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.settings.theme, Theme::Dark);
        assert!(loaded.validate().is_ok());
    }

    #[test]
    fn sequence_remapping_roundtrip_and_validation() {
        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F3,
            Remapping::Sequence {
                steps: vec![
                    Step::Text {
                        value: "Иван".to_string(),
                    },
                    Step::Key { key: StepKey::Tab },
                    Step::Text {
                        value: "иванов@example.com".to_string(),
                    },
                    Step::Delay { ms: 50 },
                ],
            },
        );
        assert!(config.validate().is_ok());

        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("\"sequence\""), "{json}");
        let parsed: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, config);

        // Пустая последовательность — ошибка.
        config
            .remappings
            .insert(KeyId::F4, Remapping::Sequence { steps: vec![] });
        assert!(config.validate().is_err());

        // Пауза выше максимума — ошибка.
        config.remappings.remove(&KeyId::F4);
        config.remappings.insert(
            KeyId::F4,
            Remapping::Sequence {
                steps: vec![Step::Delay {
                    ms: MAX_DELAY_MS + 1,
                }],
            },
        );
        assert!(config.validate().is_err());
    }

    #[test]
    fn validation_rejects_bad_hotstrings() {
        // Пустой триггер.
        let mut config = Config::default();
        config.hotstrings.push(Hotstring {
            trigger: "  ".to_string(),
            value: "текст".to_string(),
        });
        assert!(config.validate().is_err());

        // Пробел в триггере.
        let mut config = Config::default();
        config.hotstrings.push(Hotstring {
            trigger: ";д говор".to_string(),
            value: "текст".to_string(),
        });
        assert!(config.validate().is_err());

        // Пустое значение.
        let mut config = Config::default();
        config.hotstrings.push(Hotstring {
            trigger: ";д".to_string(),
            value: " ".to_string(),
        });
        assert!(config.validate().is_err());

        // Повторяющийся триггер (регистр не важен).
        let mut config = Config::default();
        config.hotstrings.push(Hotstring {
            trigger: ";Д".to_string(),
            value: "один".to_string(),
        });
        config.hotstrings.push(Hotstring {
            trigger: ";д".to_string(),
            value: "два".to_string(),
        });
        let err = config.validate().unwrap_err();
        assert!(err.to_string().contains("триггер"), "{err}");
    }

    #[test]
    fn validate_all_collects_every_issue() {
        let mut config = Config::default();
        config.target_processes.push(TargetProcess::new(""));
        config.hotstrings.push(Hotstring {
            trigger: String::new(),
            value: "текст".to_string(),
        });

        let issues = config.validate_all();
        assert_eq!(issues.len(), 2, "{issues:?}");
        assert_eq!(issues[0].path, "target_processes[0]");
        assert_eq!(issues[1].path, "hotstrings[0]");
        // validate() возвращает первую проблему тем же текстом.
        let err = config.validate().unwrap_err();
        assert_eq!(err.to_string(), issues[0].full_text(), "{err}");
    }

    #[test]
    fn russian_text_survives_json_roundtrip() {
        let text = "Привет, мир! ЁЖЩЪ — «кавычки» ₽ ₴ ₸";
        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F1,
            Remapping::Text {
                value: text.to_string(),
            },
        );

        let json = serde_json::to_string(&config).unwrap();
        assert!(
            json.contains('₽'),
            "UTF-8 должен сохраняться как есть: {json}"
        );
        let parsed: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(
            parsed.remappings[&KeyId::F1],
            Remapping::Text {
                value: text.to_string()
            }
        );
    }

    #[test]
    fn save_and_load_roundtrip_on_disk() {
        let dir = std::env::temp_dir().join(format!("kr-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.json");

        let mut config = Config::default();
        config
            .target_processes
            .push(TargetProcess::new("notepad.exe"));
        config.remappings.insert(
            KeyId::F5,
            Remapping::Text {
                value: "Русский\nтекст".to_string(),
            },
        );

        Config::save_atomic(&path, &config).unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded, config);

        // Временный файл не остаётся
        assert!(!path.with_file_name("config.json.tmp").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupted_file_is_backed_up() {
        let dir = std::env::temp_dir().join(format!("kr-bad-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(&path, "{ это не JSON").unwrap();

        let result = Config::load(&path);
        assert!(result.is_err());

        let backups: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".bak"))
            .collect();
        assert_eq!(backups.len(), 1, "должна быть создана резервная копия");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_config_is_not_backed_up() {
        let dir = std::env::temp_dir().join(format!("kr-invalid-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        // Валидный JSON, но пустой фильтр — ошибка валидации, а не повреждение.
        let content = "{\n  \"version\": 2,\n  \"target_processes\": [ {} ]\n}\n";
        fs::write(&path, content).unwrap();

        let outcome = Config::load_with_outcome(&path).expect("чтение без ошибок ввода-вывода");
        assert!(matches!(outcome, LoadOutcome::Invalid { .. }));

        // Файл не изменён и не переименован, резервных копий нет.
        assert_eq!(fs::read_to_string(&path).unwrap(), content);
        let backups: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".bak"))
            .collect();
        assert!(backups.is_empty(), "бэкап для невалидного конфига не нужен");

        // Config::load сообщает об ошибке проверки и файл не трогает.
        let err = Config::load(&path).unwrap_err().to_string();
        assert!(err.contains("не прошёл проверку"), "{err}");
        assert_eq!(fs::read_to_string(&path).unwrap(), content);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn accepts_utf8_bom() {
        let dir = std::env::temp_dir().join(format!("kr-bom-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");

        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F1,
            Remapping::Text {
                value: "Русский текст".to_string(),
            },
        );
        let json = serde_json::to_string_pretty(&config).unwrap();

        // BOM + содержимое, как сохраняет некоторые редакторы
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(json.as_bytes());
        fs::write(&path, &bytes).unwrap();

        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded, config);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_writes_utf8_without_bom() {
        let dir = std::env::temp_dir().join(format!("kr-nobom-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.json");

        Config::save_atomic(&path, &Config::default()).unwrap();

        let bytes = fs::read(&path).unwrap();
        assert_eq!(
            &bytes[..1],
            b"{",
            "файл должен начинаться с открывающей скобки, без BOM"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_file_creates_default() {
        let dir = std::env::temp_dir().join(format!("kr-missing-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.json");

        let config = Config::load(&path).unwrap();
        assert_eq!(config, Config::default());
        assert!(path.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn example_json_is_valid() {
        let json = serde_json::to_string_pretty(&Config::default()).unwrap();
        let config: Config = serde_json::from_str(&json).unwrap();
        assert!(config.validate().is_ok());
    }

    #[test]
    fn hotkey_remapping_roundtrip_and_shape() {
        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F7,
            Remapping::Hotkey {
                modifiers: vec![Modifier::Ctrl, Modifier::Shift],
                key: HotkeyKey::S,
            },
        );
        assert!(config.validate().is_ok());

        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("\"type\":\"hotkey\""), "{json}");
        assert!(json.contains("\"ctrl\""), "{json}");
        assert!(json.contains("\"shift\""), "{json}");

        let parsed: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, config);
        assert!(parsed.validate().is_ok());
    }

    #[test]
    fn hotkey_modifiers_default_to_empty() {
        let config: Config = serde_json::from_str(
            r#"{"version":3,"remappings":{"F7":{"type":"hotkey","key":"tab"}}}"#,
        )
        .unwrap();
        match &config.remappings[&KeyId::F7] {
            Remapping::Hotkey { modifiers, key } => {
                assert!(modifiers.is_empty());
                assert_eq!(*key, HotkeyKey::Tab);
            }
            other => panic!("{other:?}"),
        }
        assert!(config.validate().is_ok());
    }

    #[test]
    fn hotkey_validation_rejects_too_many_and_duplicate_modifiers() {
        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F1,
            Remapping::Hotkey {
                modifiers: vec![
                    Modifier::Ctrl,
                    Modifier::Shift,
                    Modifier::Alt,
                    Modifier::Win,
                ],
                key: HotkeyKey::S,
            },
        );
        let err = config.validate().unwrap_err();
        assert!(err.to_string().contains("больше трёх"), "{err}");

        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F1,
            Remapping::Hotkey {
                modifiers: vec![Modifier::Ctrl, Modifier::Ctrl],
                key: HotkeyKey::S,
            },
        );
        let err = config.validate().unwrap_err();
        assert!(
            err.to_string().contains("повторяющийся модификатор"),
            "{err}"
        );

        // Шаг последовательности проверяется так же.
        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F1,
            Remapping::Sequence {
                steps: vec![Step::Hotkey {
                    modifiers: vec![Modifier::Ctrl; 4],
                    key: HotkeyKey::C,
                }],
            },
        );
        assert!(config.validate().is_err());
    }

    #[test]
    fn hotkey_step_roundtrip() {
        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F1,
            Remapping::Sequence {
                steps: vec![
                    Step::Hotkey {
                        modifiers: vec![Modifier::Ctrl],
                        key: HotkeyKey::C,
                    },
                    Step::Key {
                        key: StepKey::Enter,
                    },
                ],
            },
        );
        assert!(config.validate().is_ok());

        let json = serde_json::to_string(&config).unwrap();
        // Старый формат клавиш сохраняется: "key":"enter".
        assert!(json.contains("\"type\":\"key\""), "{json}");
        assert!(json.contains("\"enter\""), "{json}");
        let parsed: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, config);
    }

    #[test]
    fn old_step_key_json_still_reads() {
        let config: Config = serde_json::from_str(
            r#"{"version":3,"remappings":{"F1":{"type":"sequence","steps":[
                {"type":"key","key":"tab"},{"type":"key","key":"enter"}]}}}"#,
        )
        .unwrap();
        assert!(config.validate().is_ok());
        match &config.remappings[&KeyId::F1] {
            Remapping::Sequence { steps } => {
                assert_eq!(steps[0], Step::Key { key: StepKey::Tab });
                assert_eq!(
                    steps[1],
                    Step::Key {
                        key: StepKey::Enter
                    }
                );
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn hotkey_key_maps_to_enigo_purely() {
        assert_eq!(HotkeyKey::Tab.to_enigo(), enigo::Key::Tab);
        assert_eq!(HotkeyKey::Enter.to_enigo(), enigo::Key::Return);
        assert_eq!(HotkeyKey::Escape.to_enigo(), enigo::Key::Escape);
        assert_eq!(HotkeyKey::C.to_enigo(), enigo::Key::C);
        assert_eq!(HotkeyKey::F12.to_enigo(), enigo::Key::F12);
        assert_eq!(HotkeyKey::Digit0.to_enigo(), enigo::Key::Num0);
        assert_eq!(HotkeyKey::Left.to_enigo(), enigo::Key::LeftArrow);
        assert_eq!(HotkeyKey::Insert.to_enigo(), enigo::Key::Insert);
        assert_eq!(HotkeyKey::PrintScreen.to_enigo(), enigo::Key::Snapshot);
        assert_eq!(HotkeyKey::Pause.to_enigo(), enigo::Key::Pause);
        assert_eq!(HotkeyKey::CapsLock.to_enigo(), enigo::Key::CapsLock);
        assert_eq!(HotkeyKey::VolumeMute.to_enigo(), enigo::Key::VolumeMute);
        assert_eq!(HotkeyKey::VolumeDown.to_enigo(), enigo::Key::VolumeDown);
        assert_eq!(HotkeyKey::VolumeUp.to_enigo(), enigo::Key::VolumeUp);
        assert_eq!(
            HotkeyKey::MediaNextTrack.to_enigo(),
            enigo::Key::MediaNextTrack
        );
        assert_eq!(
            HotkeyKey::MediaPrevTrack.to_enigo(),
            enigo::Key::MediaPrevTrack
        );
        assert_eq!(
            HotkeyKey::MediaPlayPause.to_enigo(),
            enigo::Key::MediaPlayPause
        );
        assert_eq!(HotkeyKey::MediaStop.to_enigo(), enigo::Key::MediaStop);
        assert_eq!(Modifier::Ctrl.to_enigo(), enigo::Key::Control);
        assert_eq!(Modifier::Win.to_enigo(), enigo::Key::Meta);
        // Отображение инъективно: разные клавиши — разные коды enigo.
        let mut seen: Vec<enigo::Key> = Vec::new();
        for key in HotkeyKey::ALL {
            let mapped = key.to_enigo();
            assert!(!seen.contains(&mapped), "дубль отображения: {key:?}");
            seen.push(mapped);
        }
        assert_eq!(seen.len(), HotkeyKey::ALL.len());
    }

    #[test]
    fn insert_vk_and_title() {
        assert_eq!(HotkeyKey::ALL.len(), 73);
        assert_eq!(HotkeyKey::Insert.vk(), 0x2D);
        assert_eq!(HotkeyKey::Insert.title(), "Insert");
        assert_eq!(HotkeyKey::PrintScreen.vk(), 0x2C);
        assert_eq!(HotkeyKey::PrintScreen.title(), "PrintScreen");
        assert_eq!(HotkeyKey::Pause.vk(), 0x13);
        assert_eq!(HotkeyKey::Pause.title(), "Pause");
        assert_eq!(HotkeyKey::CapsLock.vk(), 0x14);
        assert_eq!(HotkeyKey::CapsLock.title(), "CapsLock");
    }

    #[test]
    fn media_keys_vk_titles() {
        assert_eq!(HotkeyKey::VolumeMute.vk(), 0xAD);
        assert_eq!(HotkeyKey::VolumeMute.title(), "VolumeMute");
        assert_eq!(HotkeyKey::VolumeDown.vk(), 0xAE);
        assert_eq!(HotkeyKey::VolumeDown.title(), "VolumeDown");
        assert_eq!(HotkeyKey::VolumeUp.vk(), 0xAF);
        assert_eq!(HotkeyKey::VolumeUp.title(), "VolumeUp");
        assert_eq!(HotkeyKey::MediaNextTrack.vk(), 0xB0);
        assert_eq!(HotkeyKey::MediaNextTrack.title(), "MediaNextTrack");
        assert_eq!(HotkeyKey::MediaPrevTrack.vk(), 0xB1);
        assert_eq!(HotkeyKey::MediaPrevTrack.title(), "MediaPrevTrack");
        assert_eq!(HotkeyKey::MediaStop.vk(), 0xB2);
        assert_eq!(HotkeyKey::MediaStop.title(), "MediaStop");
        assert_eq!(HotkeyKey::MediaPlayPause.vk(), 0xB3);
        assert_eq!(HotkeyKey::MediaPlayPause.title(), "MediaPlayPause");
        // Все семь присутствуют в ALL.
        for key in [
            HotkeyKey::VolumeMute,
            HotkeyKey::VolumeDown,
            HotkeyKey::VolumeUp,
            HotkeyKey::MediaNextTrack,
            HotkeyKey::MediaPrevTrack,
            HotkeyKey::MediaPlayPause,
            HotkeyKey::MediaStop,
        ] {
            assert!(HotkeyKey::ALL.contains(&key), "{key:?}");
        }
    }

    #[test]
    fn media_keys_serialize_to_snake_case() {
        assert_eq!(
            serde_json::to_string(&HotkeyKey::VolumeUp).unwrap(),
            "\"volume_up\""
        );
        assert_eq!(
            serde_json::to_string(&HotkeyKey::MediaPlayPause).unwrap(),
            "\"media_play_pause\""
        );
        let key: HotkeyKey = serde_json::from_str("\"media_next_track\"").unwrap();
        assert_eq!(key, HotkeyKey::MediaNextTrack);
    }

    #[test]
    fn hotkey_label_joins_modifiers_and_key() {
        assert_eq!(
            hotkey_label(&[Modifier::Ctrl, Modifier::Shift], HotkeyKey::S),
            "Ctrl+Shift+S"
        );
        assert_eq!(hotkey_label(&[], HotkeyKey::Tab), "Tab");
    }

    #[test]
    fn disabled_keys_skip_resolve_check() {
        assert!(is_key_enabled(KeyId::F5, &[]));
        assert!(is_key_enabled(KeyId::F5, &[KeyId::F1, KeyId::F7]));
        assert!(!is_key_enabled(KeyId::F1, &[KeyId::F1]));
    }

    #[test]
    fn disabled_keys_roundtrip_in_settings() {
        let mut config = Config::default();
        config.settings.disabled_keys = vec![KeyId::F5, KeyId::F9];
        config.settings.ignore_repeat = false;
        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("\"F5\""), "{json}");
        let parsed: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, config);
    }

    #[test]
    fn old_settings_get_new_defaults() {
        // Конфиг со старым набором настроек: новые поля получают значения по умолчанию.
        let json = r#"{
            "version": 3,
            "settings": {
                "log_level": "info",
                "reload_config_on_change": false,
                "exclude_own_process": true,
                "typing_delay_ms": 0,
                "date_format": "%d.%m.%Y",
                "time_format": "%H:%M",
                "theme": "system"
            }
        }"#;
        let config: Config = serde_json::from_str(json).unwrap();
        assert_eq!(config.settings.toggle_hotkey, "Ctrl+Shift+F12");
        assert!(config.settings.ignore_repeat);
        assert!(config.settings.tray_notifications);
        assert!(config.settings.disabled_keys.is_empty());
        assert_eq!(config.settings.pre_insert_delay_ms, 0);
        assert!(config.validate().is_ok());
        assert!(config.excluded_processes.is_empty());
    }

    #[test]
    fn validation_rejects_bad_toggle_hotkey_and_delay() {
        let mut config = Config::default();
        config.settings.toggle_hotkey = "Ctrl+UnknownKey".to_string();
        let err = config.validate().unwrap_err();
        assert!(err.to_string().contains("settings.toggle_hotkey"), "{err}");

        // «Голая» буква и Shift+буква перехватывали бы обычный ввод.
        for bad in ["A", "Shift+A"] {
            let mut config = Config::default();
            config.settings.toggle_hotkey = bad.to_string();
            let err = config.validate().unwrap_err();
            assert!(
                err.to_string().contains("settings.toggle_hotkey"),
                "{bad}: {err}"
            );
        }

        let mut config = Config::default();
        config.settings.pre_insert_delay_ms = MAX_PRE_INSERT_DELAY_MS + 1;
        let err = config.validate().unwrap_err();
        assert!(err.to_string().contains("pre_insert_delay_ms"), "{err}");
    }

    #[test]
    fn validation_rejects_empty_excluded_filter() {
        let mut config = Config::default();
        config.excluded_processes.push(TargetProcess {
            name: None,
            path: None,
            title_regex: None,
        });
        let issues = config.validate_all();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].path, "excluded_processes[0]");
    }

    #[test]
    fn profile_rules_default_to_empty_and_roundtrip() {
        // Конфиг без `profile_rules` — пустой список.
        let config: Config = serde_json::from_str(
            r#"{"version":3,"settings":{"log_level":"info","theme":"system"}}"#,
        )
        .unwrap();
        assert!(config.settings.profile_rules.is_empty());
        assert!(config.validate().is_ok());

        let rules = vec![ProfileRule {
            process: TargetProcess::new("game.exe"),
            profile: "game".to_string(),
        }];
        let json = serde_json::to_string(&rules).unwrap();
        let parsed: Vec<ProfileRule> = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, rules);
        assert!(json.contains("\"game.exe\""), "{json}");
    }

    #[test]
    fn validation_rejects_bad_profile_rules() {
        // Пустой фильтр процесса.
        let mut config = Config::default();
        config.settings.profile_rules.push(ProfileRule {
            process: TargetProcess {
                name: None,
                path: None,
                title_regex: None,
            },
            profile: "game".to_string(),
        });
        let issues = config.validate_all();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].path, "profile_rules[0].process");

        // Неверный regex в фильтре.
        let mut config = Config::default();
        config.settings.profile_rules.push(ProfileRule {
            process: TargetProcess {
                name: None,
                path: None,
                title_regex: Some("[bad(".to_string()),
            },
            profile: "game".to_string(),
        });
        let issues = config.validate_all();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].path, "profile_rules[0].process");
        assert!(
            issues[0].message.contains("title_regex"),
            "{}",
            issues[0].message
        );

        // Неверное имя профиля.
        let mut config = Config::default();
        config.settings.profile_rules.push(ProfileRule {
            process: TargetProcess::new("game.exe"),
            profile: " bad ".to_string(),
        });
        let issues = config.validate_all();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].path, "profile_rules[0].profile");

        // Корректное правило проходит валидацию.
        let mut config = Config::default();
        config.settings.profile_rules.push(ProfileRule {
            process: TargetProcess::new("game.exe"),
            profile: "game".to_string(),
        });
        assert!(config.validate_all().is_empty());
    }

    #[test]
    fn from_json_str_migrates_v1_and_v2_to_v3() {
        // v1 → v3.
        let config = Config::from_json_str(
            r#"{"version":1,"remappings":{"F5":{"type":"text","value":"привет"}}}"#,
        )
        .unwrap();
        assert_eq!(config.version, 3);
        assert!(config.extra_remappings.is_empty());
        assert_eq!(
            config.remappings[&KeyId::F5],
            Remapping::Text {
                value: "привет".to_string()
            }
        );
        assert!(config.validate().is_ok());

        // v2 → v3: данные сохраняются, версия поднимается.
        let config = Config::from_json_str(
            r#"{"version":2,"remappings":{"F5":{"type":"text","value":"привет"}}}"#,
        )
        .unwrap();
        assert_eq!(config.version, 3);
        assert_eq!(
            config.remappings[&KeyId::F5],
            Remapping::Text {
                value: "привет".to_string()
            }
        );
        assert!(config.validate().is_ok());
    }

    #[test]
    fn v1_file_loads_with_outcome_and_is_not_rewritten() {
        let dir = std::env::temp_dir().join(format!("kr-migrate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let content = "{\n  \"version\": 1,\n  \"remappings\": {\n    \"F5\": {\n      \"type\": \"text\",\n      \"value\": \"привет\"\n    }\n  }\n}\n";
        fs::write(&path, content).unwrap();

        match Config::load_with_outcome(&path).unwrap() {
            LoadOutcome::Loaded(config) => {
                assert_eq!(config.version, 3);
                assert!(config.extra_remappings.is_empty());
            }
            _ => panic!("ожидался LoadOutcome::Loaded"),
        }
        // Чтение не должно переписывать файл: на диске он остаётся v1.
        assert_eq!(fs::read_to_string(&path).unwrap(), content);

        // При следующем сохранении на диск попадает уже версия 3.
        let loaded = Config::load(&path).unwrap();
        Config::save_atomic(&path, &loaded).unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.contains("\"version\": 3"), "{saved}");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn future_and_zero_versions_stay_invalid() {
        for version in [0, 4] {
            let json = format!(r#"{{"version": {version}}}"#);
            let config = Config::from_json_str(&json).unwrap();
            assert_eq!(
                config.version, version,
                "версия {version} не должна мигрировать"
            );
            let issues = config.validate_all();
            assert_eq!(issues.len(), 1, "{issues:?}");
            assert_eq!(
                issues[0].full_text(),
                format!("неподдерживаемая версия конфигурации: {version} (ожидается 3)")
            );
        }

        // Файл с неподдерживаемой версией — Invalid, а не Corrupted: .bak не нужен.
        let dir = std::env::temp_dir().join(format!("kr-future-version-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(&path, r#"{"version": 4}"#).unwrap();
        match Config::load_with_outcome(&path).unwrap() {
            LoadOutcome::Invalid { error } => {
                assert!(error.contains("неподдерживаемая версия"), "{error}");
            }
            _ => panic!("ожидался LoadOutcome::Invalid"),
        }
        let backups: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".bak"))
            .collect();
        assert!(
            backups.is_empty(),
            "резервная копия для чужой версии не нужна"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn future_version_with_unknown_action_is_invalid_without_backup() {
        // Версия проверяется до десериализации: неизвестный тип действия
        // не должен приводить к «Corrupted» и резервной копии.
        let dir = std::env::temp_dir().join(format!("kr-future-action-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(
            &path,
            r#"{"version":4,"remappings":{"F1":{"type":"future_action"}}}"#,
        )
        .unwrap();
        match Config::load_with_outcome(&path).unwrap() {
            LoadOutcome::Invalid { error } => {
                assert!(error.contains("неподдерживаемая версия"), "{error}");
            }
            _ => panic!("ожидался LoadOutcome::Invalid"),
        }
        let backups: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".bak"))
            .collect();
        assert!(backups.is_empty(), "резервная копия не создаётся");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn inspect_file_does_not_rename_corrupted() {
        let dir = std::env::temp_dir().join(format!("kr-inspect-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // Битый JSON: Corrupted без .bak, исходный файл на месте.
        let path = dir.join("config.json");
        fs::write(&path, "{ это не JSON").unwrap();
        match Config::inspect_file(&path).unwrap() {
            LoadOutcome::Corrupted { error, backup } => {
                assert!(!error.is_empty(), "{error}");
                assert_eq!(backup, None, "inspect_file не создаёт .bak");
            }
            _ => panic!("ожидался Corrupted"),
        }
        assert!(path.exists(), "файл не переименован");

        // Валидный v3 — Loaded; отсутствующий — Missing.
        let valid = write_valid_v3(&dir.join("valid.json"));
        match Config::inspect_file(&valid).unwrap() {
            LoadOutcome::Loaded(config) => assert_eq!(config.version, CONFIG_VERSION),
            _ => panic!("ожидался Loaded"),
        }
        match Config::inspect_file(&dir.join("absent.json")).unwrap() {
            LoadOutcome::Missing => {}
            _ => panic!("ожидался Missing"),
        }

        // Пустой файл — Corrupted без .bak.
        let empty = dir.join("empty.json");
        fs::write(&empty, "   ").unwrap();
        match Config::inspect_file(&empty).unwrap() {
            LoadOutcome::Corrupted { backup, .. } => assert_eq!(backup, None),
            _ => panic!("ожидался Corrupted"),
        }

        // Будущая версия с неизвестным действием — Invalid без .bak.
        let future = dir.join("future.json");
        fs::write(
            &future,
            r#"{"version":4,"remappings":{"F1":{"type":"future_action"}}}"#,
        )
        .unwrap();
        match Config::inspect_file(&future).unwrap() {
            LoadOutcome::Invalid { error } => {
                assert!(error.contains("неподдерживаемая версия"), "{error}");
            }
            _ => panic!("ожидался Invalid"),
        }

        // Никаких побочных эффектов: ни .bak, ни каталога backups.
        let entries: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert!(!entries.iter().any(|n| n.ends_with(".bak")), "{entries:?}");
        assert!(!entries.iter().any(|n| n == BACKUP_DIR_NAME), "{entries:?}");

        let _ = fs::remove_dir_all(&dir);
    }

    fn write_valid_v3(path: &Path) -> PathBuf {
        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F1,
            Remapping::Text {
                value: "т".to_string(),
            },
        );
        fs::write(path, serde_json::to_string(&config).unwrap()).unwrap();
        path.to_path_buf()
    }

    #[test]
    fn backup_count_for_counts_only_matching_files() {
        let dir = std::env::temp_dir().join(format!("kr-count-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let backups = dir.join(BACKUP_DIR_NAME);
        fs::create_dir_all(&backups).unwrap();
        fs::write(backups.join("config-20260101-120000.json"), "{}").unwrap();
        fs::write(backups.join("config-20260101-120000_2.json"), "{}").unwrap();
        // Другой stem и чужой файл не считаются.
        fs::write(backups.join("config-game-20260101-120000.json"), "{}").unwrap();
        fs::write(backups.join("readme.txt"), "").unwrap();

        assert_eq!(Config::backup_count_for(&dir.join("config.json")), 2);
        assert_eq!(Config::backup_count_for(&dir.join("config-game.json")), 1);

        // Нет каталога backups — 0.
        let empty_dir = dir.join("empty");
        fs::create_dir_all(&empty_dir).unwrap();
        assert_eq!(Config::backup_count_for(&empty_dir.join("config.json")), 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn extra_remappings_roundtrip_and_shape() {
        let mut config = Config::default();
        config.extra_remappings.push(ExtraRemapping {
            keys: "Ctrl+Alt+K".to_string(),
            remapping: Remapping::Text {
                value: "Дополнительное сочетание".to_string(),
            },
        });
        config.extra_remappings.push(ExtraRemapping {
            keys: "Ctrl+Shift+J".to_string(),
            remapping: Remapping::Hotkey {
                modifiers: vec![Modifier::Ctrl, Modifier::Shift],
                key: HotkeyKey::J,
            },
        });

        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("\"extra_remappings\""), "{json}");
        assert!(json.contains("\"keys\":\"Ctrl+Alt+K\""), "{json}");
        assert!(json.contains("\"remapping\""), "{json}");
        assert!(json.contains("\"type\":\"text\""), "{json}");

        let parsed = Config::from_json_str(&json).unwrap();
        assert_eq!(parsed, config);
        assert_eq!(parsed.version, 3);
        assert!(parsed.validate().is_ok());
    }

    #[test]
    fn launch_remapping_roundtrip_and_shape() {
        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F5,
            Remapping::Launch {
                path: "notepad.exe".to_string(),
                args: Some("--new-window".to_string()),
                working_dir: None,
            },
        );
        assert!(config.validate().is_ok());

        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("\"type\":\"launch\""), "{json}");
        assert!(json.contains("\"path\":\"notepad.exe\""), "{json}");
        assert!(json.contains("\"args\":\"--new-window\""), "{json}");
        // Пустой working_dir не записывается.
        assert!(!json.contains("working_dir"), "{json}");

        let parsed = Config::from_json_str(&json).unwrap();
        assert_eq!(parsed, config);
        assert!(parsed.validate().is_ok());

        // Вариант с рабочим каталогом тоже проходит roundtrip.
        config.remappings.insert(
            KeyId::F5,
            Remapping::Launch {
                path: "C:\\Tools\\app.exe".to_string(),
                args: None,
                working_dir: Some("C:\\Tools".to_string()),
            },
        );
        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("\"working_dir\":\"C:\\\\Tools\""), "{json}");
        let parsed = Config::from_json_str(&json).unwrap();
        assert_eq!(parsed, config);
        assert!(parsed.validate().is_ok());

        let launch = Remapping::Launch {
            path: "notepad.exe".to_string(),
            args: None,
            working_dir: None,
        };
        assert_eq!(launch.describe(), "запуск: notepad.exe");
    }

    #[test]
    fn launch_validation_checks_path_and_nul() {
        let issue_text = |config: &Config| {
            let issues = config.validate_all();
            assert_eq!(issues.len(), 1, "{issues:?}");
            issues[0].full_text()
        };

        // Пустой путь — у F1 и у дополнительного сочетания.
        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F1,
            Remapping::Launch {
                path: "   ".to_string(),
                args: None,
                working_dir: None,
            },
        );
        assert!(
            issue_text(&config).contains("F1: путь запуска не может быть пустым"),
            "{}",
            issue_text(&config)
        );

        let mut config = Config::default();
        config.extra_remappings.push(ExtraRemapping {
            keys: "Ctrl+Alt+K".to_string(),
            remapping: Remapping::Launch {
                path: String::new(),
                args: None,
                working_dir: None,
            },
        });
        assert!(
            issue_text(&config)
                .contains("extra_remappings[0].remapping: путь запуска не может быть пустым"),
            "{}",
            issue_text(&config)
        );

        // NUL в пути, аргументах и рабочем каталоге.
        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F1,
            Remapping::Launch {
                path: "notepad.exe\0".to_string(),
                args: None,
                working_dir: None,
            },
        );
        assert!(
            issue_text(&config).contains("путь запуска содержит недопустимый символ NUL"),
            "{}",
            issue_text(&config)
        );

        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F1,
            Remapping::Launch {
                path: "notepad.exe".to_string(),
                args: Some("a\0b".to_string()),
                working_dir: None,
            },
        );
        assert!(
            issue_text(&config).contains("аргументы запуска содержат недопустимый символ NUL"),
            "{}",
            issue_text(&config)
        );

        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F1,
            Remapping::Launch {
                path: "notepad.exe".to_string(),
                args: None,
                working_dir: Some("c\0d".to_string()),
            },
        );
        assert!(
            issue_text(&config)
                .contains("рабочий каталог запуска содержит недопустимый символ NUL"),
            "{}",
            issue_text(&config)
        );

        // Корректный запуск проходит валидацию — F1 и дополнительное сочетание.
        let mut config = Config::default();
        config.remappings.insert(
            KeyId::F1,
            Remapping::Launch {
                path: "notepad.exe".to_string(),
                args: Some("--new-window".to_string()),
                working_dir: None,
            },
        );
        config.extra_remappings.push(ExtraRemapping {
            keys: "Ctrl+Alt+K".to_string(),
            remapping: Remapping::Launch {
                path: "https://example.com".to_string(),
                args: None,
                working_dir: Some("C:\\Tools".to_string()),
            },
        });
        let issues = config.validate_all();
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn extra_remappings_validation_accepts_valid() {
        let mut config = Config::default();
        config.extra_remappings.push(ExtraRemapping {
            keys: "Ctrl+Alt+K".to_string(),
            remapping: Remapping::Text {
                value: "привет".to_string(),
            },
        });
        config.extra_remappings.push(ExtraRemapping {
            keys: "Shift+Ctrl+Insert".to_string(),
            remapping: Remapping::SpecialChar {
                value: "₽".to_string(),
                label: None,
            },
        });
        let issues = config.validate_all();
        assert!(issues.is_empty(), "{issues:?}");
        assert_eq!(config.extra_trigger_error(0), None);
        assert_eq!(config.extra_trigger_error(1), None);
    }

    #[test]
    fn media_keys_allowed_in_extra_triggers() {
        // Медиа-клавиши допустимы без модификаторов и с Ctrl+Alt.
        let mut config = Config::default();
        config.extra_remappings.push(ExtraRemapping {
            keys: "MediaPlayPause".to_string(),
            remapping: Remapping::Text {
                value: "play".to_string(),
            },
        });
        config.extra_remappings.push(ExtraRemapping {
            keys: "VolumeUp".to_string(),
            remapping: Remapping::Text {
                value: "up".to_string(),
            },
        });
        config.extra_remappings.push(ExtraRemapping {
            keys: "Ctrl+Alt+VolumeUp".to_string(),
            remapping: Remapping::Text {
                value: "up".to_string(),
            },
        });
        let issues = config.validate_all();
        assert!(issues.is_empty(), "{issues:?}");

        // С модификатором Shift медиа-клавиша недопустима.
        let mut config = Config::default();
        config.extra_remappings.push(ExtraRemapping {
            keys: "Shift+VolumeUp".to_string(),
            remapping: Remapping::Text {
                value: "up".to_string(),
            },
        });
        let issues = config.validate_all();
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].path, "extra_remappings[0].keys");
        assert!(
            issues[0].message.contains("должно содержать"),
            "{}",
            issues[0].message
        );
    }

    #[test]
    fn extra_remappings_validation_rejects_bad_triggers() {
        let cases = [
            ("Ctrl+Alt+Unknown", "неизвестная клавиша"),
            ("", "не может быть пустой"),
            ("Shift+A", "должно содержать"),
            ("F5", "настраиваются в основной сетке"),
            ("Ctrl+Alt+Del", "зарезервировано Windows"),
            ("Win+L", "зарезервировано Windows"),
        ];
        for (keys, phrase) in cases {
            let mut config = Config::default();
            config.extra_remappings.push(ExtraRemapping {
                keys: keys.to_string(),
                remapping: Remapping::Text {
                    value: "текст".to_string(),
                },
            });
            let issues = config.validate_all();
            assert_eq!(issues.len(), 1, "{keys:?}: {issues:?}");
            assert_eq!(issues[0].path, "extra_remappings[0].keys");
            assert!(
                issues[0].message.contains(phrase),
                "{keys:?}: {}",
                issues[0].message
            );
        }
    }

    #[test]
    fn extra_remappings_normalized_duplicates_and_toggle_collision() {
        // Дубль в канонической форме: ошибка ровно одна — на строке с большим индексом.
        let mut config = Config::default();
        config.extra_remappings.push(ExtraRemapping {
            keys: "Ctrl+Alt+K".to_string(),
            remapping: Remapping::Text {
                value: "один".to_string(),
            },
        });
        config.extra_remappings.push(ExtraRemapping {
            keys: "Alt+Ctrl+K".to_string(),
            remapping: Remapping::Text {
                value: "два".to_string(),
            },
        });
        let issues = config.validate_all();
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].path, "extra_remappings[1].keys");
        assert!(
            issues[0].message.contains("повторяющееся сочетание"),
            "{}",
            issues[0].message
        );
        assert!(
            issues[0].message.contains("\"Ctrl+Alt+K\""),
            "{}",
            issues[0].message
        );
        assert_eq!(config.extra_trigger_error(0), None);

        // Коллизия с горячей клавишей переключения.
        let mut config = Config::default();
        config.settings.toggle_hotkey = "Ctrl+Shift+K".to_string();
        config.extra_remappings.push(ExtraRemapping {
            keys: "Shift+Ctrl+K".to_string(),
            remapping: Remapping::Text {
                value: "три".to_string(),
            },
        });
        let issues = config.validate_all();
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].path, "extra_remappings[0].keys");
        assert!(
            issues[0]
                .message
                .contains("уже используется как горячая клавиша"),
            "{}",
            issues[0].message
        );
    }

    #[test]
    fn extra_remappings_validate_action_like_keys() {
        // Пустой текст.
        let mut config = Config::default();
        config.extra_remappings.push(ExtraRemapping {
            keys: "Ctrl+Alt+K".to_string(),
            remapping: Remapping::Text {
                value: String::new(),
            },
        });
        let issues = config.validate_all();
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].path, "extra_remappings[0].remapping");
        assert!(
            issues[0].message.contains("текст не может быть пустым"),
            "{}",
            issues[0].message
        );

        // Пустая последовательность.
        let mut config = Config::default();
        config.extra_remappings.push(ExtraRemapping {
            keys: "Ctrl+Alt+K".to_string(),
            remapping: Remapping::Sequence { steps: vec![] },
        });
        let issues = config.validate_all();
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].path, "extra_remappings[0].remapping");
        assert!(
            issues[0]
                .message
                .contains("последовательность не может быть пустой"),
            "{}",
            issues[0].message
        );

        // Шаг с неверным форматом даты/времени.
        let mut config = Config::default();
        config.extra_remappings.push(ExtraRemapping {
            keys: "Ctrl+Alt+K".to_string(),
            remapping: Remapping::Sequence {
                steps: vec![Step::DateTime {
                    format: "%Q-not-a-format".to_string(),
                }],
            },
        });
        let issues = config.validate_all();
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].path, "extra_remappings[0].remapping");
        assert!(issues[0].message.contains("шаг 0"), "{}", issues[0].message);
    }
}
#[cfg(test)]
mod profile_tests {
    use super::*;

    #[test]
    fn profile_path_uses_prefix_and_suffix() {
        let path = Config::profile_path("work");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(name, "config-work.json");
    }

    #[test]
    fn list_profiles_does_not_panic() {
        let _ = Config::list_profiles();
    }

    #[test]
    fn profile_constants_are_consistent() {
        assert!(PROFILE_PREFIX.starts_with("config-"));
        assert!(PROFILE_SUFFIX.starts_with('.'));
    }

    #[test]
    fn profile_path_near_joins_name_in_config_directory() {
        let base = std::env::temp_dir().join(format!("kr-profile-test-{}", std::process::id()));
        let config_path = base.join("config.json");
        let profile = Config::profile_path_near(&config_path, "game");
        assert_eq!(profile.parent(), Some(base.as_path()));
        assert_eq!(profile.file_name().unwrap(), "config-game.json");
    }

    #[test]
    fn validate_profile_name_accepts_normal_names() {
        assert!(validate_profile_name("game").is_ok());
        assert!(validate_profile_name("рабочий").is_ok());
        assert!(validate_profile_name("a".repeat(40).as_str()).is_ok());
    }

    #[test]
    fn validate_profile_name_rejects_bad_names() {
        assert!(validate_profile_name("").is_err());
        assert!(validate_profile_name("   ").is_err());
        assert!(validate_profile_name(" game").is_err());
        assert!(validate_profile_name("game ").is_err());
        assert!(validate_profile_name(&"a".repeat(41)).is_err());
        assert!(validate_profile_name(".").is_err());
        assert!(validate_profile_name("..").is_err());
        assert!(validate_profile_name("a|b").is_err());
        assert!(validate_profile_name("a:b").is_err());
        assert!(validate_profile_name("a/b").is_err());
        assert!(validate_profile_name("a\\b").is_err());
        assert!(validate_profile_name("a?b").is_err());
        assert!(validate_profile_name("a*b").is_err());
        assert!(validate_profile_name("a\"b").is_err());
        assert!(validate_profile_name("a<b").is_err());
        assert!(validate_profile_name("a>b").is_err());
    }

    #[test]
    fn backup_before_overwrite_noop_for_missing_file() {
        let dir = std::env::temp_dir().join(format!("kr-backup-noop-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");

        let backup = backup_before_overwrite(&path).unwrap();
        assert!(backup.is_none());
        assert!(
            !dir.join(BACKUP_DIR_NAME).exists(),
            "каталог backups не должен создаваться"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_before_overwrite_creates_dated_copy() {
        let dir = std::env::temp_dir().join(format!("kr-backup-copy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(&path, "старое").unwrap();

        let backup = backup_before_overwrite(&path)
            .unwrap()
            .expect("копия должна создаться");
        assert_eq!(backup.parent(), Some(dir.join(BACKUP_DIR_NAME).as_path()));
        let name = backup.file_name().unwrap().to_string_lossy().to_string();
        assert!(name.starts_with("config-"), "{name}");
        assert!(name.ends_with(".json"), "{name}");
        assert_eq!(fs::read_to_string(&backup).unwrap(), "старое");
        assert_eq!(fs::read_to_string(&path).unwrap(), "старое");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_atomic_backs_up_overwritten_file() {
        let dir = std::env::temp_dir().join(format!("kr-backup-save-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");

        let first = Config::default();
        Config::save_atomic(&path, &first).unwrap();
        assert!(
            !dir.join(BACKUP_DIR_NAME).exists(),
            "новый файл не должен порождать backups"
        );

        let mut second = Config::default();
        second.remappings.insert(
            KeyId::F1,
            Remapping::Text {
                value: "второй".to_string(),
            },
        );
        Config::save_atomic(&path, &second).unwrap();

        let backups = fs::read_dir(dir.join(BACKUP_DIR_NAME)).unwrap();
        let copies: Vec<_> = backups.collect();
        assert_eq!(copies.len(), 1, "ровно одна копия прежнего файла");
        let copy = copies[0].as_ref().unwrap().path();
        let restored: Config = serde_json::from_str(&fs::read_to_string(&copy).unwrap()).unwrap();
        assert_eq!(restored, first);
        assert!(fs::read_to_string(&path).unwrap().contains("второй"));

        // Сохранение в новый путь бэкапов не добавляет.
        let fresh = dir.join("other.json");
        Config::save_atomic(&fresh, &first).unwrap();
        let copies: Vec<_> = fs::read_dir(dir.join(BACKUP_DIR_NAME)).unwrap().collect();
        assert_eq!(copies.len(), 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_rotation_keeps_newest_ten() {
        let dir = std::env::temp_dir().join(format!("kr-backup-rotate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");

        for n in 1..=12u32 {
            let content = format!("версия {n:02}");
            fs::write(&path, &content).unwrap();
            let stamp = format!("20260101-{n:06}");
            backup_before_overwrite_with_stamp(&path, &stamp)
                .unwrap()
                .unwrap();
        }

        let backups = dir.join(BACKUP_DIR_NAME);
        let mut names: Vec<String> = fs::read_dir(&backups)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        assert_eq!(names.len(), BACKUP_KEEP, "{names:?}");
        assert!(!names.iter().any(|n| n.contains("000001")), "{names:?}");
        assert!(!names.iter().any(|n| n.contains("000002")), "{names:?}");
        for n in 3..=12u32 {
            let name = format!("config-20260101-{n:06}.json");
            assert!(names.contains(&name), "пропала копия {name}");
            let text = fs::read_to_string(backups.join(&name)).unwrap();
            assert_eq!(text, format!("версия {n:02}"));
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_collision_suffix_and_stem_isolation() {
        let dir = std::env::temp_dir().join(format!("kr-backup-stem-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(&path, "основной").unwrap();
        let game_path = dir.join("config-game.json");
        fs::write(&game_path, "профиль").unwrap();

        // Две копии с одной меткой — вторая получает суффикс _2.
        let first = backup_before_overwrite_with_stamp(&path, "20260101-120000")
            .unwrap()
            .unwrap();
        let second = backup_before_overwrite_with_stamp(&path, "20260101-120000")
            .unwrap()
            .unwrap();
        assert!(first
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("-120000.json"));
        assert!(second
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("-120000_2.json"));

        // 11 копий config и 2 копии config-game: у каждого stem свои 10/2.
        for n in 1..=11u32 {
            let stamp = format!("20260101-{n:06}");
            backup_before_overwrite_with_stamp(&path, &stamp)
                .unwrap()
                .unwrap();
        }
        for n in 1..=2u32 {
            let stamp = format!("20260101-{n:06}");
            backup_before_overwrite_with_stamp(&game_path, &stamp)
                .unwrap()
                .unwrap();
        }

        let backups = dir.join(BACKUP_DIR_NAME);
        let mut names: Vec<String> = fs::read_dir(&backups)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        let config_copies: Vec<&String> = names
            .iter()
            .filter(|n| n.starts_with("config-2026"))
            .collect();
        let game_copies: Vec<&String> = names
            .iter()
            .filter(|n| n.starts_with("config-game-"))
            .collect();
        // 11 вызовов с метками 000001..000011 + две с 120000 = 13, ротация оставляет 10.
        assert_eq!(config_copies.len(), BACKUP_KEEP, "{names:?}");
        assert_eq!(game_copies.len(), 2, "{names:?}");
        assert!(
            names.iter().any(|n| n.ends_with("-120000_2.json")),
            "{names:?}"
        );
        assert!(
            game_copies.iter().all(|n| n.ends_with(".json")),
            "{names:?}"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}

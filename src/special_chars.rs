use anyhow::{anyhow, Result};

/// Специальный символ из каталога с описанием на русском языке.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpecialChar {
    pub value: &'static str,
    pub name: &'static str,
    pub code: &'static str,
    /// Категория для группировки в палитре — одна из [`CATEGORIES`].
    pub category: &'static str,
}

/// Категории каталога в порядке отображения в палитре.
pub const CATEGORIES: &[&str] = &[
    "Тире и дефисы",
    "Валюты",
    "Кавычки и пунктуация",
    "Технические и математические знаки",
    "Маркеры и стрелки",
    "Пробелы",
];

/// Каталог символов: тире, валюты стран СНГ и прочие полезные знаки.
///
/// Для белорусского рубля (BYN) и молдавского лея (MDL) отдельных
/// кодовых позиций в Unicode нет, поэтому они здесь отсутствуют.
pub const CATALOG: &[SpecialChar] = &[
    // Тире и дефисы
    SpecialChar {
        value: "—",
        name: "Длинное тире (em dash)",
        code: "U+2014",
        category: "Тире и дефисы",
    },
    SpecialChar {
        value: "–",
        name: "Короткое тире (en dash)",
        code: "U+2013",
        category: "Тире и дефисы",
    },
    SpecialChar {
        value: "‐",
        name: "Дефис (hyphen)",
        code: "U+2010",
        category: "Тире и дефисы",
    },
    SpecialChar {
        value: "−",
        name: "Знак минус (minus sign)",
        code: "U+2212",
        category: "Тире и дефисы",
    },
    SpecialChar {
        value: "‑",
        name: "Неразрывный дефис",
        code: "U+2011",
        category: "Тире и дефисы",
    },
    SpecialChar {
        value: "―",
        name: "Горизонтальная линейка",
        code: "U+2015",
        category: "Тире и дефисы",
    },
    // Валюты
    SpecialChar {
        value: "₽",
        name: "Российский рубль",
        code: "U+20BD",
        category: "Валюты",
    },
    SpecialChar {
        value: "₴",
        name: "Украинская гривна",
        code: "U+20B4",
        category: "Валюты",
    },
    SpecialChar {
        value: "₸",
        name: "Казахский тенге",
        code: "U+20B8",
        category: "Валюты",
    },
    SpecialChar {
        value: "₾",
        name: "Грузинский лари",
        code: "U+20BE",
        category: "Валюты",
    },
    SpecialChar {
        value: "₼",
        name: "Азербайджанский манат",
        code: "U+20BC",
        category: "Валюты",
    },
    SpecialChar {
        value: "֏",
        name: "Армянский драм",
        code: "U+058F",
        category: "Валюты",
    },
    SpecialChar {
        value: "₮",
        name: "Монгольский тугрик",
        code: "U+20AE",
        category: "Валюты",
    },
    SpecialChar {
        value: "₺",
        name: "Турецкая лира",
        code: "U+20BA",
        category: "Валюты",
    },
    SpecialChar {
        value: "€",
        name: "Евро",
        code: "U+20AC",
        category: "Валюты",
    },
    SpecialChar {
        value: "$",
        name: "Доллар США",
        code: "U+0024",
        category: "Валюты",
    },
    SpecialChar {
        value: "£",
        name: "Фунт стерлингов",
        code: "U+00A3",
        category: "Валюты",
    },
    SpecialChar {
        value: "¥",
        name: "Иена / юань",
        code: "U+00A5",
        category: "Валюты",
    },
    SpecialChar {
        value: "₩",
        name: "Корейская вона",
        code: "U+20A9",
        category: "Валюты",
    },
    SpecialChar {
        value: "₹",
        name: "Индийская рупия",
        code: "U+20B9",
        category: "Валюты",
    },
    SpecialChar {
        value: "₪",
        name: "Израильский шекель",
        code: "U+20AA",
        category: "Валюты",
    },
    SpecialChar {
        value: "₣",
        name: "Франк",
        code: "U+20A3",
        category: "Валюты",
    },
    // Кавычки и пунктуация
    SpecialChar {
        value: "«",
        name: "Кавычка-ёлочка левая",
        code: "U+00AB",
        category: "Кавычки и пунктуация",
    },
    SpecialChar {
        value: "»",
        name: "Кавычка-ёлочка правая",
        code: "U+00BB",
        category: "Кавычки и пунктуация",
    },
    SpecialChar {
        value: "“",
        name: "Кавычка-лапки левая",
        code: "U+201C",
        category: "Кавычки и пунктуация",
    },
    SpecialChar {
        value: "”",
        name: "Кавычка-лапки правая",
        code: "U+201D",
        category: "Кавычки и пунктуация",
    },
    SpecialChar {
        value: "‚",
        name: "Одинарная кавычка нижняя",
        code: "U+201A",
        category: "Кавычки и пунктуация",
    },
    SpecialChar {
        value: "‘",
        name: "Одинарная кавычка левая",
        code: "U+2018",
        category: "Кавычки и пунктуация",
    },
    SpecialChar {
        value: "’",
        name: "Одинарная кавычка правая",
        code: "U+2019",
        category: "Кавычки и пунктуация",
    },
    SpecialChar {
        value: "…",
        name: "Многоточие",
        code: "U+2026",
        category: "Кавычки и пунктуация",
    },
    SpecialChar {
        value: "‰",
        name: "Промилле",
        code: "U+2030",
        category: "Кавычки и пунктуация",
    },
    SpecialChar {
        value: "†",
        name: "Даггер (dagger)",
        code: "U+2020",
        category: "Кавычки и пунктуация",
    },
    // Технические и математические знаки
    SpecialChar {
        value: "№",
        name: "Номер (numero)",
        code: "U+2116",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "§",
        name: "Параграф",
        code: "U+00A7",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "¶",
        name: "Знак абзаца (pilcrow)",
        code: "U+00B6",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "©",
        name: "Копирайт",
        code: "U+00A9",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "®",
        name: "Зарегистрированная марка",
        code: "U+00AE",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "™",
        name: "Товарный знак",
        code: "U+2122",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "°",
        name: "Градус",
        code: "U+00B0",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "±",
        name: "Плюс-минус",
        code: "U+00B1",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "×",
        name: "Знак умножения",
        code: "U+00D7",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "÷",
        name: "Знак деления",
        code: "U+00F7",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "≠",
        name: "Не равно",
        code: "U+2260",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "≈",
        name: "Приблизительно равно",
        code: "U+2248",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "≤",
        name: "Меньше или равно",
        code: "U+2264",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "≥",
        name: "Больше или равно",
        code: "U+2265",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "∞",
        name: "Бесконечность",
        code: "U+221E",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "√",
        name: "Квадратный корень",
        code: "U+221A",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "∑",
        name: "Знак суммы",
        code: "U+2211",
        category: "Технические и математические знаки",
    },
    SpecialChar {
        value: "π",
        name: "Пи",
        code: "U+03C0",
        category: "Технические и математические знаки",
    },
    // Маркеры и стрелки
    SpecialChar {
        value: "•",
        name: "Маркер списка (bullet)",
        code: "U+2022",
        category: "Маркеры и стрелки",
    },
    SpecialChar {
        value: "✓",
        name: "Галочка",
        code: "U+2713",
        category: "Маркеры и стрелки",
    },
    SpecialChar {
        value: "✔",
        name: "Жирная галочка",
        code: "U+2714",
        category: "Маркеры и стрелки",
    },
    SpecialChar {
        value: "✕",
        name: "Крестик",
        code: "U+2715",
        category: "Маркеры и стрелки",
    },
    SpecialChar {
        value: "☑",
        name: "Галочка в квадрате",
        code: "U+2611",
        category: "Маркеры и стрелки",
    },
    SpecialChar {
        value: "→",
        name: "Стрелка вправо",
        code: "U+2192",
        category: "Маркеры и стрелки",
    },
    SpecialChar {
        value: "←",
        name: "Стрелка влево",
        code: "U+2190",
        category: "Маркеры и стрелки",
    },
    SpecialChar {
        value: "↑",
        name: "Стрелка вверх",
        code: "U+2191",
        category: "Маркеры и стрелки",
    },
    SpecialChar {
        value: "↓",
        name: "Стрелка вниз",
        code: "U+2193",
        category: "Маркеры и стрелки",
    },
    SpecialChar {
        value: "⇒",
        name: "Двойная стрелка вправо",
        code: "U+21D2",
        category: "Маркеры и стрелки",
    },
    SpecialChar {
        value: "↔",
        name: "Двухнаправленная стрелка",
        code: "U+2194",
        category: "Маркеры и стрелки",
    },
    // Пробелы
    SpecialChar {
        value: "\u{00A0}",
        name: "Неразрывный пробел",
        code: "U+00A0",
        category: "Пробелы",
    },
];

/// Разбор пользовательского ввода символа: `0x20BD`, `U+20BD`, `\u20BD`,
/// десятичный код, шестнадцатеричный код без префикса или сам символ.
///
/// Чистый десятичный код (только цифры) трактуется как десятичный, поэтому
/// для шестнадцатеричных кодов, состоящих из одних цифр, нужен префикс
/// `0x` или `U+`.
pub fn parse_char_input(input: &str) -> Result<char> {
    let text = input.trim();
    if text.is_empty() {
        return Err(anyhow!("пустой ввод"));
    }

    let (digits, decimal) = if let Some(rest) = strip_prefix_case(text, "0x") {
        (rest, false)
    } else if let Some(rest) = strip_prefix_case(text, "u+") {
        (rest, false)
    } else if let Some(rest) = strip_prefix_case(text, "u-") {
        (rest, false)
    } else if let Some(rest) = text.strip_prefix("\\u") {
        if rest.chars().count() != 4 {
            return Err(anyhow!("\\u требует ровно 4 шестнадцатеричные цифры"));
        }
        (rest, false)
    } else if let Some(rest) = text.strip_prefix("\\U") {
        if rest.chars().count() != 8 {
            return Err(anyhow!("\\U требует ровно 8 шестнадцатеричных цифр"));
        }
        (rest, false)
    } else if is_all_ascii_digits(text) {
        (text, true)
    } else if let Some(character) = single_char(text) {
        return Ok(character);
    } else if is_all_hex_digits(text) {
        (text, false)
    } else {
        return Err(anyhow!(
            "не удалось разобрать {input:?}: используйте 0x20BD, U+20BD, \\u20BD, десятичный код или один символ"
        ));
    };

    if digits.is_empty() {
        return Err(anyhow!("не указан код символа"));
    }

    let radix = if decimal { 10 } else { 16 };
    let code = u32::from_str_radix(digits, radix)
        .map_err(|_| anyhow!("некорректный код символа: {input:?}"))?;

    code_to_char(code)
        .ok_or_else(|| anyhow!("код U+{code:04X} не является допустимым символом Unicode"))
}

fn code_to_char(code: u32) -> Option<char> {
    let ch = char::from_u32(code)?;
    // Служебные символы не имеют смысла для вставки в текст.
    if ch.is_control() || ch == '\u{FFFD}' {
        return None;
    }
    Some(ch)
}

/// Срезает ASCII-префикс. Возвращает `None`, если префикса нет или строка
/// короче: `str::get` не паникует на границе символа, в отличие от срезов.
fn strip_prefix_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        Some(&text[prefix.len()..])
    } else {
        None
    }
}

/// Символ, если строка состоит ровно из одного символа.
fn single_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(character), None) => Some(character),
        _ => None,
    }
}

fn is_all_ascii_digits(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

fn is_all_hex_digits(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_prefixed_hex() {
        assert_eq!(parse_char_input("0x20BD").unwrap(), '₽');
        assert_eq!(parse_char_input("0X20BD").unwrap(), '₽');
        assert_eq!(parse_char_input("U+20BD").unwrap(), '₽');
        assert_eq!(parse_char_input("u+20bd").unwrap(), '₽');
        assert_eq!(parse_char_input("0x20bd").unwrap(), '₽');
    }

    #[test]
    fn parses_escapes() {
        assert_eq!(parse_char_input("\\u20BD").unwrap(), '₽');
        assert_eq!(parse_char_input("\\U000020BD").unwrap(), '₽');
        assert!(parse_char_input("\\u20B").is_err());
        assert!(parse_char_input("\\u20BBD").is_err());
    }

    #[test]
    fn parses_decimal_and_bare_hex() {
        assert_eq!(parse_char_input("63").unwrap(), '?');
        assert_eq!(parse_char_input("8364").unwrap(), '€');
        assert_eq!(parse_char_input("20BD").unwrap(), '₽');
        // Чистые цифры трактуются как десятичный код, а не как шестнадцатеричный.
        assert_eq!(parse_char_input("0x2014").unwrap(), '—');
        assert_ne!(parse_char_input("2014").unwrap(), '—');
    }

    #[test]
    fn passes_single_character_through() {
        assert_eq!(parse_char_input("₽").unwrap(), '₽');
        assert_eq!(parse_char_input("—").unwrap(), '—');
        assert_eq!(parse_char_input("  €  ").unwrap(), '€');
    }

    #[test]
    fn rejects_invalid_input() {
        assert!(parse_char_input("").is_err());
        assert!(parse_char_input("   ").is_err());
        assert!(parse_char_input("0x").is_err());
        assert!(parse_char_input("0x110000").is_err());
        assert!(
            parse_char_input("0xD800").is_err(),
            "суррогат должен отклоняться"
        );
        assert!(
            parse_char_input("0x0000").is_err(),
            "Null-символ должен отклоняться"
        );
        assert!(parse_char_input("привет").is_err());
        assert!(parse_char_input("—–").is_err());
    }

    #[test]
    fn catalog_entries_are_consistent() {
        for entry in CATALOG {
            assert!(!entry.value.is_empty(), "пустое значение у {}", entry.name);
            assert!(
                !entry.name.is_empty(),
                "пустое описание у {:?}",
                entry.value
            );
            let parsed = parse_char_input(entry.code).expect("код каталога должен разбираться");
            assert_eq!(
                parsed,
                entry.value.chars().next().expect("символ"),
                "{}",
                entry.code
            );
        }
    }

    #[test]
    fn catalog_contains_required_cis_currencies() {
        for required in ["₽", "₴", "₸", "₾", "₼", "֏", "₮"] {
            assert!(
                CATALOG.iter().any(|e| e.value == required),
                "в каталоге нет символа {required}"
            );
        }
    }

    #[test]
    fn catalog_contains_required_dashes() {
        for required in ["—", "–", "‐", "−"] {
            assert!(
                CATALOG.iter().any(|e| e.value == required),
                "в каталоге нет тире {required}"
            );
        }
    }

    #[test]
    fn catalog_has_no_duplicate_values() {
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for entry in CATALOG {
            assert!(
                seen.insert(entry.value),
                "дублирующийся символ {}: {}",
                entry.value,
                entry.name
            );
        }
    }

    #[test]
    fn catalog_categories_are_declared_and_non_empty() {
        for entry in CATALOG {
            assert!(
                CATEGORIES.contains(&entry.category),
                "неизвестная категория {:?} у символа {}",
                entry.category,
                entry.name
            );
        }
        for category in CATEGORIES {
            assert!(
                CATALOG.iter().any(|entry| entry.category == *category),
                "категория {category} объявлена, но пуста"
            );
        }
    }

    #[test]
    fn catalog_groups_categories_contiguously() {
        // Символы одной категории идут слитно, а порядок групп совпадает
        // с CATEGORIES — иначе заголовки в палитре перебивались бы.
        let mut groups: Vec<&str> = Vec::new();
        for entry in CATALOG {
            if groups.last() != Some(&entry.category) {
                assert!(
                    !groups.contains(&entry.category),
                    "категория {:?} встречается не слитно",
                    entry.category
                );
                groups.push(entry.category);
            }
        }
        assert_eq!(groups, CATEGORIES);
    }
}

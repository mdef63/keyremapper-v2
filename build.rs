use std::path::Path;
use std::process::Command;

/// Размеры кадров встраиваемого .ico: мелкие, средние и крупные.
const ICON_SIZES: [i32; 3] = [16, 32, 48];

fn main() {
    // При включённой фиче gui программа — графическая: не создаём окно консоли
    // при запуске из проводника. Без фичи программа консольная, и окно нужно.
    // Флаг зависит от целевого окружения: `-mwindows — аргумент GCC/binutils,
    // для MSVC нужны /SUBSYSTEM:WINDOWS и явная точка входа CRT.
    let gui = std::env::var("CARGO_FEATURE_GUI").is_ok();
    let target = std::env::var("TARGET").unwrap_or_default();
    if gui {
        if target.contains("msvc") {
            println!("cargo:rustc-link-arg=/SUBSYSTEM:WINDOWS");
            println!("cargo:rustc-link-arg=/ENTRY:mainCRTStartup");
        } else {
            println!("cargo:rustc-link-arg=-mwindows");
        }
    }
    embed_resources(gui);
}

/// Собирает ресурсы exe: иконку (только для GUI), VERSIONINFO и manifest
/// (DPI awareness, long paths, Windows 10/11) и встраивает через rc.exe или
/// windres. Если компилятор ресурсов недоступен, сборка продолжается без них.
#[cfg(windows)]
fn embed_resources(gui: bool) {
    let out_dir = match std::env::var("OUT_DIR") {
        Ok(dir) => std::path::PathBuf::from(dir),
        Err(_) => return,
    };
    if gui {
        let ico_path = out_dir.join("app.ico");
        if let Err(err) = write_icon(&ico_path) {
            println!("cargo:warning=не удалось записать app.ico: {err}");
            return;
        }
    }
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let rc_path = out_dir.join("app.rc");
    if let Err(err) = std::fs::write(&rc_path, rc_source(gui, &version)) {
        println!("cargo:warning=не удалось записать app.rc: {err}");
        return;
    }
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");

    // Сначала пробуем компилятор, соответствующий целевому окружению,
    // затем второй как запасной вариант.
    type Compiler = fn(&Path, &Path) -> Option<std::path::PathBuf>;
    let target = std::env::var("TARGET").unwrap_or_default();
    let attempts: Vec<(&str, Compiler)> = if target.contains("msvc") {
        vec![
            ("rc.exe", compile_with_rc),
            ("windres", compile_with_windres),
        ]
    } else {
        vec![
            ("windres", compile_with_windres),
            ("rc.exe", compile_with_rc),
        ]
    };
    for (tool, compile) in attempts {
        match compile(&out_dir, &rc_path) {
            Some(resource) => {
                println!("cargo:rustc-link-arg={}", resource.display());
                println!("cargo:rerun-if-changed=build.rs");
                return;
            }
            _ => println!("cargo:warning=ресурс не собран: {tool} не дал результата"),
        }
    }
}

#[cfg(not(windows))]
fn embed_resources(_gui: bool) {}

/// Исходник .rc: иконка (для GUI), VERSIONINFO и manifest.
/// Строки только ASCII — так одинаково понимают и rc.exe, и windres.
fn rc_source(gui: bool, version: &str) -> String {
    let (v1, v2, v3, v4) = version_numbers(version);
    let mut rc = String::new();
    if gui {
        rc.push_str("1 ICON \"app.ico\"\n");
    }
    rc.push_str(&format!(
        "1 VERSIONINFO\nFILEVERSION {v1},{v2},{v3},{v4}\nPRODUCTVERSION {v1},{v2},{v3},{v4}\nFILEFLAGSMASK 0x3fL\nFILEFLAGS 0x0L\nFILEOS 0x40004L\nFILETYPE 0x1L\nFILESUBTYPE 0x0L\nBEGIN\n  BLOCK \"StringFileInfo\"\n  BEGIN\n    BLOCK \"040904b0\"\n    BEGIN\n      VALUE \"CompanyName\", \"mdef63\"\n      VALUE \"FileDescription\", \"KeyRemapper - F1-F12 key remapper\"\n      VALUE \"FileVersion\", \"{version}\"\n      VALUE \"InternalName\", \"keyremapper\"\n      VALUE \"LegalCopyright\", \"MIT License\"\n      VALUE \"OriginalFilename\", \"keyremapper.exe\"\n      VALUE \"ProductName\", \"KeyRemapper\"\n      VALUE \"ProductVersion\", \"{version}\"\n    END\n  END\n  BLOCK \"VarFileInfo\"\n  BEGIN\n    VALUE \"Translation\", 0x409, 1200\n  END\nEND\n"
    ));
    rc
}

/// Превращает версию пакета (2.0.1 и т. п.) в четвёрку чисел VERSIONINFO.
fn version_numbers(version: &str) -> (u16, u16, u16, u16) {
    let mut parts = version.split('.').map(|part| {
        part.chars()
            .take_while(|ch| ch.is_ascii_digit())
            .collect::<String>()
            .parse::<u16>()
            .unwrap_or(0)
    });
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

/// Компилирует .rc через rc.exe (MSVC), возвращает путь к .res.
#[cfg(windows)]
fn compile_with_rc(out_dir: &Path, rc_path: &Path) -> Option<std::path::PathBuf> {
    let res_path = out_dir.join("app.res");
    let status = Command::new("rc.exe")
        .arg("/q")
        .arg("/fo")
        .arg(&res_path)
        .arg(rc_path)
        .current_dir(out_dir)
        .status()
        .ok()?;
    if status.success() {
        Some(res_path.clone())
    } else {
        None
    }
}

/// Компилирует .rc через windres (GNU/binutils), возвращает путь к .o.
#[cfg(windows)]
fn compile_with_windres(out_dir: &Path, rc_path: &Path) -> Option<std::path::PathBuf> {
    let obj_path = out_dir.join("app.o");
    let status = Command::new("windres")
        .arg("-i")
        .arg(rc_path)
        .arg("-O")
        .arg("coff")
        .arg("-o")
        .arg(&obj_path)
        .current_dir(out_dir)
        .status()
        .ok()?;
    if status.success() {
        Some(obj_path.clone())
    } else {
        None
    }
}

/// Пишет многоуровневый .ico: кадры ICON_SIZES в 32 bpp (BGRA).
fn write_icon(path: &Path) -> std::io::Result<()> {
    let frames: Vec<Vec<u8>> = ICON_SIZES.iter().map(|&size| bmp_frame(size)).collect();

    let mut ico: Vec<u8> = Vec::new();
    // Заголовок ICONDIR: reserved=0, type=1 (иконка), число кадров.
    ico.extend_from_slice(&[0, 0, 1, 0]);
    ico.extend_from_slice(&(ICON_SIZES.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * ICON_SIZES.len();
    for (index, &size) in ICON_SIZES.iter().enumerate() {
        let frame = &frames[index];
        // ICONDIRENTRY: ширина/высота (0 = 256), цветности/резерв,
        // planes=1, bitCount=32, размер данных и смещение кадра.
        ico.push(if size >= 256 { 0 } else { size as u8 });
        ico.push(size as u8);
        ico.extend_from_slice(&[0, 0, 1, 0, 32, 0]);
        ico.extend_from_slice(&(frame.len() as u32).to_le_bytes());
        ico.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += frame.len();
    }
    for frame in &frames {
        ico.extend_from_slice(frame);
    }
    std::fs::write(path, ico)
}

/// Кадр BMP для иконки: BITMAPINFOHEADER + пиксели снизу-вверх + AND-маска.
fn bmp_frame(size: i32) -> Vec<u8> {
    let mut data: Vec<u8> = Vec::new();
    // biHeight удвоен: это XOR-маска (цвет) плюс AND-маска (прозрачность).
    data.extend_from_slice(&40u32.to_le_bytes());
    data.extend_from_slice(&size.to_le_bytes());
    data.extend_from_slice(&(size * 2).to_le_bytes());
    data.extend_from_slice(&[1, 0]); // planes
    data.extend_from_slice(&[32, 0]); // bitCount
    for _ in 0..6 {
        data.extend_from_slice(&0u32.to_le_bytes());
    }
    for y in (0..size).rev() {
        for x in 0..size {
            match icon_pixel(size, x, y) {
                Some([b, g, r, a]) => data.extend_from_slice(&[b, g, r, a]),
                None => data.extend_from_slice(&[0, 0, 0, 0]),
            }
        }
    }
    // AND-маска нулевая: альфа целиком берётся из цветного DIB;
    // строки выравниваются по 4 байтам.
    let row_bytes = ((size + 31) / 32) * 4;
    data.extend(std::iter::repeat(0u8).take((row_bytes * size) as usize));
    data
}

// Геометрия значка дублируется из src/tray.rs: build-скрипт не может
// использовать модули crates-а. Синяя «клавиша» с белой буквой F;
// сглаживание — суперсемплинг 4×4, как в боевом значке.

/// Цвет «клавиши» в BGRA: #3B82F6.
const CAP_COLOR: [u8; 4] = [0xF6, 0x82, 0x3B, 0xFF];
/// Белый цвет растра буквы F.
const GLYPH_COLOR: [u8; 4] = [0xFF, 0xFF, 0xFF, 0xFF];

/// Буква F в растре 5x7.
const F_GLYPH: [u8; 7] = [
    0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
];

/// Степень суперсемплинга значка: 4×4 подвыборки на пиксель.
const AA_SAMPLES: i32 = 4;

/// Метрики значка для размера: (отступ, радиус скругления, масштаб глифа).
fn icon_metrics(size: i32) -> (i32, i32, i32) {
    if size >= 48 {
        (3, 10, 4)
    } else if size >= 32 {
        (2, 7, 3)
    } else if size >= 20 {
        (1, 5, 2)
    } else {
        (1, 4, 2)
    }
}

/// Множитель яркости подвыборки внутри «клавиши»: блик сверху, фаска снизу.
fn cap_shade_factor(size: i32, fy: f32) -> f32 {
    let (margin, _, _) = icon_metrics(size);
    let lo = margin as f32;
    let hi = (size - 1 - margin) as f32;
    if fy < lo + 2.0 {
        1.10
    } else if fy > hi - 2.0 {
        0.82
    } else {
        1.0
    }
}

/// Попадает ли непрерывная точка в скруглённую «клавишу»
/// (границы расширены на полпикселя — сглаживаются только углы).
fn cap_contains_f(size: i32, fx: f32, fy: f32) -> bool {
    let (margin, radius, _) = icon_metrics(size);
    let lo = margin as f32 - 0.5;
    let hi = (size - 1 - margin) as f32 + 0.5;
    if fx < lo || fx > hi || fy < lo || fy > hi {
        return false;
    }
    let r = radius as f32;
    let cx = lo + r;
    let cy = lo + r;
    let dx = if fx < cx {
        cx - fx
    } else if fx > hi - r {
        fx - (hi - r)
    } else {
        0.0
    };
    let dy = if fy < cy {
        cy - fy
    } else if fy > hi - r {
        fy - (hi - r)
    } else {
        0.0
    };
    if dx == 0.0 || dy == 0.0 {
        return true;
    }
    dx * dx + dy * dy <= r * r
}

/// Принадлежит ли точка растру буквы F (жёсткий контур, без сглаживания).
fn in_glyph(size: i32, x: i32, y: i32) -> bool {
    let (_, _, scale) = icon_metrics(size);
    let glyph_w = 5 * scale;
    let glyph_h = 7 * scale;
    let origin_x = (size - glyph_w) / 2;
    let origin_y = (size - glyph_h) / 2;
    if x < origin_x || x >= origin_x + glyph_w || y < origin_y || y >= origin_y + glyph_h {
        return false;
    }
    let gx = (x - origin_x) / scale;
    let gy = (y - origin_y) / scale;
    (F_GLYPH[gy as usize] >> (4 - gx as u32)) & 1 == 1
}

/// Пиксель значка в координатах сверху-вниз: цвет BGRA или None (прозрачно).
fn icon_pixel(size: i32, x: i32, y: i32) -> Option<[u8; 4]> {
    if in_glyph(size, x, y) {
        return Some(GLYPH_COLOR);
    }
    let mut inside = 0u32;
    let mut shade_sum = 0.0f32;
    let step = 1.0 / AA_SAMPLES as f32;
    for sy in 0..AA_SAMPLES {
        for sx in 0..AA_SAMPLES {
            let fx = x as f32 + (sx as f32 + 0.5) * step;
            let fy = y as f32 + (sy as f32 + 0.5) * step;
            if cap_contains_f(size, fx, fy) {
                inside += 1;
                shade_sum += cap_shade_factor(size, fy);
            }
        }
    }
    if inside == 0 {
        return None;
    }
    let shade = shade_sum / inside as f32;
    let alpha = ((inside as f32 / (AA_SAMPLES * AA_SAMPLES) as f32) * 255.0).round() as u8;
    Some([
        ((CAP_COLOR[0] as f32) * shade).round().clamp(0.0, 255.0) as u8,
        ((CAP_COLOR[1] as f32) * shade).round().clamp(0.0, 255.0) as u8,
        ((CAP_COLOR[2] as f32) * shade).round().clamp(0.0, 255.0) as u8,
        alpha,
    ])
}

//! Metadane wersji w pliku exe (Wlasciwosci -> Szczegoly, nazwa w Menedzerze zadan).
//!
//! Zapisuje zasob VERSIONINFO wprost do pliku `.res`, ktory linker MSVC przyjmuje bez `rc.exe`
//! i bez dodatkowych bibliotek. Uklad binarny: dokumentacja Win32 "Resource File Formats"
//! i "VS_VERSIONINFO". Numer wersji pochodzi z Cargo.toml.

use std::path::PathBuf;

const LANG_EN_US: u16 = 0x0409;
const CODEPAGE_UNICODE: u16 = 1200;

fn align4(bytes: &mut Vec<u8>) {
    bytes.resize(bytes.len().next_multiple_of(4), 0);
}

fn utf16z(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// Wezel VERSIONINFO: naglowek (dlugosc, dlugosc wartosci, typ), klucz, wartosc i wezly potomne.
fn node(key: &str, value: &[u8], value_len: u16, is_text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0, 0];
    out.extend(value_len.to_le_bytes());
    out.extend(u16::from(is_text).to_le_bytes());
    out.extend(utf16z(key));
    align4(&mut out);
    out.extend(value);
    for child in children {
        align4(&mut out);
        out.extend(child);
    }
    let len = (out.len() as u16).to_le_bytes();
    out[..2].copy_from_slice(&len);
    out
}

fn string(key: &str, text: &str) -> Vec<u8> {
    let value = utf16z(text);
    // Dlugosc tekstu liczona w znakach UTF-16, razem z zerem na koncu.
    node(key, &value, (value.len() / 2) as u16, true, &[])
}

fn version_info(version: &str) -> Vec<u8> {
    let part = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    let high = part("CARGO_PKG_VERSION_MAJOR") << 16 | part("CARGO_PKG_VERSION_MINOR");
    let low = part("CARGO_PKG_VERSION_PATCH") << 16;
    // VS_FIXEDFILEINFO: sygnatura, wersja struktury, wersja pliku i produktu, maska flag, flagi,
    // system (NT), typ (aplikacja), podtyp, data.
    let fixed = [0xFEEF_04BD, 0x0001_0000, high, low, high, low, 0x3F, 0, 0x0004_0004, 1, 0, 0, 0];
    let fixed: Vec<u8> = fixed.into_iter().flat_map(u32::to_le_bytes).collect();
    let strings = [
        string("CompanyName", "ArtCraft"),
        string("FileDescription", "ArtVitals"),
        string("FileVersion", version),
        string("InternalName", "art_vitals"),
        string("LegalCopyright", "Mozilla Public License 2.0"),
        string("OriginalFilename", "art_vitals.exe"),
        string("ProductName", "ArtVitals"),
        string("ProductVersion", version),
    ];
    let table = node(&format!("{LANG_EN_US:04X}{CODEPAGE_UNICODE:04X}"), &[], 0, true, &strings);
    let translation = [LANG_EN_US.to_le_bytes(), CODEPAGE_UNICODE.to_le_bytes()].concat();
    let children = [
        node("StringFileInfo", &[], 0, true, &[table]),
        node("VarFileInfo", &[], 0, true, &[node("Translation", &translation, 4, false, &[])]),
    ];
    node("VS_VERSION_INFO", &fixed, fixed.len() as u16, false, &children)
}

/// Naglowek zasobu z numerycznym typem i nazwa oraz dane.
fn resource(kind: u16, name: u16, flags: u16, language: u16, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for id in [0xFFFF, kind, 0xFFFF, name, 0, 0, flags, language] {
        out.extend(id.to_le_bytes());
    }
    out.extend([0; 8]);
    out.extend(data);
    align4(&mut out);
    out
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let version = std::env::var("CARGO_PKG_VERSION").expect("Cargo ustawia CARGO_PKG_VERSION");
    const RT_VERSION: u16 = 16;
    // Pusty zasob na poczatku oznacza 32-bitowy format pliku .res.
    let mut res = resource(0, 0, 0, 0, &[]);
    res.extend(resource(RT_VERSION, 1, 0x0030, LANG_EN_US, &version_info(&version)));
    let path = PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo ustawia OUT_DIR")).join("version.res");
    std::fs::write(&path, res).expect("zapis version.res");
    println!("cargo:rustc-link-arg-bins={}", path.display());
}

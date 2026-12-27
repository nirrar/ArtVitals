//! Raport HTML z nagrania: szablon `report.html` + dane sesji wstawione jako JSON.
//!
//! Wszystko (style, skrypt, dane) jest w jednym pliku, wiec raport dziala offline i mozna go wyslac.
//! Klatki ida jako base64 z f32, bo godzina gry to setki tysiecy liczb. Wykresy i statystyki
//! wybranego zakresu liczy skrypt w szablonie - definicje musza byc takie jak w `summarize`.

use std::fmt::Write as _;

use super::{FRAME_GAP_S, Session, display_name};
use crate::i18n::{Lang, current};
use crate::metrics::{Device, GpuLimit, Metric};

pub(super) const TEMPLATE: &str = include_str!("report.html");
const DATA_MARKER: &str = "__ARTVITALS_DATA__";

pub(super) fn render(session: &Session) -> String {
    TEMPLATE.replacen(DATA_MARKER, &data_json(session), 1)
}

fn data_json(session: &Session) -> String {
    let mut json = String::from("{");
    let lang = if current() == Lang::Pl { "pl" } else { "en" };
    let _ = write!(
        json,
        r#""version":{},"lang":"{lang}","game":{},"exe":{},"date":{},"duration":{:.3},"cpu":{},"gpu":{},"vramTotalMb":{},"ramTotalGb":{}"#,
        string(crate::VERSION),
        optional_string(session.game_name().map(display_name)),
        optional_string(session.game_name()),
        string(&session.date_text()),
        session.duration_s,
        optional_string(session.cpu_name.as_deref()),
        optional_string(session.gpu_name.as_deref()),
        number(session.vram_total_mb, 0),
        number(session.ram_total_gb, 1),
    );
    let times: Vec<String> = session.samples.iter().map(|s| format!("{:.2}", s.t)).collect();
    let _ = write!(json, r#","t":[{}],"metrics":{{"#, times.join(","));
    // FPS i lows raport liczy sam z klatek - probki z kart mialyby inne okno czasu.
    let recorded = Metric::ALL.into_iter().filter(|m| m.device() != Device::Game && !m.is_state() && session.values(*m).next().is_some());
    for (i, metric) in recorded.enumerate() {
        let values: Vec<String> = session.samples.iter().map(|s| number(s.values[metric.index()], 2)).collect();
        let (warn, crit) = metric.default_thresholds();
        let _ = write!(
            json,
            r#"{}{}:{{"label":{},"unit":{},"warn":{},"crit":{},"v":[{}]}}"#,
            if i > 0 { "," } else { "" },
            string(&metric.key()),
            string(metric.label()),
            string(metric.unit()),
            number(metric.has_thresholds().then_some(warn), 0),
            number(metric.has_thresholds().then_some(crit), 0),
            values.join(","),
        );
    }
    json.push('}');
    // Powod ograniczenia to slowo, a nie wielkosc - osobno, zeby nie liczyc mu sredniej.
    if session.values(Metric::GpuLimit).next().is_some() {
        let names: Vec<String> = GpuLimit::ALL.into_iter().map(|limit| string(limit.label())).collect();
        let values: Vec<String> = session.samples.iter().map(|s| number(s.values[Metric::GpuLimit.index()], 0)).collect();
        let _ = write!(json, r#","gpuLimit":{{"names":[{}],"v":[{}]}}"#, names.join(","), values.join(","));
    }
    let real: Vec<u8> = session.real.iter().map(|r| u8::from(*r)).collect();
    let bytes: Vec<u8> = session.frames.iter().flat_map(|(_, ms)| ms.to_le_bytes()).collect();
    let _ = write!(json, r#","frames":"{}","real":"{}","jumps":[{}]}}"#, base64(&bytes), base64(&real), jumps(session).join(","));
    json
}

/// Miejsca, w ktorych czas klatki nie wynika z sumy poprzednich (start, przerwa w grze): [indeks, sekunda].
/// Pomiedzy nimi skrypt odtwarza czas, dodajac kolejne czasy klatek.
fn jumps(session: &Session) -> Vec<String> {
    let mut expected = f32::NEG_INFINITY;
    let mut jumps = Vec::new();
    for (i, (t, ms)) in session.frames.iter().enumerate() {
        expected += ms / 1000.0;
        if (t - expected).abs() > FRAME_GAP_S {
            jumps.push(format!("[{i},{t:.4}]"));
            expected = *t;
        }
    }
    jumps
}

fn number(value: Option<f32>, decimals: usize) -> String {
    match value.filter(|v| v.is_finite()) {
        Some(value) => format!("{value:.decimals$}"),
        None => "null".to_owned(),
    }
}

fn optional_string(text: Option<&str>) -> String {
    text.map_or_else(|| "null".to_owned(), string)
}

/// Napis JSON bezpieczny wewnatrz znacznika <script> (nazwa pliku gry to dane z zewnatrz).
fn string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' | '<' | '>' | '&' | '\u{2028}' | '\u{2029}' | '\0'..='\x1f' => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            let digit = ALPHABET[(n >> (18 - 6 * i) & 63) as usize];
            out.push(if i <= chunk.len() { char::from(digit) } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::tests::session;
    use super::*;

    #[test]
    fn base64_matches_rfc_4648() {
        for (raw, encoded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(raw.as_bytes()), encoded);
        }
    }

    #[test]
    fn strings_cannot_close_the_script_tag() {
        assert_eq!(string("</script>\"\\"), r#""\u003c/script\u003e\u0022\u005c""#);
    }

    #[test]
    fn report_contains_data_and_no_marker() {
        let html = render(&session());
        assert!(!html.contains(DATA_MARKER) && html.contains(r#""game":"Game""#));
        assert!(html.contains(r#""gpu_load":{"#) && !html.contains(r#""cpu_load":{"#) && !html.contains(r#""fps":{"#));
        // Raport ma dzialac offline.
        assert!(!html.contains("src=\"http") && !html.contains("@import"));
    }

    #[test]
    fn jumps_mark_only_start_and_gaps() {
        let mut s = session();
        assert_eq!(jumps(&s), ["[0,0.0100]"]);
        for frame in &mut s.frames[100..] {
            frame.0 += 3.0;
        }
        assert_eq!(jumps(&s), ["[0,0.0100]", "[100,4.0100]"]);
    }
}

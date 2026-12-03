//! JavaScript deger anlamlari: `Number(x)`, `parseFloat`, `String(x)`, UTF-16 `slice`.
//!
//! WASM sinirinda degerler JSON ile tasinir. JSON'un ifade edemedigi `undefined`, `NaN` ve
//! `Infinity`, JS tarafinda nobetci nesnelere cevrilir (`{"\u0000u":1}`,
//! `{"\u0000n":"NaN"}`); burada geri cozulur ve cikista ayni bicimde kodlanir.

use serde_json::{Map, Number, Value, json};

pub const TANIMSIZ_ANAHTAR: &str = "\u{0}u";
pub const SAYI_ANAHTAR: &str = "\u{0}n";

/// Nobetci kodlu deger mi `undefined`?
pub fn tanimsiz_mi(v: &Value) -> bool {
    matches!(v, Value::Object(m) if m.len() == 1 && m.contains_key(TANIMSIZ_ANAHTAR))
}

/// Nobetci kodlu ozel sayi (`NaN`, `Infinity`, `-Infinity`).
pub fn ozel_sayi(v: &Value) -> Option<f64> {
    match v {
        Value::Object(m) if m.len() == 1 => match m.get(SAYI_ANAHTAR)?.as_str()? {
            "NaN" => Some(f64::NAN),
            "Infinity" => Some(f64::INFINITY),
            "-Infinity" => Some(f64::NEG_INFINITY),
            _ => None,
        },
        _ => None,
    }
}

/// `undefined` (nobetci).
pub fn tanimsiz() -> Value {
    json!({TANIMSIZ_ANAHTAR: 1})
}

/// JS sayisi -> JSON (sonsuz/NaN nobetciye).
pub fn sayi(x: f64) -> Value {
    if x.is_finite() {
        if x == x.trunc()
            && x.abs() < 9.007_199_254_740_992e15
            && !(x == 0.0 && x.is_sign_negative())
        {
            Value::Number(Number::from(x as i64))
        } else {
            Number::from_f64(x).map_or(Value::Null, Value::Number)
        }
    } else {
        let ad = if x.is_nan() {
            "NaN"
        } else if x > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        };
        json!({SAYI_ANAHTAR: ad})
    }
}

/// Deger "nullish" mi (`null` ya da `undefined`)?
pub fn bos_mu(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(x) => tanimsiz_mi(x),
    }
}

/// JS `typeof x === "number"` (NaN dahil).
pub fn sayi_mi(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        x => ozel_sayi(x),
    }
}

/// JS `typeof x === "object" && x !== null` (diziler dahil, nobetciler haric).
pub fn nesne_mi(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Array(_)) => true,
        Some(x @ Value::Object(_)) => !tanimsiz_mi(x) && ozel_sayi(x).is_none(),
        _ => false,
    }
}

/// Duz nesne (dizi degil).
pub fn sozluk(v: Option<&Value>) -> Option<&Map<String, Value>> {
    match v {
        Some(x @ Value::Object(m)) if nesne_mi(Some(x)) => Some(m),
        _ => None,
    }
}

/// JS dogruluk degeri.
pub fn dogru(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(x) => {
            if tanimsiz_mi(x) {
                false
            } else if let Some(s) = ozel_sayi(x) {
                !s.is_nan()
            } else {
                true
            }
        }
    }
}

pub fn bosluk(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{d}'
            | ' '
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

/// JS `String.prototype.trim`.
pub fn kirp(s: &str) -> &str {
    s.trim_matches(bosluk)
}

/// Ondalik sayi onekinin uzunlugu (`[+-]?(rakam*[.rakam*])([eE][+-]?rakam+)?`).
fn ondalik_onek(s: &[u8]) -> usize {
    let mut i = 0;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        i += 1;
    }
    let bas = i;
    while i < s.len() && s[i].is_ascii_digit() {
        i += 1;
    }
    let mut rakam = i > bas;
    if i < s.len() && s[i] == b'.' {
        let j = i + 1;
        let mut k = j;
        while k < s.len() && s[k].is_ascii_digit() {
            k += 1;
        }
        if k > j || rakam {
            rakam = rakam || k > j;
            i = k;
        }
    }
    if !rakam {
        return 0;
    }
    if i < s.len() && (s[i] == b'e' || s[i] == b'E') {
        let mut k = i + 1;
        if k < s.len() && (s[k] == b'+' || s[k] == b'-') {
            k += 1;
        }
        let r = k;
        while k < s.len() && s[k].is_ascii_digit() {
            k += 1;
        }
        if k > r {
            i = k;
        }
    }
    i
}

/// JS `parseFloat(metin)`.
pub fn parse_float(metin: &str) -> f64 {
    let s = metin.trim_start_matches(bosluk);
    for (on, deger) in [
        ("Infinity", f64::INFINITY),
        ("+Infinity", f64::INFINITY),
        ("-Infinity", f64::NEG_INFINITY),
    ] {
        if s.starts_with(on) {
            return deger;
        }
    }
    let n = ondalik_onek(s.as_bytes());
    if n == 0 {
        return f64::NAN;
    }
    s[..n].parse::<f64>().unwrap_or(f64::NAN)
}

/// JS `Number(metin)` (metin icin).
fn metin_sayi(metin: &str) -> f64 {
    let s = kirp(metin);
    if s.is_empty() {
        return 0.0;
    }
    match s {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    let k = s.to_ascii_lowercase();
    for (on, taban) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(r) = k.strip_prefix(on) {
            return if !r.is_empty() && r.chars().all(|c| c.is_digit(taban)) {
                u128::from_str_radix(r, taban).map_or(f64::INFINITY, |x| x as f64)
            } else {
                f64::NAN
            };
        }
    }
    if ondalik_onek(s.as_bytes()) == s.len() {
        s.parse::<f64>().unwrap_or(f64::NAN)
    } else {
        f64::NAN
    }
}

/// JS `Number(x)` (unary `+x`).
pub fn number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => *b as u8 as f64,
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => metin_sayi(s),
        Some(Value::Array(a)) => match a.len() {
            0 => 0.0,
            1 => metin_sayi(&string(Some(&a[0]))),
            _ => f64::NAN,
        },
        Some(x) => ozel_sayi(x).unwrap_or(f64::NAN),
    }
}

/// JS `Number.prototype.toString()` (10 tabani).
pub fn sayi_metni(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if x == 0.0 {
        return "0".into();
    }
    let isaret = if x < 0.0 { "-" } else { "" };
    let e = format!("{:e}", x.abs());
    let (mantis, us) = e.split_once('e').expect("ussel");
    let rakamlar: String = mantis.chars().filter(|c| *c != '.').collect();
    let k = rakamlar.len() as i64;
    let n = us.parse::<i64>().expect("us") + 1;
    let govde = if k <= n && n <= 21 {
        format!("{rakamlar}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &rakamlar[..n as usize], &rakamlar[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{rakamlar}", "0".repeat((-n) as usize))
    } else {
        let us = n - 1;
        let us = if us >= 0 {
            format!("+{us}")
        } else {
            us.to_string()
        };
        if k == 1 {
            format!("{rakamlar}e{us}")
        } else {
            format!("{}.{}e{us}", &rakamlar[..1], &rakamlar[1..])
        }
    };
    format!("{isaret}{govde}")
}

/// JS `String(x)`.
pub fn string(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => sayi_metni(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| {
                if bos_mu(Some(x)) {
                    String::new()
                } else {
                    string(Some(x))
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(x) => {
            if tanimsiz_mi(x) {
                "undefined".into()
            } else if let Some(s) = ozel_sayi(x) {
                sayi_metni(s)
            } else {
                "[object Object]".into()
            }
        }
    }
}

/// UTF-16 kod birimi uzunlugu (`s.length`).
pub fn uzunluk(s: &str) -> usize {
    s.encode_utf16().count()
}

/// JS `s.slice(0, n)` (UTF-16). Ikiye bolunen vekil cifti (emoji) dusurulur.
pub fn dilim(s: &str, n: usize) -> String {
    let mut o = String::new();
    let mut say = 0;
    for c in s.chars() {
        let w = c.len_utf16();
        if say + w > n {
            break;
        }
        say += w;
        o.push(c);
    }
    o
}

/// `Array.isArray(x) ? x.slice(0, n) : []`.
pub fn dizi(v: Option<&Value>, n: usize) -> &[Value] {
    match v {
        Some(Value::Array(a)) => &a[..a.len().min(n)],
        _ => &[],
    }
}

/// `x.length` (dizi / metin) — diger tipler icin `None` (`.length` undefined).
pub fn length(v: Option<&Value>) -> Option<usize> {
    match v? {
        Value::Array(a) => Some(a.len()),
        Value::String(s) => Some(uzunluk(s)),
        _ => None,
    }
}

/// `Object.keys(x)` (duz nesne; dizi ve metin icin indeksler).
pub fn anahtarlar(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => (0..a.len()).map(|i| i.to_string()).collect(),
        Some(Value::String(s)) => (0..uzunluk(s)).map(|i| i.to_string()).collect(),
        Some(x @ Value::Object(m)) if nesne_mi(Some(x)) => js_anahtar_sirasi(m),
        _ => Vec::new(),
    }
}

/// JS nesne anahtar sirasi: once dizi-indeksi anahtarlar (artan), sonra ekleme sirasi.
pub fn js_anahtar_sirasi(m: &Map<String, Value>) -> Vec<String> {
    let indeks = |k: &str| -> Option<u32> {
        if k == "0"
            || (!k.starts_with('0') && !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()))
        {
            k.parse::<u32>().ok().filter(|n| *n < u32::MAX)
        } else {
            None
        }
    };
    let mut sayisal: Vec<(u32, String)> = m
        .keys()
        .filter_map(|k| indeks(k).map(|n| (n, k.clone())))
        .collect();
    sayisal.sort();
    let mut o: Vec<String> = sayisal.into_iter().map(|x| x.1).collect();
    o.extend(m.keys().filter(|k| indeks(k).is_none()).cloned());
    o
}

/// Cikis nesnesi: JS sirasiyla yeniden kurulur (sayisal anahtarlar once).
pub fn js_sirali(m: Map<String, Value>) -> Map<String, Value> {
    let sira = js_anahtar_sirasi(&m);
    let mut m = m;
    sira.into_iter()
        .filter_map(|k| m.remove(&k).map(|v| (k, v)))
        .collect()
}

/// JS `Math.min(a, b)` (NaN yayilir).
pub fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// JS `Math.max(a, b)` (NaN yayilir).
pub fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn sayi_metni_js_ile_ayni() {
        for (x, b) in [
            (1.0, "1"),
            (0.1, "0.1"),
            (1e21, "1e+21"),
            (1.5e-7, "1.5e-7"),
            (123456789012345680000.0, "123456789012345680000"),
            (-0.000001, "-0.000001"),
            (1e-7, "1e-7"),
            (12.5, "12.5"),
        ] {
            assert_eq!(sayi_metni(x), b);
        }
    }

    #[test]
    fn parse_float_ve_number() {
        assert_eq!(parse_float("  12.5abc"), 12.5);
        assert_eq!(parse_float(".5"), 0.5);
        assert_eq!(parse_float("5."), 5.0);
        assert!(parse_float("abc").is_nan());
        assert!(parse_float(".").is_nan());
        assert_eq!(parse_float("1e3x"), 1000.0);
        assert_eq!(parse_float("1ex"), 1.0);
        assert_eq!(number(Some(&json!(" 12 "))), 12.0);
        assert_eq!(number(Some(&json!(""))), 0.0);
        assert!(number(Some(&json!("12a"))).is_nan());
        assert_eq!(number(Some(&json!("0x1f"))), 31.0);
        assert_eq!(number(Some(&json!(true))), 1.0);
        assert_eq!(number(Some(&json!([" 7"]))), 7.0);
        assert!(number(None).is_nan());
    }

    #[test]
    fn dilim_utf16() {
        assert_eq!(dilim("💳abc", 3), "💳a");
        assert_eq!(dilim("💳", 1), "");
        assert_eq!(uzunluk("💳"), 2);
    }
}

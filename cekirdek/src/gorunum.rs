//! Liste mantigi: tarih farki, kova (`bucket`), sonraki adim, metrikler, metin yardimcilari.
//!
//! "Bugun" JS'te yerel saatle hesaplanir ve parametre olarak gelir (`YYYY-MM-DD`).
//! Tarih okuma V8 `new Date("YYYY-MM-DDT00:00:00")` kurallarini izler: ay 1-12, gun 1-31
//! (ay sonunu asan gun sonraki aya tasar), aksi halde gecersiz (`NaN`).

use serde_json::{Value, json};

use crate::js::{self, dogru, number, string};

/// Takvim gunu -> 1970-01-01'den gun sayisi (proleptik Gregoryen).
fn gun_no(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Gun sayisi -> (yil, ay, gun).
fn takvim(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// `new Date(s + "T00:00:00")` -> gun sayisi; gecersizse `None`.
pub fn tarih_gun(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let bicim = b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, x)| i == 4 || i == 7 || x.is_ascii_digit());
    if !bicim {
        return None;
    }
    let (y, m, d): (i64, i64, i64) = (
        s[..4].parse().ok()?,
        s[5..7].parse().ok()?,
        s[8..].parse().ok()?,
    );
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| gun_no(y, m, 1) + d - 1)
}

fn gun_metni(z: i64) -> String {
    let (y, m, d) = takvim(z);
    format!("{y}-{m:02}-{d:02}")
}

/// `diff(date)`: bugun - tarih (gun); gecersizse `NaN`.
pub fn diff(tarih: Option<&Value>, bugun: &str) -> f64 {
    let t = if dogru(tarih) {
        string(tarih)
    } else {
        bugun.to_string()
    };
    match (tarih_gun(bugun), tarih_gun(&t)) {
        (Some(a), Some(b)) => (a - b) as f64,
        _ => f64::NAN,
    }
}

/// `addDays(n, base)`: `YYYY-MM-DD`; gecersizse `NaN-NaN-NaN`.
pub fn add_days(n: Option<&Value>, temel: &str) -> String {
    // `d.setDate(d.getDate() + n)`: ToIntegerOrInfinity(gun + n); tarih siniri +-1e8 gun.
    let k = number(n);
    let Some(z) = tarih_gun(temel) else {
        return "NaN-NaN-NaN".into();
    };
    let gun = takvim(z).2;
    let yeni = (gun as f64 + k).trunc();
    let sonuc = z - gun + yeni as i64;
    if !yeni.is_finite() || yeni.abs() > 4e8 || sonuc.abs() > 100_000_000 {
        return "NaN-NaN-NaN".into();
    }
    gun_metni(sonuc)
}

/// `fmt(v)`: `tr-TR` kisa tarih (`GG.AA.YYYY`); bos -> `-`.
pub fn fmt(v: Option<&Value>) -> String {
    if !dogru(v) {
        return "-".into();
    }
    match tarih_gun(&string(v)) {
        Some(z) => {
            let (y, m, d) = takvim(z);
            format!("{d:02}.{m:02}.{y}")
        }
        None => "Invalid Date".into(),
    }
}

fn alan<'a>(c: Option<&'a Value>, k: &str) -> Option<&'a Value> {
    js::sozluk(c).and_then(|m| m.get(k))
}

fn esit(c: Option<&Value>, k: &str, s: &str) -> bool {
    matches!(alan(c, k), Some(Value::String(x)) if x == s)
}

fn randevu(c: Option<&Value>) -> String {
    let a = alan(c, "appointmentDate");
    if dogru(a) { string(a) } else { String::new() }
}

pub fn is_today_appointment(c: Option<&Value>, bugun: &str) -> bool {
    esit(c, "status", "appointment") && randevu(c) == bugun
}

/// Musterinin listedeki kovasi.
pub fn bucket(c: Option<&Value>, bugun: &str) -> &'static str {
    if esit(c, "status", "won") {
        return "won";
    }
    if is_today_appointment(c, bugun) {
        return "appointment";
    }
    let hatirlat = alan(c, "reminder");
    if dogru(hatirlat) && diff(hatirlat, bugun) > 0.0 {
        return "overdue";
    }
    if esit(c, "reminder", bugun) {
        return "today";
    }
    if esit(c, "status", "appointment") {
        return "appointment";
    }
    if esit(c, "status", "new") {
        return "new";
    }
    "all"
}

/// Musteri icin sonraki adim onerisi.
pub fn next_action(c: Option<&Value>, bugun: &str) -> String {
    if esit(c, "status", "won") {
        return "Teşekkür mesajı at, müşteri ilişkisini koru.".into();
    }
    if bucket(c, bugun) == "overdue" {
        return "Gecikmiş takip: şimdi WhatsApp veya ara.".into();
    }
    if esit(c, "status", "new") {
        return "İlk temas: WhatsApp ile hızlı dönüş yap.".into();
    }
    if esit(c, "status", "contacted") {
        return "Appointment öner ve uygun saat netleştir.".into();
    }
    if esit(c, "status", "appointment") {
        let r = randevu(c);
        return if r == bugun {
            "Bugünkü appointment: müşteri gelmeden önce teyit et.".into()
        } else {
            format!(
                "Appointment tarihi: {}. Tarihten önce teyit et.",
                fmt(Some(&json!(r)))
            )
        };
    }
    "Takipte: randevu veya ayırma öner.".into()
}

/// Ozet sayaclari.
pub fn metrics(musteriler: Option<&Value>, bugun: &str) -> Value {
    let cs: &[Value] = match musteriler {
        Some(Value::Array(a)) => a,
        _ => &[],
    };
    let say = |f: &dyn Fn(Option<&Value>) -> bool| cs.iter().filter(|c| f(Some(c))).count();
    let durum = |s: &'static str| move |c: Option<&Value>| esit(c, "status", s);
    let kova = |s: &'static str| move |c: Option<&Value>| bucket(c, bugun) == s;
    json!({
        "total": cs.len(), "new": say(&durum("new")), "today": say(&kova("today")),
        "overdue": say(&kova("overdue")), "won": say(&durum("won")), "contacted": say(&durum("contacted")),
        "followup": say(&durum("followup")), "appointment": say(&durum("appointment")),
        "appointmentToday": say(&|c| is_today_appointment(c, bugun)),
        "open": say(&|c| !esit(c, "status", "won")),
    })
}

/// Bugunku outreach sayisi.
pub fn outreach_today(c: Option<&Value>, bugun: &str) -> f64 {
    if !esit(c, "outreachDate", bugun) {
        return 0.0;
    }
    let v = alan(c, "outreachToday");
    if dogru(v) { number(v) } else { 0.0 }
}

/// Turkce kucuk harf (`toLocaleLowerCase("tr")`).
pub fn tr_kucuk(s: &str) -> String {
    s.replace("I\u{307}", "i")
        .replace('İ', "i")
        .replace('I', "ı")
        .to_lowercase()
}

/// Arama icin normalize metin.
pub fn normalize_text(v: Option<&Value>) -> String {
    let s = if dogru(v) { string(v) } else { String::new() };
    js::kirp(&tr_kucuk(&s)).to_string()
}

/// "Ece" eski adi "Safa"ya cevrilir; bos ad "Safa".
pub fn normalize_advisor_name(v: Option<&Value>) -> String {
    let s = if dogru(v) { string(v) } else { String::new() };
    let s = js::kirp(&s);
    if s == "Ece" || s.is_empty() {
        "Safa".into()
    } else {
        s.into()
    }
}

/// Not ve urun metninden etiketler.
pub fn tagify(t: Option<&Value>) -> Value {
    let s = if dogru(t) {
        // "VIP"/"RING"/"GIFT" tr kucuk harfte "vıp"/"rıng"/"gıft" olur; eslesme icin ı -> i.
        tr_kucuk(&string(t)).replace('ı', "i")
    } else {
        String::new()
    };
    let mut o = Vec::new();
    if s.contains("vip") {
        o.push("vip");
    }
    if s.contains("hediye") || s.contains("gift") {
        o.push("hediye");
    }
    if s.contains("alyans") || s.contains("wedding") {
        o.push("alyans");
    }
    if s.contains("ring") || s.contains("yüzük") {
        o.push("ring");
    }
    json!(o)
}

/// WhatsApp numarasi: `90` + son 10 rakam.
pub fn phone_digits(p: Option<&Value>) -> String {
    let s = if dogru(p) { string(p) } else { String::new() };
    let d: Vec<char> = s.chars().filter(char::is_ascii_digit).collect();
    let son: String = d[d.len().saturating_sub(10)..].iter().collect();
    format!("90{son}")
}

/// Toplu kova (liste siralamasi tek cagriyla).
pub fn buckets(liste: Option<&Value>, bugun: &str) -> Value {
    match liste {
        Some(Value::Array(a)) => {
            json!(a.iter().map(|c| bucket(Some(c), bugun)).collect::<Vec<_>>())
        }
        _ => json!([]),
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn tarih_v8_kurallari() {
        assert_eq!(add_days(Some(&json!(0)), "2026-02-30"), "2026-03-02");
        assert_eq!(add_days(Some(&json!(3)), "2026-12-30"), "2027-01-02");
        assert_eq!(add_days(Some(&json!(-1)), "2024-03-01"), "2024-02-29");
        assert_eq!(add_days(Some(&json!(1)), "2026-13-01"), "NaN-NaN-NaN");
        assert_eq!(add_days(Some(&json!(-0.5)), "2026-03-01"), "2026-02-28");
        assert_eq!(diff(Some(&json!("2026-03-01")), "2026-03-09"), 8.0);
        assert!(diff(Some(&json!("x")), "2026-03-09").is_nan());
        assert_eq!(fmt(Some(&json!("2026-03-09"))), "09.03.2026");
        assert_eq!(fmt(Some(&json!(""))), "-");
    }

    #[test]
    fn kova_ve_metin() {
        let b = "2026-03-09";
        assert_eq!(bucket(Some(&json!({"status": "won"})), b), "won");
        assert_eq!(
            bucket(
                Some(&json!({"status": "followup", "reminder": "2026-03-01"})),
                b
            ),
            "overdue"
        );
        assert_eq!(
            bucket(Some(&json!({"status": "followup", "reminder": b})), b),
            "today"
        );
        assert_eq!(
            bucket(
                Some(&json!({"status": "appointment", "appointmentDate": b})),
                b
            ),
            "appointment"
        );
        assert_eq!(
            next_action(
                Some(&json!({"status": "appointment", "appointmentDate": "2026-04-01"})),
                b
            ),
            "Appointment tarihi: 01.04.2026. Tarihten önce teyit et."
        );
        assert_eq!(normalize_text(Some(&json!(" IŞIK İz "))), "ışık iz");
        assert_eq!(normalize_advisor_name(Some(&json!(" Ece "))), "Safa");
        // v2.5 duzeltmesi: buyuk harf de eslesir.
        assert_eq!(
            tagify(Some(&json!("VIP Hediye YÜZÜK GIFT RING"))),
            json!(["vip", "hediye", "ring"])
        );
        assert_eq!(tagify(Some(&json!("vip"))), json!(["vip"]));
        assert_eq!(
            phone_digits(Some(&json!("+90 (532) 111 22 33"))),
            "905321112233"
        );
    }
}

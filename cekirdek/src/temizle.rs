//! Uzak (Drive) veri temizligi: musteri / gorev beyaz listesi, yabanci sema tespiti, supheli veri.
//!
//! Bilinmeyen alanlar KORUNUR (veri kaybi olmasin), ama tipler zorlanir.

use serde_json::{Map, Value, json};

use crate::js::{self, dilim, dogru, number, sayi, string};

pub const CUST_STATUS: [&str; 5] = ["new", "contacted", "appointment", "followup", "won"];
const YABANCI_ANAHTARLAR: [&str; 8] = [
    "expenses",
    "incomes",
    "incomeEntries",
    "debts",
    "budgets",
    "recurring",
    "savings",
    "budgetProfiles",
];

/// Uzak veri baska bir uygulamanin (Para Takip) semasina mi benziyor?
pub fn looks_foreign(raw: Option<&Value>) -> bool {
    match js::sozluk(raw) {
        Some(m) if !matches!(raw, Some(Value::Array(_))) => {
            YABANCI_ANAHTARLAR.iter().any(|k| m.contains_key(*k))
        }
        _ => false,
    }
}

/// `v == null ? "" : String(v).slice(0, max)`
pub fn s_str(v: Option<&Value>, max: usize) -> String {
    if js::bos_mu(v) {
        String::new()
    } else {
        dilim(&string(v), max)
    }
}

/// `list.indexOf(v) >= 0 ? v : def` (katı esitlik: yalniz metin eslesir).
pub fn s_enum(v: Option<&Value>, liste: &[&str], varsayilan: Value) -> Value {
    match v {
        Some(Value::String(s)) if liste.contains(&s.as_str()) => json!(s),
        _ => varsayilan,
    }
}

/// `YYYY-MM-DD` bicimi (aralik denetlenmez) ya da `""`.
pub fn s_date(v: Option<&Value>) -> String {
    let s = if js::dogru(v) {
        string(v)
    } else {
        String::new()
    };
    let b = s.as_bytes();
    let ok = b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, x)| i == 4 || i == 7 || x.is_ascii_digit());
    if ok { s } else { String::new() }
}

/// `Number(v)` sonluysa [min, max]'e kirpilir; aksi halde 0.
pub fn s_num(v: Option<&Value>, min: f64, max: f64) -> f64 {
    let n = number(v);
    if n.is_finite() {
        js::min(max, js::max(min, n))
    } else {
        0.0
    }
}

fn ayikla(s: &str, izin: impl Fn(char) -> bool) -> String {
    s.chars().filter(|c| izin(*c)).collect()
}

fn metin_listesi(v: Option<&Value>, ilk: bool, n: usize, max: usize) -> Value {
    let Some(Value::Array(a)) = v else {
        return json!([]);
    };
    let dilim_: &[Value] = if ilk {
        &a[..a.len().min(n)]
    } else {
        &a[a.len().saturating_sub(n)..]
    };
    Value::Array(
        dilim_
            .iter()
            .map(|x| s_str(Some(x), max))
            .filter(|s| !s.is_empty())
            .map(Value::String)
            .collect(),
    )
}

fn kopya(c: Option<&Value>) -> Option<Map<String, Value>> {
    match c {
        Some(Value::Object(m)) if js::nesne_mi(c) => Some(m.clone()),
        _ => None,
    }
}

/// Musteri kaydini temizler; gecersizse `null`.
pub fn sanitize_customer(c: Option<&Value>) -> Value {
    let Some(mut o) = kopya(c) else {
        return Value::Null;
    };
    let al = |o: &Map<String, Value>, k: &str| o.get(k).cloned();
    let id = ayikla(&s_str(al(&o, "id").as_ref(), 40), |c| {
        c.is_ascii_alphanumeric() || c == '_' || c == '-'
    });
    o.insert("id".into(), json!(id));
    let ad = js::kirp(&s_str(al(&o, "name").as_ref(), 80)).to_string();
    o.insert("name".into(), json!(ad));
    if id.is_empty() || ad.is_empty() {
        return Value::Null;
    }
    let tel = ayikla(&s_str(al(&o, "phone").as_ref(), 24), |c| {
        c.is_ascii_digit() || matches!(c, '+' | '(' | ')' | ' ')
    });
    o.insert("phone".into(), json!(tel));
    let durum = s_enum(o.get("status"), &CUST_STATUS, json!("new"));
    o.insert("status".into(), durum);
    let vip = o.get("priority") == Some(&json!("vip"));
    o.insert("priority".into(), json!(if vip { "vip" } else { "normal" }));
    for k in ["appointmentDate", "reminder", "visitDate"] {
        let d = s_date(o.get(k));
        o.insert(k.into(), json!(d));
    }
    for (k, n) in [("note", 1000), ("sku", 120), ("advisor", 60)] {
        let s = s_str(o.get(k), n);
        o.insert(k.into(), json!(s));
    }
    for k in ["outreachTotal", "outreachToday"] {
        let x = s_num(o.get(k), 0.0, 100000.0);
        o.insert(k.into(), sayi(x));
    }
    let d = s_date(o.get("outreachDate"));
    o.insert("outreachDate".into(), json!(d));
    let t = metin_listesi(o.get("tags"), true, 20, 30);
    o.insert("tags".into(), t);
    let h = metin_listesi(o.get("history"), false, 50, 120);
    o.insert("history".into(), h);
    Value::Object(js::js_sirali(o))
}

/// Gorev kaydini temizler; gecersizse `null`.
pub fn sanitize_todo(t: Option<&Value>) -> Value {
    let Some(mut o) = kopya(t) else {
        return Value::Null;
    };
    let id = s_str(o.get("id"), 40);
    o.insert("id".into(), json!(id));
    let metin = js::kirp(&s_str(o.get("text"), 300)).to_string();
    o.insert("text".into(), json!(metin));
    if id.is_empty() || metin.is_empty() {
        return Value::Null;
    }
    for (k, n) in [("customerId", 40), ("customerName", 80), ("advisor", 60)] {
        let s = s_str(o.get(k), n);
        o.insert(k.into(), json!(s));
    }
    let d = s_date(o.get("dueDate"));
    o.insert("dueDate".into(), json!(d));
    let bitti = dogru(o.get("done"));
    o.insert("done".into(), json!(bitti));
    let d = s_date(o.get("createdAt"));
    o.insert("createdAt".into(), json!(d));
    Value::Object(js::js_sirali(o))
}

/// `{data: {customers, todos}, dropped}`; gecersizse `{data: null, dropped: 0}`.
pub fn sanitize_remote(raw: Option<&Value>) -> Value {
    let musteri = match raw {
        Some(Value::Object(m)) if js::nesne_mi(raw) => match m.get("customers") {
            Some(Value::Array(a)) => Some((a, m.get("todos"))),
            _ => None,
        },
        _ => None,
    };
    let Some((liste, todos)) = musteri else {
        return json!({"data": null, "dropped": 0});
    };
    let mut dropped = 0u64;
    let mut cs = Vec::new();
    for c in liste.iter().take(3000) {
        match sanitize_customer(Some(c)) {
            Value::Null => dropped += 1,
            o => cs.push(o),
        }
    }
    let mut ts = Vec::new();
    if let Some(Value::Array(a)) = todos {
        for t in a.iter().take(3000) {
            match sanitize_todo(Some(t)) {
                Value::Null => dropped += 1,
                o => ts.push(o),
            }
        }
    }
    json!({"data": {"customers": cs, "todos": ts}, "dropped": dropped})
}

/// Uzak veri yereli silmeye calisiyorsa: `empty_remote` | `tiny_remote` | `null`.
pub fn remote_suspicious(remote: Option<&Value>, local: Option<&Value>) -> Value {
    let say = |v: Option<&Value>| -> Option<f64> {
        let c = v
            .filter(|x| dogru(Some(x)))
            .and_then(|x| js::sozluk(Some(x)))
            .and_then(|m| m.get("customers"))
            .filter(|x| dogru(Some(x)));
        match c {
            None => Some(0.0),
            Some(x) => js::length(Some(x)).map(|n| n as f64),
        }
    };
    let (rc, lc) = (say(remote), say(local));
    if rc == Some(0.0) && lc.is_some_and(|l| l > 0.0) {
        return json!("empty_remote");
    }
    if let (Some(r), Some(l)) = (rc, lc)
        && r > 0.0
        && l >= 10.0
        && r < l * 0.3
    {
        return json!("tiny_remote");
    }
    Value::Null
}

/// Yerelde musteri ya da gorev var mi?
pub fn local_state_has_data(state: Option<&Value>) -> bool {
    let n = |k: &str| {
        js::length(
            js::sozluk(state)
                .and_then(|m| m.get(k))
                .filter(|x| dogru(Some(x))),
        )
        .unwrap_or(0)
    };
    n("customers") > 0 || n("todos") > 0
}

//! Tiffany Lead Tracker (Rust -> WebAssembly): uygulamanin tamami.
//!
//! - `arayuz`  : uygulama durumu + olay isleme (Elm tarzi; yan etkiler liste olarak doner)
//! - `cizim`   : HTML uretimi (KPI, listeler, kartlar, AI sohbeti, CA Excel raporu)
//! - `surucu`  : Drive senkronu (guvenli protokol) + DeepSeek AI sohbeti
//! - `temizle` : Drive verisi temizligi, yabanci sema tespiti, supheli veri, bos veri korumasi
//! - `gorunum` : tarih farki, kova, sonraki adim, metrikler, Turkce metin, etiket, telefon
//!
//! JS tarafinda yalniz ince bir kopru kalir (DOM olaylarini iletir, yan etkileri uygular).
//! WASM girisleri: `uy_olay(olay_json) -> etkiler_json` (arayuz) ve
//! `pk_cagir(ad, argumanlar_json) -> sonuc_json` (tek fonksiyon; esdegerlik testi icin, bkz. `js`).

pub mod arayuz;
pub mod cizim;
pub mod gorunum;
pub mod js;
pub mod surucu;
pub mod temizle;

use serde_json::{Value, json};

/// Ada gore cekirdek fonksiyonunu calistirir; `args` JS argumanlarinin dizisidir.
pub fn cagir(ad: &str, args: &[Value]) -> Result<Value, String> {
    let a = |i: usize| args.get(i).filter(|v| !js::tanimsiz_mi(v));
    let bugun = js::string(a(1));
    Ok(match ad {
        "looksForeign" => json!(temizle::looks_foreign(a(0))),
        "sStr" => json!(temizle::s_str(a(0), js::number(a(1)) as usize)),
        "sDate" => json!(temizle::s_date(a(0))),
        "sNum" => js::sayi(temizle::s_num(a(0), js::number(a(1)), js::number(a(2)))),
        "sanitizeCustomer" => temizle::sanitize_customer(a(0)),
        "sanitizeTodo" => temizle::sanitize_todo(a(0)),
        "sanitizeRemote" => temizle::sanitize_remote(a(0)),
        "remoteSuspicious" => temizle::remote_suspicious(a(0), a(1)),
        "localStateHasData" => json!(temizle::local_state_has_data(a(0))),
        "diff" => js::sayi(gorunum::diff(a(0), &bugun)),
        "addDays" => json!(gorunum::add_days(a(0), &bugun)),
        "fmt" => json!(gorunum::fmt(a(0))),
        "isTodayAppointment" => json!(gorunum::is_today_appointment(a(0), &bugun)),
        "bucket" => json!(gorunum::bucket(a(0), &bugun)),
        "buckets" => gorunum::buckets(a(0), &bugun),
        "nextAction" => json!(gorunum::next_action(a(0), &bugun)),
        "metrics" => gorunum::metrics(a(0), &bugun),
        "outreachToday" => js::sayi(gorunum::outreach_today(a(0), &bugun)),
        "normalizeText" => json!(gorunum::normalize_text(a(0))),
        "normalizeAdvisorName" => json!(gorunum::normalize_advisor_name(a(0))),
        "tagify" => gorunum::tagify(a(0)),
        "phoneDigits" => json!(gorunum::phone_digits(a(0))),
        _ => return Err(format!("bilinmeyen cekirdek fonksiyonu: {ad}")),
    })
}

/// Tum cagrilabilir fonksiyon adlari.
pub const FONKSIYONLAR: &[&str] = &[
    "looksForeign",
    "sStr",
    "sDate",
    "sNum",
    "sanitizeCustomer",
    "sanitizeTodo",
    "sanitizeRemote",
    "remoteSuspicious",
    "localStateHasData",
    "diff",
    "addDays",
    "fmt",
    "isTodayAppointment",
    "bucket",
    "buckets",
    "nextAction",
    "metrics",
    "outreachToday",
    "normalizeText",
    "normalizeAdvisorName",
    "tagify",
    "phoneDigits",
];

// ─── WASM disa aktarimi ───
/// `n` baytlik tampon ayirir (JS bu tampona girdi yazar).
#[unsafe(no_mangle)]
pub extern "C" fn pk_ayir(n: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(n.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// `pk_ayir` / `pk_cagir` tamponunu birakir.
///
/// # Safety
/// `p`, `pk_ayir(n)` ya da `pk_cagir` sonucundan gelmeli ve bir kez birakilmali.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pk_birak(p: *mut u8, n: usize) {
    if !p.is_null() {
        drop(unsafe { Vec::from_raw_parts(p, 0, n.max(1)) });
    }
}

/// Cikti degerini yeni tampona yazar: `(isaretci << 32) | uzunluk`.
fn paketle(cikti: &Value) -> u64 {
    let mut b = serde_json::to_vec(cikti)
        .unwrap_or_default()
        .into_boxed_slice();
    let (ptr, len) = (b.as_mut_ptr(), b.len());
    std::mem::forget(b);
    ((ptr as u64) << 32) | len as u64
}

/// Girdi: `{"ad": "...", "args": [...]}` (UTF-8 JSON). Cikti: `{"ok": deger}` ya da `{"hata": "..."}`.
/// Donus: `(isaretci << 32) | uzunluk` (cikti tamponu `pk_birak` ile birakilir).
///
/// # Safety
/// `p`/`n`, JS'in `pk_ayir` ile ayirip doldurdugu tampon olmali.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pk_cagir(p: *const u8, n: usize) -> u64 {
    let girdi = unsafe { std::slice::from_raw_parts(p, n) };
    let cikti = match serde_json::from_slice::<Value>(girdi) {
        Ok(v) => {
            let ad = v["ad"].as_str().unwrap_or_default();
            let args = v["args"].as_array().cloned().unwrap_or_default();
            match cagir(ad, &args) {
                Ok(s) => json!({"ok": s}),
                Err(e) => json!({"hata": e}),
            }
        }
        Err(e) => json!({"hata": format!("gecersiz JSON: {e}")}),
    };
    paketle(&cikti)
}

/// Arayuz olayi. Girdi: `{"olay", "veri", "ortam": {"bugun", "simdi", "rastgele"}}`.
/// Cikti: `{"etkiler": [...]}` ya da `{"hata": "..."}` (bkz. `arayuz`).
///
/// # Safety
/// `p`/`n`, JS'in `pk_ayir` ile ayirip doldurdugu tampon olmali.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uy_olay(p: *const u8, n: usize) -> u64 {
    let girdi = unsafe { std::slice::from_raw_parts(p, n) };
    let cikti = match serde_json::from_slice::<Value>(girdi) {
        Ok(v) => arayuz::olay_isle(&v),
        Err(e) => json!({"hata": format!("gecersiz JSON: {e}")}),
    };
    paketle(&cikti)
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn her_fonksiyon_cagrilabilir() {
        for ad in FONKSIYONLAR {
            assert!(cagir(ad, &[]).is_ok(), "{ad}");
        }
        assert!(cagir("yok", &[]).is_err());
    }

    #[test]
    fn temizlik() {
        let r = temizle::sanitize_remote(Some(&json!({"customers": [
            {"id": "a<1>", "name": " Ayşe ", "phone": "0532-111", "status": "kotu", "priority": "VIP",
             "tags": ["vip", "", 5], "history": ["x"], "bilinmeyen": 1},
            {"id": "", "name": "x"}], "todos": [{"id": 1, "text": " ara "}, {"id": "2"}]})));
        let c = &r["data"]["customers"][0];
        assert_eq!(
            (c["id"].as_str(), c["name"].as_str(), c["phone"].as_str()),
            (Some("a1"), Some("Ayşe"), Some("0532111"))
        );
        assert_eq!(
            (c["status"].as_str(), c["priority"].as_str()),
            (Some("new"), Some("normal"))
        );
        assert_eq!(c["tags"], json!(["vip", "5"]));
        assert_eq!(c["bilinmeyen"], json!(1));
        assert_eq!(r["data"]["todos"][0]["id"], json!("1"));
        assert_eq!(r["dropped"], json!(2));
        assert!(temizle::looks_foreign(Some(&json!({"expenses": []}))));
        assert_eq!(
            temizle::remote_suspicious(
                Some(&json!({"customers": []})),
                Some(&json!({"customers": [1]}))
            ),
            json!("empty_remote")
        );
        assert!(!temizle::local_state_has_data(Some(
            &json!({"customers": [], "todos": []})
        )));
    }
}

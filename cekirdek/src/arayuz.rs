//! Uygulama durumu ve olay isleme (Elm tarzi).
//!
//! JS koprusu her DOM olayini `uy_olay` ile buraya iletir: `{olay, veri, ortam}`.
//! `ortam` o anin yerel gunu (`YYYY-MM-DD`), `Date.now()` ve `Math.random()` degeridir.
//! Yanit, koprunun sirayla uyguladigi yan etkilerin listesidir: `{"etkiler": [...]}`.
//!
//! Etki turleri (`t`):
//! `html`, `metin`, `sinif`, `siniflar`, `deger`, `ozellik`, `stil`, `odak`, `sifirla`,
//! `depo` (localStorage), `istek` (fetch -> `istek_sonuc` olayi), `zaman` (setTimeout),
//! `aralik` (setInterval), `ac` (window.open), `dosya` (paylas/indir -> `dosya_sonuc`),
//! `onay` (confirm), `sor` (prompt), `kaydir`, `konsol`.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

use serde_json::{Map, Value, json};

use crate::cizim::{alan_esit, dizi, tr_karsilastir, veya, veya_v};
use crate::gorunum;
use crate::js::{self, dogru, string};
use crate::surucu::{Devam, Eylem, Istek, PingAmac};

pub const KEY: &str = "tiffany-clean-ui-v2";
pub const LEGACY_KEY: &str = "tiffany-clean-ui-v1";
pub const DRIVE_URL: &str = "tiffany_drive_url";
pub const DRIVE_TOKEN: &str = "tiffany_drive_token";
pub const DRIVE_SNAPSHOT: &str = "tiffany_drive_snapshot";
pub const AI_KEY: &str = "pk_ai_key";
pub const AI_THINK: &str = "pk_ai_think";
pub const ADVISORS: [&str; 1] = ["Safa"];

/// Olay anindaki tarayici degerleri.
#[derive(Debug, Clone, Default)]
pub struct Ortam {
    pub bugun: String,
    pub simdi: f64,
    pub rastgele: f64,
}

#[derive(Debug, Default)]
pub struct AiDurum {
    pub anahtar: String,
    pub derin: bool,
    pub gecmis: Vec<Value>,
    pub mesajlar: Vec<(String, String)>,
    pub mesgul: bool,
    pub dusunuyor: bool,
}

#[derive(Debug, Default)]
pub struct SurucuDurumu {
    pub basladi: bool,
    pub bastir: bool,
    pub bekleyen: Option<Value>,
    pub dogrulandi: bool,
    pub yabanci: bool,
}

#[derive(Debug)]
pub struct Uygulama {
    pub ortam: Ortam,
    pub(crate) etkiler: Vec<Value>,
    pub(crate) depo: BTreeMap<String, String>,
    pub(crate) mod_: String,
    pub(crate) filtre: String,
    pub(crate) todo_filtre: String,
    pub(crate) arama: String,
    pub(crate) ca: String,
    pub(crate) etiket: String,
    pub(crate) duzenlenen: Option<Value>,
    pub(crate) todo_duzenlenen: Option<String>,
    pub musteriler: Vec<Value>,
    pub todolar: Vec<Value>,
    pub(crate) senkron: &'static str,
    pub(crate) son_senkron: f64,
    pub(crate) ai: AiDurum,
    pub(crate) sur: SurucuDurumu,
    pub(crate) istekler: HashMap<u64, Istek>,
    pub(crate) sonraki_no: u64,
    pub(crate) bildirim: Vec<Eylem>,
}

impl Default for Uygulama {
    fn default() -> Self {
        Self::yeni()
    }
}

thread_local! {
    static UYGULAMA: RefCell<Option<Uygulama>> = const { RefCell::new(None) };
}

/// WASM girisi: tek olayi isler, yan etkileri dondurur.
pub fn olay_isle(girdi: &Value) -> Value {
    let olay = girdi["olay"].as_str().unwrap_or_default();
    let o = &girdi["ortam"];
    let ortam = Ortam {
        bugun: o["bugun"].as_str().unwrap_or_default().to_string(),
        simdi: o["simdi"].as_f64().unwrap_or(0.0),
        rastgele: o["rastgele"].as_f64().unwrap_or(0.0),
    };
    UYGULAMA.with(|h| {
        let mut h = h.borrow_mut();
        let u = h.get_or_insert_with(Uygulama::yeni);
        u.ortam = ortam;
        u.isle(olay, &girdi["veri"]);
        json!({"etkiler": u.etkileri_al()})
    })
}

/// Olay verisinden metin alan.
fn v_str<'a>(veri: &'a Value, k: &str) -> &'a str {
    veri[k].as_str().unwrap_or_default()
}

impl Uygulama {
    pub fn yeni() -> Self {
        Uygulama {
            ortam: Ortam::default(),
            etkiler: Vec::new(),
            depo: BTreeMap::new(),
            mod_: "advisor".into(),
            filtre: "open".into(),
            todo_filtre: "pending".into(),
            arama: String::new(),
            ca: "all".into(),
            etiket: "all".into(),
            duzenlenen: None,
            todo_duzenlenen: None,
            musteriler: Vec::new(),
            todolar: Vec::new(),
            senkron: "idle",
            son_senkron: 0.0,
            ai: AiDurum::default(),
            sur: SurucuDurumu::default(),
            istekler: HashMap::new(),
            sonraki_no: 1,
            bildirim: Vec::new(),
        }
    }

    pub fn etkileri_al(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.etkiler)
    }

    // ─── Etki yardimcilari ───

    pub(crate) fn e(&mut self, v: Value) {
        self.etkiler.push(v);
    }
    pub(crate) fn html(&mut self, id: &str, html: String) {
        self.e(json!({"t": "html", "id": id, "html": html}));
    }
    pub(crate) fn metin(&mut self, id: &str, metin: &str) {
        self.e(json!({"t": "metin", "id": id, "metin": metin}));
    }
    pub(crate) fn sinif(&mut self, id: &str, ad: &str, var: bool) {
        self.e(json!({"t": "sinif", "id": id, "ad": ad, "var": var}));
    }
    fn deger(&mut self, sec: &str, d: &str) {
        self.e(json!({"t": "deger", "sec": sec, "deger": d}));
    }
    fn alan_yaz(&mut self, form: &str, ad: &str, d: &str) {
        self.deger(&format!("#{form} [name=\"{ad}\"]"), d);
    }
    pub(crate) fn ozellik(&mut self, id: &str, ad: &str, d: Value) {
        self.e(json!({"t": "ozellik", "id": id, "ad": ad, "deger": d}));
    }
    fn odak(&mut self, sec: &str, ms: u32, secici: bool) {
        self.e(json!({"t": "odak", "sec": sec, "ms": ms, "secici": secici}));
    }
    pub(crate) fn zaman(&mut self, ad: &str, ms: u32, olay: &str) {
        self.e(json!({"t": "zaman", "ad": ad, "ms": ms, "olay": olay}));
    }
    pub(crate) fn konsol(&mut self, seviye: &str, mesaj: &str) {
        self.e(json!({"t": "konsol", "seviye": seviye, "mesaj": mesaj}));
    }
    fn toast_sure(&mut self, m: &str, ms: u32) {
        self.metin("toast", m);
        self.sinif("toast", "show", true);
        self.zaman("toast", ms, "toast_gizle");
    }
    pub(crate) fn toast(&mut self, m: &str) {
        self.toast_sure(m, 2300);
    }

    pub(crate) fn depo_oku(&self, k: &str) -> Option<&str> {
        self.depo.get(k).map(String::as_str)
    }
    /// localStorage yaz/sil (`sessiz`: hata yutulur; degilse genel hata gosterilir).
    pub(crate) fn depo_yaz(&mut self, k: &str, d: Option<String>, sessiz: bool) {
        match &d {
            Some(x) => self.depo.insert(k.into(), x.clone()),
            None => self.depo.remove(k),
        };
        self.e(json!({"t": "depo", "anahtar": k, "deger": d, "sessiz": sessiz}));
    }

    pub(crate) fn bugun(&self) -> String {
        self.ortam.bugun.clone()
    }

    // ─── Olay dagitimi ───

    pub fn isle(&mut self, olay: &str, veri: &Value) {
        match olay {
            "basla" => self.basla(veri),
            "sekme" => {
                self.mod_ = v_str(veri, "mod").into();
                self.ciz();
            }
            "filtre" => {
                self.filtre = v_str(veri, "filtre").into();
                self.ciz();
            }
            "todo_filtre" => {
                self.todo_filtre = v_str(veri, "filtre").into();
                self.ciz();
            }
            "bugun_goster" => {
                self.filtre = "today".into();
                self.ciz();
            }
            "arama" => {
                self.arama = v_str(veri, "deger").trim_start_matches(js::bosluk).into();
                self.ciz();
            }
            "ca_sec" => {
                self.ca = v_str(veri, "deger").into();
                self.ciz();
            }
            "etiket_sec" => {
                self.etiket = v_str(veri, "deger").into();
                self.ciz();
            }
            "toast_gizle" => self.sinif("toast", "show", false),
            "genel_hata" => {
                let m = v_str(veri, "mesaj").to_string();
                self.toast_sure(&m, 9000);
            }
            // Lead
            "lead_ac" => self.lead_formu(None),
            "lead_kapat" => self.lead_kapat(),
            "lead_kaydet" => self.lead_kaydet(&veri["form"]),
            "durum_degis" => {
                let f = &veri["form"];
                if v_str(f, "status") == "appointment" && v_str(f, "appointmentDate").is_empty() {
                    let b = self.bugun();
                    self.alan_yaz("lead-form", "appointmentDate", &b);
                }
            }
            "wa" | "ara" => self.temas_dugmesi(olay, v_str(veri, "id")),
            "randevu" => {
                if let Some(c) = self.musteri(v_str(veri, "id")).cloned() {
                    self.lead_formu(Some(&c));
                    let b = self.bugun();
                    self.alan_yaz("lead-form", "status", "appointment");
                    let r = veya(c.get("appointmentDate"), &b);
                    self.alan_yaz("lead-form", "appointmentDate", &r);
                    self.odak("#lead-form [name=\"appointmentDate\"]", 150, true);
                }
            }
            "ertele" => {
                if let Some(c) = self.musteri(v_str(veri, "id")).cloned() {
                    let b = self.bugun();
                    let temel = veya(c.get("reminder"), &b);
                    let yeni = gorunum::add_days(Some(&json!(3)), &temel);
                    let durum = if alan_esit(&c, "status", "won") {
                        "won"
                    } else {
                        "followup"
                    };
                    let id = c.get("id").cloned().unwrap_or(Value::Null);
                    self.guncelle(
                        &id,
                        json!({"reminder": yeni, "status": durum}),
                        "Takip 3 gün ertelendi",
                    );
                }
            }
            "duzenle" => {
                let c = self.musteri(v_str(veri, "id")).cloned();
                self.lead_formu(c.as_ref());
            }
            "sil" => self.e(
                json!({"t": "onay", "mesaj": "Silinsin mi?", "olay": "sil_onay",
                "veri": {"id": v_str(veri, "id")}}),
            ),
            "sil_onay" => {
                let id = v_str(veri, "id").to_string();
                self.musteriler.retain(|c| !alan_esit(c, "id", &id));
                self.kaydet();
                self.ciz();
            }
            "ca_degistir" => {
                let simdiki = self.ca_varsayilan();
                self.e(
                    json!({"t": "sor", "mesaj": "Yeni CA adı:", "varsayilan": simdiki,
                    "olay": "ca_degistir_sonuc", "veri": {"eski": simdiki}}),
                );
            }
            "ca_degistir_sonuc" => self.ca_degistir(v_str(veri, "eski"), veri["deger"].as_str()),
            "excel" => {
                let icerik = self.rapor_html();
                let ad = self.rapor_dosya_adi();
                self.e(
                    json!({"t": "dosya", "ad": ad, "tur": "application/vnd.ms-excel",
                    "icerik": icerik, "baslik": "CA Günlük Excel Rapor",
                    "metin": "CA günlük müşteri takip raporu"}),
                );
            }
            "dosya_sonuc" => {
                if veri["paylasildi"].as_bool() == Some(true) {
                    self.toast("CA Excel raporu paylaşıldı.");
                } else {
                    self.toast("CA Excel raporu indirildi.");
                }
            }
            // Gorev
            "todo_ac" => self.todo_formu(veri["id"].as_str()),
            "todo_kapat" => self.todo_kapat(),
            "todo_kaydet" => self.todo_kaydet(&veri["form"]),
            "todo_isaret" => {
                let id = v_str(veri, "id").to_string();
                let b = self.bugun();
                for t in self.todolar.iter_mut().filter(|t| alan_esit(t, "id", &id)) {
                    let bitti = dogru(t.get("done"));
                    if let Some(o) = t.as_object_mut() {
                        o.insert("done".into(), json!(!bitti));
                        o.insert(
                            "completedAt".into(),
                            json!(if bitti { String::new() } else { b.clone() }),
                        );
                    }
                }
                self.kaydet();
                self.ciz();
            }
            "todo_sil" => {
                let id = v_str(veri, "id");
                if let Some(t) = self.todolar.iter().find(|t| alan_esit(t, "id", id)) {
                    let m = format!(
                        "\"{}\" için bu to-do silinsin mi?",
                        string(t.get("customerName"))
                    );
                    self.e(json!({"t": "onay", "mesaj": m, "olay": "todo_sil_onay", "veri": {"id": id}}));
                }
            }
            "todo_sil_onay" => {
                let id = v_str(veri, "id").to_string();
                self.todolar.retain(|t| !alan_esit(t, "id", &id));
                self.kaydet();
                self.ciz();
                self.toast("To-do silindi.");
            }
            // AI
            "ai_ac" => {
                self.sinif("ai-modal", "open", true);
                self.odak("#ai-input", 100, false);
            }
            "ai_kapat" => self.sinif("ai-modal", "open", false),
            "ai_gonder" => {
                let m = veri["al"]["ai-input"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                self.ai_gonder(&m);
                self.deger("#ai-input", "");
                self.e(json!({"t": "stil", "id": "ai-input", "ad": "height", "deger": "auto"}));
            }
            "ai_oneri" => {
                let m = v_str(veri, "metin").to_string();
                self.ai_gonder(&m);
            }
            "aikey_ac" => {
                self.deger("#aikey-input", "");
                self.aikey_durumu();
                self.sinif("aikey-modal", "open", true);
            }
            "aikey_kapat" => self.sinif("aikey-modal", "open", false),
            "aikey_kaydet" => {
                let v =
                    js::kirp(veri["al"]["aikey-input"].as_str().unwrap_or_default()).to_string();
                if v.is_empty() {
                    self.toast("Key boş olamaz.");
                    return;
                }
                self.depo_yaz(AI_KEY, Some(v.clone()), true);
                self.ai.anahtar = v;
                self.toast("API key kaydedildi ✓");
                self.sinif("aikey-modal", "open", false);
            }
            // Drive
            "drive_ac" => {
                let u = self.depo_oku(DRIVE_URL).unwrap_or_default().to_string();
                let t = self.depo_oku(DRIVE_TOKEN).unwrap_or_default().to_string();
                self.deger("#drive-url", &u);
                self.deger("#drive-token", &t);
                self.sinif("drive-modal", "open", true);
            }
            "drive_kapat" => self.sinif("drive-modal", "open", false),
            "drive_geri" => {
                self.anlik_geri_yukle();
                self.sinif("drive-modal", "open", false);
            }
            "drive_test" => {
                let url =
                    js::kirp(veri["al"]["drive-url"].as_str().unwrap_or_default()).to_string();
                let tok =
                    js::kirp(veri["al"]["drive-token"].as_str().unwrap_or_default()).to_string();
                if url.is_empty() || tok.is_empty() {
                    self.toast("URL ve token gerekli.");
                    return;
                }
                self.depo_yaz(DRIVE_URL, Some(url.clone()), true);
                self.depo_yaz(DRIVE_TOKEN, Some(tok.clone()), true);
                self.senkron_durumu("syncing");
                self.ping(PingAmac::Test { url, token: tok });
            }
            "bildirim" => {
                let i = veri["i"]
                    .as_str()
                    .and_then(|s| s.parse::<usize>().ok())
                    .or_else(|| veri["i"].as_u64().map(|x| x as usize));
                self.bildirim_gizle();
                if let Some(e) = i.and_then(|i| self.bildirim.get(i).cloned()) {
                    self.eylem(e);
                }
            }
            "drive_basla" => {
                self.cek(true, Devam::Hic);
                self.e(json!({"t": "aralik", "ad": "cek", "ms": 30000, "olay": "drive_cek"}));
                self.sur.basladi = true;
            }
            "drive_cek" => self.cek(true, Devam::Hic),
            "push_zamani" => self.itme_zamani(),
            "bastir_bitti" => self.sur.bastir = false,
            "kurulum_basla" => {
                let tok = self.depo_oku(DRIVE_TOKEN).unwrap_or_default().to_string();
                self.ping(PingAmac::Kurulum { token: tok });
            }
            "istek_sonuc" => self.istek_sonuc(veri),
            _ => self.konsol("warn", &format!("bilinmeyen olay: {olay}")),
        }
    }

    // ─── Acilis ───

    fn basla(&mut self, veri: &Value) {
        if let Some(d) = veri["depo"].as_object() {
            for (k, v) in d {
                if let Some(s) = v.as_str() {
                    self.depo.insert(k.clone(), s.to_string());
                }
            }
        }
        self.ai.anahtar = self.depo_oku(AI_KEY).unwrap_or_default().to_string();
        self.ai.derin = self.depo_oku(AI_THINK) == Some("1");
        self.yukle();
        self.ciz();
        self.danismanlari_duzelt();
        self.ai_ciz();
        self.senkron_durumu("idle");
        if self.surucu_acik() {
            self.zaman("drive_basla", 500, "drive_basla");
        }
    }

    /// Eski (v1) anahtar verisi SILINMEZ: v2 bossa once v2'ye tasinir, sonra temizlenir.
    fn eski_veriyi_tasi(&mut self) -> bool {
        let mut tasindi = false;
        for (eski, yeni) in [
            (LEGACY_KEY.to_string(), KEY.to_string()),
            (format!("{LEGACY_KEY}-todos"), format!("{KEY}-todos")),
        ] {
            if let Some(v) = self.depo_oku(&eski).map(str::to_string) {
                if self.depo_oku(&yeni).is_none() {
                    self.depo_yaz(&yeni, Some(v), false);
                    tasindi = true;
                }
                self.depo_yaz(&eski, None, false);
            }
        }
        tasindi
    }

    fn yukle(&mut self) {
        if self.eski_veriyi_tasi() {
            self.toast("Eski veriler yeni sürüme taşındı");
        }
        let b = self.bugun();
        let ham: Value = self
            .depo_oku(KEY)
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or(Value::Null);
        self.musteriler = match ham {
            Value::Array(a) => a,
            _ => Vec::new(),
        }
        .into_iter()
        .map(|c| {
            let mut o = match c {
                Value::Object(m) => m,
                _ => Map::new(),
            };
            let cv = Value::Object(o.clone());
            let vip = alan_esit(&cv, "priority", "vip");
            o.insert("priority".into(), json!(if vip { "vip" } else { "normal" }));
            let randevu = match cv.get("appointmentDate") {
                Some(v) if dogru(Some(v)) => v.clone(),
                _ if alan_esit(&cv, "status", "appointment") => {
                    veya_v(cv.get("reminder"), json!(b))
                }
                _ => json!(""),
            };
            o.insert("appointmentDate".into(), randevu);
            let toplam = js::number(Some(&veya_v(cv.get("outreachTotal"), json!(0))));
            o.insert("outreachTotal".into(), js::sayi(toplam));
            let ayni = alan_esit(&cv, "outreachDate", &b);
            let bugun_n = if ayni {
                js::number(Some(&veya_v(cv.get("outreachToday"), json!(0))))
            } else {
                0.0
            };
            o.insert("outreachToday".into(), js::sayi(bugun_n));
            o.insert("outreachDate".into(), json!(b));
            Value::Object(o)
        })
        .collect();
        let td: Value = self
            .depo_oku(&format!("{KEY}-todos"))
            .map_or(Some(json!([])), |s| serde_json::from_str(s).ok())
            .unwrap_or(Value::Null);
        let metin = |v: Option<&Value>| json!(if dogru(v) { string(v) } else { String::new() });
        self.todolar = dizi(Some(&td))
            .iter()
            .map(|t| {
                json!({
                    "id": string(t.get("id")),
                    "customerId": metin(t.get("customerId")),
                    "customerName": metin(t.get("customerName")),
                    "advisor": metin(t.get("advisor")),
                    "text": metin(t.get("text")),
                    "dueDate": string(Some(&veya_v(t.get("dueDate"), json!(b)))),
                    "done": dogru(t.get("done")),
                    "createdAt": string(Some(&veya_v(t.get("createdAt"), json!(b)))),
                })
            })
            .collect();
        self.kaydet();
    }

    fn danismanlari_duzelt(&mut self) {
        let mut degisti = false;
        for c in self.musteriler.iter_mut() {
            let ad = gorunum::normalize_advisor_name(c.get("advisor"));
            if c.get("advisor").and_then(Value::as_str) != Some(ad.as_str()) {
                degisti = true;
                if let Some(o) = c.as_object_mut() {
                    o.insert("advisor".into(), json!(ad));
                    gecmise_ekle(o, "CA Safa olarak güncellendi");
                }
            }
        }
        if degisti {
            self.kaydet();
        }
    }

    /// `save()`: yerel depoya yazar, Drive'a gecikmeli gonderir.
    pub(crate) fn kaydet(&mut self) {
        let m = serde_json::to_string(&self.musteriler).unwrap_or_else(|_| "[]".into());
        let t = serde_json::to_string(&self.todolar).unwrap_or_else(|_| "[]".into());
        self.depo_yaz(KEY, Some(m), false);
        self.depo_yaz(&format!("{KEY}-todos"), Some(t), false);
        self.itme_gecikmeli();
    }

    pub(crate) fn musteri(&self, id: &str) -> Option<&Value> {
        self.musteriler.iter().find(|c| alan_esit(c, "id", id))
    }

    // ─── Lead formu ───

    fn lead_formu(&mut self, c: Option<&Value>) {
        self.e(json!({"t": "sifirla", "id": "lead-form"}));
        self.duzenlenen = c
            .and_then(|c| c.get("id"))
            .filter(|v| dogru(Some(v)))
            .cloned();
        self.metin(
            "modal-title",
            if c.is_some() {
                "Lead Düzenle"
            } else {
                "Hızlı Lead"
            },
        );
        let secenek = self.ca_secenekleri();
        self.html("advisor-list", secenek);
        let al = |k: &str| veya(c.and_then(|c| c.get(k)), "");
        let danisman = gorunum::normalize_advisor_name(Some(&json!(veya(
            c.and_then(|c| c.get("advisor")),
            ADVISORS[0]
        ))));
        let durum = veya(c.and_then(|c| c.get("status")), "new");
        let vip = c.is_some_and(|c| alan_esit(c, "priority", "vip"));
        for (ad, d) in [
            ("id", al("id")),
            ("name", al("name")),
            ("phone", al("phone")),
            ("sku", al("sku")),
            ("advisor", danisman),
            ("status", durum),
            ("appointmentDate", al("appointmentDate")),
            ("priority", (if vip { "vip" } else { "normal" }).into()),
            ("note", al("note")),
            ("reminderPreset", "today".into()),
        ] {
            self.alan_yaz("lead-form", ad, &d);
        }
        self.sinif("lead-modal", "open", true);
    }

    fn lead_kapat(&mut self) {
        self.sinif("lead-modal", "open", false);
        self.duzenlenen = None;
    }

    fn hatirlatma(&self, v: &str) -> String {
        let n = match v {
            "tomorrow" => 1,
            "3" => 3,
            "7" => 7,
            _ => return self.bugun(),
        };
        gorunum::add_days(Some(&json!(n)), &self.ortam.bugun)
    }

    fn lead_kaydet(&mut self, f: &Value) {
        let b = self.bugun();
        let k = |a: &str| js::kirp(v_str(f, a)).to_string();
        let secilen = v_str(f, "appointmentDate").to_string();
        let durum = v_str(f, "status").to_string();
        let randevu = durum == "appointment";
        let danisman = v_str(f, "advisor");
        let danisman = gorunum::normalize_advisor_name(Some(&json!(if danisman.is_empty() {
            ADVISORS[0]
        } else {
            danisman
        })));
        let secilen_ya_bugun = if secilen.is_empty() {
            b.clone()
        } else {
            secilen.clone()
        };
        let veri = json!({
            "name": k("name"),
            "phone": k("phone"),
            "sku": k("sku"),
            "advisor": danisman,
            "status": durum,
            "appointmentDate": if randevu { secilen_ya_bugun.clone() } else { secilen },
            "priority": if v_str(f, "priority") == "vip" { "vip" } else { "normal" },
            "note": k("note"),
            "reminder": if randevu { secilen_ya_bugun } else { self.hatirlatma(v_str(f, "reminderPreset")) },
        });
        if veri["name"] == "" || veri["phone"] == "" {
            self.toast("Ad ve telefon zorunlu.");
            return;
        }
        let Value::Object(veri) = veri else { return };
        if let Some(id) = self.duzenlenen.clone() {
            for c in self
                .musteriler
                .iter_mut()
                .filter(|c| c.get("id") == Some(&id))
            {
                if let Some(o) = c.as_object_mut() {
                    o.extend(veri.clone());
                    gecmise_ekle(o, "Lead güncellendi");
                }
            }
            self.toast("Lead güncellendi.");
        } else {
            let etiket = gorunum::tagify(Some(&json!(format!(
                "{} {}",
                string(veri.get("note")),
                string(veri.get("sku"))
            ))));
            let mut o = json!({
                "id": js::sayi_metni(self.ortam.simdi),
                "status": "new",
                "visitDate": b,
                "tags": etiket,
                "history": ["Lead oluşturuldu"],
                "outreachTotal": 0,
                "outreachToday": 0,
                "outreachDate": b,
            });
            if let Some(m) = o.as_object_mut() {
                m.extend(veri);
            }
            self.musteriler.insert(0, o);
            self.toast("Lead eklendi.");
        }
        self.kaydet();
        self.lead_kapat();
        self.ciz();
    }

    // ─── Lead eylemleri ───

    fn temas_dugmesi(&mut self, tur: &str, id: &str) {
        let Some(c) = self.musteri(id).cloned() else {
            return;
        };
        let id = c.get("id").cloned().unwrap_or(Value::Null);
        if tur == "wa" {
            self.temas_ekle(&id, "WhatsApp");
            let url = format!("https://wa.me/{}", gorunum::phone_digits(c.get("phone")));
            self.e(json!({"t": "ac", "url": url, "hedef": "_blank"}));
        } else {
            self.temas_ekle(&id, "Arama");
            let url = format!("tel:{}", string(c.get("phone")));
            self.e(json!({"t": "ac", "url": url, "hedef": "_self"}));
        }
        self.ciz();
    }

    /// `recordOutreach(id, type)`.
    fn temas_ekle(&mut self, id: &Value, tur: &str) {
        let b = self.bugun();
        for c in self
            .musteriler
            .iter_mut()
            .filter(|c| c.get("id") == Some(id))
        {
            let cv = c.clone();
            let ayni = alan_esit(&cv, "outreachDate", &b);
            let bugun_n = if ayni {
                js::number(Some(&veya_v(cv.get("outreachToday"), json!(0))))
            } else {
                0.0
            } + 1.0;
            let toplam = js::number(Some(&veya_v(cv.get("outreachTotal"), json!(0)))) + 1.0;
            if let Some(o) = c.as_object_mut() {
                if alan_esit(&cv, "status", "new") {
                    o.insert("status".into(), json!("contacted"));
                }
                o.insert("outreachDate".into(), json!(b));
                o.insert("outreachToday".into(), js::sayi(bugun_n));
                o.insert("outreachTotal".into(), js::sayi(toplam));
                gecmise_ekle(o, &format!("{tur} outreach eklendi"));
            }
        }
        self.kaydet();
        self.toast(&format!("{tur} outreach eklendi."));
    }

    /// `update(id, patch, msg)`.
    fn guncelle(&mut self, id: &Value, yama: Value, mesaj: &str) {
        for c in self
            .musteriler
            .iter_mut()
            .filter(|c| c.get("id") == Some(id))
        {
            if let (Some(o), Value::Object(y)) = (c.as_object_mut(), &yama) {
                o.extend(y.clone());
                gecmise_ekle(o, mesaj);
            }
        }
        self.kaydet();
        self.toast(mesaj);
        self.ciz();
    }

    fn ca_varsayilan(&self) -> String {
        if self.ca != "all" {
            return self.ca.clone();
        }
        self.tekil_alan("advisor")
            .first()
            .map_or_else(|| "Safa".into(), |v| string(Some(v)))
    }

    fn ca_degistir(&mut self, eski: &str, yeni: Option<&str>) {
        let yeni = js::kirp(yeni.unwrap_or_default()).to_string();
        if yeni.is_empty() {
            return;
        }
        let mut sayi = 0;
        for c in self.musteriler.iter_mut() {
            if veya(c.get("advisor"), "") == eski {
                sayi += 1;
                if let Some(o) = c.as_object_mut() {
                    o.insert("advisor".into(), json!(yeni));
                    gecmise_ekle(o, &format!("CA adı {eski} → {yeni} olarak değiştirildi"));
                }
            }
        }
        if sayi == 0 {
            self.toast("Bu CA için müşteri bulunamadı.");
            return;
        }
        self.ca = yeni;
        self.kaydet();
        self.toast(&format!("{sayi} müşteride CA adı güncellendi."));
        self.ciz();
    }

    // ─── Gorev formu ───

    fn todo_formu(&mut self, duzenle: Option<&str>) {
        self.e(json!({"t": "sifirla", "id": "todo-form"}));
        let mut liste: Vec<&Value> = self.musteriler.iter().collect();
        liste.sort_by(|a, b| tr_karsilastir(&veya(a.get("name"), ""), &veya(b.get("name"), "")));
        let secenek: String = liste
            .iter()
            .map(|c| {
                format!(
                    r#"<option value="{}">{} • {}</option>"#,
                    crate::cizim::h(c.get("id")),
                    crate::cizim::esc(&veya(c.get("name"), "(isimsiz)")),
                    crate::cizim::esc(&veya(c.get("advisor"), "CA yok"))
                )
            })
            .collect();
        self.html(
            "todo-form-customer",
            format!(r#"<option value="">— Müşteri seç —</option>{secenek}"#),
        );
        self.todo_duzenlenen = None;
        let t = duzenle.and_then(|id| {
            self.todolar
                .iter()
                .find(|t| alan_esit(t, "id", id))
                .cloned()
        });
        if let Some(t) = t {
            self.todo_duzenlenen = t.get("id").and_then(Value::as_str).map(str::to_string);
            let b = self.bugun();
            self.alan_yaz("todo-form", "customerId", &veya(t.get("customerId"), ""));
            self.alan_yaz("todo-form", "text", &veya(t.get("text"), ""));
            self.alan_yaz("todo-form", "dueDate", &veya(t.get("dueDate"), &b));
            self.metin("todo-modal-title", "To-Do Düzenle");
            self.sinif("todo-modal", "open", true);
            self.odak("#todo-form [name=\"text\"]", 80, false);
            return;
        }
        let b = self.bugun();
        self.alan_yaz("todo-form", "dueDate", &b);
        self.metin("todo-modal-title", "Yeni To-Do");
        self.sinif("todo-modal", "open", true);
        self.odak("#todo-form [name=\"customerId\"]", 50, false);
    }

    fn todo_kapat(&mut self) {
        self.sinif("todo-modal", "open", false);
        self.todo_duzenlenen = None;
        self.metin("todo-modal-title", "Yeni To-Do");
    }

    fn todo_kaydet(&mut self, f: &Value) {
        let musteri_id = v_str(f, "customerId").to_string();
        let tarih = match v_str(f, "dueDate") {
            "" => self.bugun(),
            d => d.to_string(),
        };
        let metin = js::kirp(v_str(f, "text")).to_string();
        if musteri_id.is_empty() {
            self.toast("Müşteri seç.");
            return;
        }
        if metin.is_empty() {
            self.toast("Not yaz.");
            return;
        }
        let c = self
            .musteriler
            .iter()
            .find(|c| string(c.get("id")) == musteri_id)
            .cloned();
        let c_ad = c
            .as_ref()
            .and_then(|c| c.get("name"))
            .filter(|v| dogru(Some(v)));
        if let Some(id) = self.todo_duzenlenen.clone() {
            for t in self.todolar.iter_mut().filter(|t| alan_esit(t, "id", &id)) {
                let tv = t.clone();
                let ad = c_ad
                    .cloned()
                    .unwrap_or_else(|| veya_v(tv.get("customerName"), json!("(silinmiş müşteri)")));
                // c?.advisor ?? t.advisor ?? ''
                let danisman = c
                    .as_ref()
                    .and_then(|c| c.get("advisor"))
                    .filter(|v| !js::bos_mu(Some(v)))
                    .or_else(|| tv.get("advisor").filter(|v| !js::bos_mu(Some(v))))
                    .cloned()
                    .unwrap_or(json!(""));
                if let Some(o) = t.as_object_mut() {
                    o.insert("customerId".into(), json!(musteri_id));
                    o.insert("customerName".into(), ad);
                    o.insert("advisor".into(), danisman);
                    o.insert("text".into(), json!(metin));
                    o.insert("dueDate".into(), json!(tarih));
                }
            }
            self.kaydet();
            self.todo_kapat();
            self.ciz();
            self.toast("To-do güncellendi.");
            return;
        }
        let id = format!(
            "{}{}",
            js::sayi_metni(self.ortam.simdi),
            (self.ortam.rastgele * 1e4).floor() as i64
        );
        let t = json!({
            "id": id,
            "customerId": musteri_id,
            "customerName": c_ad.cloned().unwrap_or(json!("(silinmiş müşteri)")),
            "advisor": veya_v(c.as_ref().and_then(|c| c.get("advisor")), json!("")),
            "text": metin,
            "dueDate": tarih,
            "done": false,
            "createdAt": self.bugun(),
        });
        self.todolar.insert(0, t);
        self.kaydet();
        self.todo_kapat();
        self.ciz();
        self.toast("To-do eklendi.");
    }

    fn aikey_durumu(&mut self) {
        let h = if self.ai.anahtar.is_empty() {
            "<b>⚠ Key ayarlı değil.</b> AI özellikleri çalışmaz."
        } else {
            "<b>✓ Key ayarlı.</b>"
        };
        self.html("aikey-status", h.into());
    }

    // ─── Senkron gostergesi + bildirim ───

    pub(crate) fn senkron_durumu(&mut self, s: &'static str) {
        self.senkron = s;
        let yazi = match s {
            "ok" => "senkron",
            "syncing" => "senkron...",
            "error" => "hata",
            "offline" => "çevrimdışı",
            "unauth" => "token?",
            "idle" => "yerel",
            x => x,
        };
        self.e(json!({"t": "siniflar", "id": "sync-pill", "deger": format!("sync-pill {s}")}));
        self.metin("sync-text", yazi);
    }

    /// Drive bildirim cubugu (metin + secenek dugmeleri).
    pub(crate) fn bildir(&mut self, metin: &str, secenek: Vec<(&str, Eylem, bool)>) {
        let satir: Vec<String> = metin.split('\n').map(crate::cizim::esc).collect();
        let dugme: String = secenek
            .iter()
            .enumerate()
            .map(|(i, (l, _, birincil))| {
                format!(
                    r#"<button class="dn-btn{}" data-o="bildirim" data-i="{i}">{}</button>"#,
                    if *birincil { " primary" } else { "" },
                    crate::cizim::esc(l)
                )
            })
            .collect();
        self.bildirim = secenek.into_iter().map(|(_, e, _)| e).collect();
        self.html(
            "drive-notice",
            format!(
                r#"<div class="dn-text">{}</div><div class="dn-actions">{dugme}</div>"#,
                satir.join("<br>")
            ),
        );
        self.sinif("drive-notice", "open", true);
    }

    pub(crate) fn bildirim_gizle(&mut self) {
        self.sinif("drive-notice", "open", false);
    }

    fn eylem(&mut self, e: Eylem) {
        match e {
            Eylem::Gizle => {}
            Eylem::UzagiUygula => self.bekleyeni_uygula(),
            Eylem::YereliGonder => {
                self.sur.bekleyen = None;
                self.it(Devam::Hic);
            }
            Eylem::YokSay => {
                self.sur.bekleyen = None;
                self.senkron_durumu("ok");
            }
            Eylem::KaydetSenkron { url, token } => {
                self.ayar_kaydet(&url, &token);
                self.toast("Drive kaydedildi, senkron başlıyor...");
                self.sinif("drive-modal", "open", false);
            }
        }
    }

    pub(crate) fn yeni_istek(&mut self, istek: Istek) -> u64 {
        let no = self.sonraki_no;
        self.sonraki_no += 1;
        self.istekler.insert(no, istek);
        no
    }
}

/// `history: [...(c.history || []), mesaj]`.
pub(crate) fn gecmise_ekle(o: &mut Map<String, Value>, mesaj: &str) {
    let mut g: Vec<Value> = dizi(o.get("history")).to_vec();
    g.push(json!(mesaj));
    o.insert("history".into(), Value::Array(g));
}

#[cfg(test)]
mod testler {
    use super::*;

    fn uyg(depo: Value) -> Uygulama {
        let mut u = Uygulama::yeni();
        u.ortam = Ortam {
            bugun: "2026-03-09".into(),
            simdi: 1_773_050_400_000.0,
            rastgele: 0.5,
        };
        u.isle("basla", &json!({ "depo": depo }));
        u
    }

    fn bul<'a>(e: &'a [Value], t: &str, id: &str) -> Option<&'a Value> {
        e.iter().rev().find(|x| x["t"] == t && x["id"] == id)
    }

    #[test]
    fn bos_acilis_ve_lead_ekleme() {
        let mut u = uyg(json!({}));
        let e = u.etkileri_al();
        assert!(
            bul(&e, "html", "customer-list").unwrap()["html"]
                .as_str()
                .unwrap()
                .contains("Bu filtrede lead yok.")
        );
        assert_eq!(bul(&e, "metin", "sync-text").unwrap()["metin"], "yerel");
        u.isle(
            "lead_kaydet",
            &json!({"form": {"name": " <b>Ali</b> ", "phone": "0500", "advisor": "Ece",
                "status": "new", "reminderPreset": "7", "note": "vip"}}),
        );
        let e = u.etkileri_al();
        let c = &u.musteriler[0];
        assert_eq!(c["name"], "<b>Ali</b>");
        assert_eq!(c["advisor"], "Safa");
        assert_eq!(c["reminder"], "2026-03-16");
        assert_eq!(c["tags"], json!(["vip"]));
        assert_eq!(c["id"], "1773050400000");
        let liste = bul(&e, "html", "customer-list").unwrap()["html"]
            .as_str()
            .unwrap();
        assert!(liste.contains("&lt;b&gt;Ali&lt;/b&gt;"), "{liste}");
        assert!(e.iter().any(|x| x["t"] == "depo" && x["anahtar"] == KEY));
        assert_eq!(bul(&e, "metin", "toast").unwrap()["metin"], "Lead eklendi.");
    }

    #[test]
    fn eski_anahtar_tasinir() {
        let u = uyg(
            json!({LEGACY_KEY: r#"[{"id":"1","name":"A","status":"appointment","reminder":"2026-03-09"}]"#}),
        );
        assert!(u.depo_oku(LEGACY_KEY).is_none());
        assert_eq!(u.musteriler[0]["appointmentDate"], "2026-03-09");
        assert_eq!(u.musteriler[0]["priority"], "normal");
    }

    #[test]
    fn drive_cekme_uzak_veriyi_uygular() {
        let mut u = uyg(json!({DRIVE_URL: "https://x/exec", DRIVE_TOKEN: "t".repeat(16)}));
        let e = u.etkileri_al();
        assert!(
            e.iter()
                .any(|x| x["t"] == "zaman" && x["olay"] == "drive_basla")
        );
        u.isle("drive_basla", &json!({}));
        let e = u.etkileri_al();
        let istek = e.iter().find(|x| x["t"] == "istek").unwrap();
        let govde: Value = serde_json::from_str(istek["govde"].as_str().unwrap()).unwrap();
        assert_eq!(govde, json!({"token": "t".repeat(16), "action": "get"}));
        assert!(!istek["url"].as_str().unwrap().contains("token"));
        let data = json!({"customers": [{"id": "9", "name": "Uzak"}], "todos": []}).to_string();
        u.isle(
            "istek_sonuc",
            &json!({"no": istek["no"], "durum": 200, "ok": true,
                "metin": json!({"ok": true, "data": data}).to_string()}),
        );
        assert_eq!(u.musteriler.len(), 1);
        assert_eq!(u.musteriler[0]["name"], "Uzak");
        assert!(u.sur.bastir && u.sur.dogrulandi);
        assert_eq!(u.senkron, "ok");
        // Bastirma suresi icinde kayit Drive'a geri gonderilmez.
        assert!(!u.etkileri_al().iter().any(|x| x["olay"] == "push_zamani"));
    }

    #[test]
    fn yabanci_sema_yazilmaz() {
        let mut u = uyg(json!({DRIVE_URL: "https://x/exec", DRIVE_TOKEN: "t".repeat(16)}));
        u.isle("drive_basla", &json!({}));
        let no = u.etkileri_al().iter().find(|x| x["t"] == "istek").unwrap()["no"].clone();
        let data = json!({"expenses": [1]}).to_string();
        u.isle(
            "istek_sonuc",
            &json!({"no": no, "durum": 200, "ok": true, "metin": json!({"data": data}).to_string()}),
        );
        assert!(u.sur.yabanci);
        let e = u.etkileri_al();
        assert!(
            bul(&e, "html", "drive-notice").unwrap()["html"]
                .as_str()
                .unwrap()
                .contains("başka bir uygulamaya ait")
        );
        u.it(Devam::Hic);
        assert!(!u.etkileri_al().iter().any(|x| x["t"] == "istek"));
    }

    #[test]
    fn ai_anahtarsiz_ve_yanit() {
        let mut u = uyg(json!({}));
        u.isle("ai_gonder", &json!({"al": {"ai-input": " merhaba "}}));
        assert!(u.ai.mesajlar[1].1.starts_with("Hata: API key ayarlı değil"));
        assert!(!u.ai.mesgul);
        assert_eq!(
            crate::surucu::ai_yanitini_coz(
                r#"{"choices":[{"message":{"content":"<THINK>x</think> Tamam "}}]}"#
            ),
            Ok("Tamam".into())
        );
        assert_eq!(
            crate::surucu::dusunce_sil("a<think>b</think>c<think>d"),
            "ac<think>d"
        );
    }

    #[test]
    fn turkce_siralama() {
        use std::cmp::Ordering::Less;
        assert_eq!(tr_karsilastir("Can", "Çelik"), Less);
        assert_eq!(tr_karsilastir("Çelik", "Deniz"), Less);
        assert_eq!(tr_karsilastir("ılık", "iğne"), Less);
        assert_eq!(tr_karsilastir("Işık", "İlker"), Less);
        assert_eq!(tr_karsilastir("zeynep", "Zeynep"), Less);
    }
}

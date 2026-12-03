//! Drive senkronu (Apps Script web uygulamasi) ve DeepSeek AI sohbeti.
//!
//! Ag istekleri JS koprusunde `fetch` ile yapilir; yanit `istek_sonuc` olayi ile doner.
//! Her istegin "sonra ne yapilacagi" `Istek` icinde tutulur (eski JS'teki `await` zinciri).
//!
//! Guvenli Drive protokolu (Para Takip v11.1 ile ayni):
//! - Token YALNIZCA istek govdesinde gider; URL'ye asla eklenmez.
//! - Yalniz POST (sunucudaki doGet her zaman `method_not_allowed` doner).
//! - Uzak veri uygulanmadan once dogrulanir (beyaz liste) ve anlik goruntu alinir.

use serde_json::{Map, Value, json};

use crate::arayuz::{DRIVE_SNAPSHOT, DRIVE_TOKEN, DRIVE_URL, Uygulama};
use crate::cizim::{alan_esit, dizi, durum_metni, veya_v};
use crate::js::{self, dogru, string};
use crate::temizle;

const DRIVE_MAX_BYTES: usize = 1_000_000;
const DRIVE_MAX_RESPONSE: usize = 1_200_000;
const AI_ENDPOINT: &str = "https://api.deepseek.com/chat/completions";
const AI_MODEL: &str = "deepseek-flash";
const AI_ZAMAN_ASIMI: u32 = 30_000;

/// Bir Drive islemi bittikten sonra yapilacak is.
#[derive(Debug, Clone, PartialEq)]
pub enum Devam {
    Hic,
    /// Gecikmeli gonderim: dogrulama cekmesinden sonra gonder.
    Gecikmeli,
    /// Kurulum: cekmeden sonra gonder.
    KurulumCek,
    /// Kurulum: gonderimden sonra periyodik cekmeyi baslat.
    KurulumIt,
}

/// Ping'i kim istedi.
#[derive(Debug, Clone, PartialEq)]
pub enum PingAmac {
    Test { url: String, token: String },
    Kurulum { token: String },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PingSonuc {
    pub ok: bool,
    pub fatal: bool,
    pub rev: String,
    pub satirlar: Vec<String>,
}

/// Bekleyen ag istegi.
#[derive(Debug, Clone, PartialEq)]
pub enum Istek {
    Cek { sessiz: bool, devam: Devam },
    It { devam: Devam },
    Ping { amac: PingAmac, out: PingSonuc },
    PingGet { amac: PingAmac, out: PingSonuc },
    Ai { metin: String },
}

/// Bildirim dugmesi eylemi.
#[derive(Debug, Clone, PartialEq)]
pub enum Eylem {
    Gizle,
    UzagiUygula,
    YereliGonder,
    YokSay,
    KaydetSenkron { url: String, token: String },
}

/// `fetch` sonucu: yanit ya da (tur, mesaj) hatasi (`timeout` / `network`).
pub type HamCevap = Result<(f64, bool, String), (String, String)>;

fn ham_cevap(v: &Value) -> HamCevap {
    if let Some(h) = v["hata"].as_str() {
        let tur = if h == "timeout" { "timeout" } else { "network" };
        return Err((tur.into(), v["mesaj"].as_str().unwrap_or_default().into()));
    }
    Ok((
        v["durum"].as_f64().unwrap_or(0.0),
        v["ok"].as_bool().unwrap_or(false),
        v["metin"].as_str().unwrap_or_default().into(),
    ))
}

/// Sistem istemi (AI).
pub fn sistem_istemi() -> &'static str {
    concat!(
        "Sen 'Tiffany Lead Tracker' isimli Türkçe müşteri takip uygulamasında çalışan uzman bir CRM/satış danışmanısın. Görevin Client Advisor'lara (CA) lead takibinde yardım etmek.\n",
        "\n",
        "KULLANICI VERİSİNİ NASIL OKUMALISIN:\n",
        "- '=== BUGÜNÜN TARİHİ' satırı sana gönderilen kesin, güncel tarihtir. Tarih sorulursa doğrudan bunu söyle, asla bilmiyorum deme veya tahmin etme.\n",
        "- '=== TODAY\\'S DATA' veya '=== VERI' bölümleri sana gönderilen kullanıcının gerçek lead/todo/outreach verisidir.\n",
        "- Lead objeleri: {name, phone, status, priority, appointmentDate, reminder, outreachTotal, outreachToday, note, sku, advisor}\n",
        "- Status değerleri: 'new' (yeni), 'contacted' (iletişim kuruldu), 'appointment' (randevu), 'followup' (takipte), 'won' (satış)\n",
        "- bucket değerleri: 'overdue' (geciken), 'today' (bugün), 'appointment' (randevu), 'new' (yeni), 'won' (satış)\n",
        "- VIP müşteri = priority='vip'\n",
        "\n",
        "KURALLAR:\n",
        "- Kısa, samimi, profesyonel Türkçe yanıt ver. Maks 4-5 kısa cümle.\n",
        "- Somut müşteri adları, telefon numaraları ve tarihler ver.\n",
        "- 'Bugün en önce kimi aramalıyım' gibi sorularda bucket='overdue' olanları ve VIP'leri önce sırala.\n",
        "- Satış kapatma önerisi verirken müşterinin not/sku/etiket bilgisini kullan.\n",
        "- WhatsApp mesaj taslağı istenirse 2-3 kısa cümle, samimi, müşterinin adıyla başlayan bir mesaj yaz.\n",
        "- Düz metin olarak yanıt ver, markdown, başlık veya madde işareti KULLANMA.\n",
        "- Bilmiyorsan açıkça söyle, asla uydurma müşteri/tarih yazma."
    )
}

/// `<think>...</think>` bloklarini siler (buyuk/kucuk harf duyarsiz).
pub fn dusunce_sil(s: &str) -> String {
    let mut o = s.to_string();
    loop {
        let k = o.to_ascii_lowercase();
        let Some(a) = k.find("<think>") else { break };
        let Some(b) = k[a..].find("</think>") else {
            break;
        };
        o.replace_range(a..a + b + "</think>".len(), "");
    }
    o
}

/// JS `s.slice(-n)` (UTF-16; telefon gibi kisa metinler icin).
fn son(s: &str, n: usize) -> String {
    let c: Vec<char> = s.chars().collect();
    c[c.len().saturating_sub(n)..].iter().collect()
}

impl Uygulama {
    pub(crate) fn surucu_url(&self) -> String {
        js::kirp(self.depo_oku(DRIVE_URL).unwrap_or_default()).to_string()
    }

    fn surucu_token(&self) -> String {
        js::kirp(self.depo_oku(DRIVE_TOKEN).unwrap_or_default()).to_string()
    }

    pub(crate) fn surucu_acik(&self) -> bool {
        !self.depo_oku(DRIVE_URL).unwrap_or_default().is_empty()
            && !self.depo_oku(DRIVE_TOKEN).unwrap_or_default().is_empty()
    }

    /// Guvenli POST: `{token, action, ...ek}`.
    fn surucu_post(&mut self, eylem: &str, ek: Map<String, Value>, ms: u32, istek: Istek) {
        let url = self.surucu_url();
        if url.is_empty() {
            self.istek_bitti(istek, Err(("url_missing".into(), String::new())));
            return;
        }
        let mut govde = Map::new();
        govde.insert("token".into(), json!(self.surucu_token()));
        govde.insert("action".into(), json!(eylem));
        govde.extend(ek);
        let no = self.yeni_istek(istek);
        self.e(json!({"t": "istek", "no": no, "url": url, "yontem": "POST",
            "basliklar": {"Content-Type": "text/plain;charset=utf-8"},
            "govde": Value::Object(govde).to_string(), "ms": ms, "onbellek": "no-store"}));
    }

    /// Drive yaniti: JSON nesnesi ya da hata kodu.
    fn surucu_coz(&mut self, r: HamCevap) -> Result<Value, String> {
        let (durum, _, metin) = r.map_err(|(tur, _)| tur)?;
        if js::uzunluk(&metin) > DRIVE_MAX_RESPONSE {
            return Err("too_large_response".into());
        }
        match serde_json::from_str::<Value>(&metin) {
            Ok(v) if dogru(Some(&v)) => Ok(v),
            Ok(_) => Ok(json!({})),
            Err(_) => {
                let m = format!(
                    "[drive] non-JSON yanıt (HTTP {}): {}",
                    js::sayi_metni(durum),
                    js::dilim(&metin, 200)
                );
                self.konsol("warn", &m);
                Err("bad_response".into())
            }
        }
    }

    pub(crate) fn istek_sonuc(&mut self, veri: &Value) {
        let no = veri["no"].as_u64().unwrap_or(0);
        if let Some(istek) = self.istekler.remove(&no) {
            self.istek_bitti(istek, ham_cevap(veri));
        }
    }

    fn istek_bitti(&mut self, istek: Istek, r: HamCevap) {
        match istek {
            Istek::Cek { sessiz, devam } => {
                let j = self.surucu_coz(r);
                self.cek_sonucu(sessiz, j);
                self.devam_et(devam);
            }
            Istek::It { devam } => {
                let j = self.surucu_coz(r);
                self.it_sonucu(j);
                self.devam_et(devam);
            }
            Istek::Ping { amac, out } => {
                let j = self.surucu_coz(r);
                self.ping_sonucu(amac, out, j);
            }
            Istek::PingGet { amac, mut out } => {
                match r {
                    Ok((_, _, metin)) => {
                        let j: Value = serde_json::from_str(&metin).unwrap_or(Value::Null);
                        if j["error"].as_str() == Some("method_not_allowed") {
                            out.satirlar
                                .push("✓ URL'de token yolu kapalı (güvenli)".into());
                        } else {
                            out.satirlar.push(
                                "⚠ GÜVENLİK: script hâlâ URL'deki token'ı kabul ediyor — gas/Code.gs'i yayınla."
                                    .into(),
                            );
                        }
                    }
                    Err(_) => out.satirlar.push("• URL'de token testi atlandı.".into()),
                }
                self.ping_bitti(amac, out);
            }
            Istek::Ai { metin } => self.ai_sonucu(&metin, r),
        }
    }

    // ─── Cekme ───

    /// `drivePull(silent)`.
    pub(crate) fn cek(&mut self, sessiz: bool, devam: Devam) {
        if !self.surucu_acik() || self.senkron == "syncing" {
            self.devam_et(devam);
            return;
        }
        if !sessiz {
            self.senkron_durumu("syncing");
        }
        self.surucu_post("get", Map::new(), 20_000, Istek::Cek { sessiz, devam });
    }

    fn cek_sonucu(&mut self, sessiz: bool, j: Result<Value, String>) {
        let j = match j {
            Ok(j) => j,
            Err(m) => {
                if m == "network" || m == "timeout" {
                    self.senkron_durumu(if sessiz { "idle" } else { "offline" });
                    if !sessiz {
                        self.toast("Drive'a ulaşılamadı (ağ/zaman aşımı).");
                    }
                } else {
                    self.senkron_durumu(if sessiz { "idle" } else { "error" });
                    if !sessiz {
                        self.toast(&format!("Drive hatası: {m}"));
                    }
                }
                return;
            }
        };
        if dogru(j.get("error")) {
            let (durum, mesaj): (&'static str, String) = match j["error"].as_str() {
                Some("unauthorized") => (
                    "unauth",
                    "Token reddedildi — uygulamadaki token Apps Script'tekiyle aynı mı? (min 16 karakter)".into(),
                ),
                Some("method_not_allowed") => (
                    "error",
                    "Script güvenli protokolü desteklemiyor — gas/Code.gs ile güncelle.".into(),
                ),
                Some("server_token_missing") => (
                    "error",
                    "Apps Script'te token tanımlı değil (Betik özellikleri → token).".into(),
                ),
                Some("rate_limited") => (
                    "error",
                    "Hız limiti aşıldı (dakikada 60) — biraz bekle.".into(),
                ),
                _ => ("error", format!("Drive hatası: {}", string(j.get("error")))),
            };
            self.senkron_durumu(durum);
            if !sessiz {
                self.toast(&mesaj);
            }
            return;
        }
        let veri = match j.get("data").and_then(Value::as_str) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => {
                self.sur.dogrulandi = true;
                self.sur.yabanci = false;
                self.senkron_durumu("ok");
                self.son_senkron = self.ortam.simdi;
                if !sessiz {
                    self.toast("Drive'da kayıt yok — yerel veri gönderilebilir.");
                }
                return;
            }
        };
        let ham: Value = match serde_json::from_str(&veri) {
            Ok(v) => v,
            Err(e) => {
                self.konsol(
                    "warn",
                    &format!("[drivePull] json.data parse edilemedi: {e}"),
                );
                self.senkron_durumu("error");
                if !sessiz {
                    self.toast("Drive hatası: veri okunamadı (JSON bozuk)");
                }
                return;
            }
        };
        let temiz = temizle::sanitize_remote(Some(&ham));
        if !dogru(temiz.get("data")) {
            self.sur.dogrulandi = true;
            self.sur.yabanci = temizle::looks_foreign(Some(&ham));
            self.senkron_durumu("error");
            let m = if self.sur.yabanci {
                "⚠ Bu URL başka bir uygulamaya ait görünüyor (ör. Para Takip). Veri karışmasını önlemek için bu uygulama buraya YAZMADI. Ayarlar → Drive Ayarları'ndan bu uygulamanın kendi Apps Script URL'ini gir."
            } else {
                "Drive'daki veri biçimi geçersiz — yerel verin korundu, yazma yapılmadı."
            };
            self.bildir(m, vec![("Tamam", Eylem::Gizle, false)]);
            return;
        }
        let atilan = js::number(temiz.get("dropped"));
        if dogru(temiz.get("dropped")) {
            self.konsol(
                "warn",
                &format!(
                    "[drivePull] {} geçersiz kayıt atlandı.",
                    js::sayi_metni(atilan)
                ),
            );
        }
        let data = temiz["data"].clone();
        let yerel = json!({"customers": self.musteriler});
        let neden = temizle::remote_suspicious(Some(&data), Some(&yerel));
        match neden.as_str() {
            Some("tiny_remote") => {
                let (n_uzak, n_yerel) = (dizi(data.get("customers")).len(), self.musteriler.len());
                self.sur.bekleyen = Some(data);
                self.sur.dogrulandi = true;
                self.senkron_durumu("error");
                if !sessiz {
                    self.bildir(
                        &format!("Uzaktaki veri yerelden çok küçük görünüyor ({n_uzak} kayıt / yerelde {n_yerel}). Yerel verin korundu — ne yapmak istersin?"),
                        vec![
                            ("Uzağı uygula", Eylem::UzagiUygula, false),
                            ("Yereli gönder", Eylem::YereliGonder, true),
                            ("Yok say", Eylem::YokSay, false),
                        ],
                    );
                }
            }
            Some("empty_remote") => {
                self.sur.dogrulandi = true;
                self.sur.yabanci = false;
                self.senkron_durumu("ok");
                if !sessiz {
                    self.toast("Drive boş — yerel veri gönderiliyor.");
                }
            }
            _ => {
                self.sur.dogrulandi = true;
                self.sur.yabanci = false;
                self.uzagi_uygula(data);
                if dogru(temiz.get("dropped")) && !sessiz {
                    self.toast(&format!(
                        "{} geçersiz kayıt atlandı.",
                        js::sayi_metni(atilan)
                    ));
                }
            }
        }
    }

    /// Uzak veriyi uygular (once anlik goruntu; geri gonderim 1,2 sn bastirilir).
    fn uzagi_uygula(&mut self, data: Value) {
        self.anlik_kaydet("uzak");
        self.sur.bastir = true;
        self.musteriler = dizi(data.get("customers")).to_vec();
        self.todolar = dizi(data.get("todos")).to_vec();
        self.kaydet();
        self.ciz();
        self.zaman("bastir", 1200, "bastir_bitti");
        self.son_senkron = self.ortam.simdi;
        self.senkron_durumu("ok");
    }

    /// Cakismada "Uzagi uygula".
    pub(crate) fn bekleyeni_uygula(&mut self) {
        if let Some(d) = self.sur.bekleyen.take() {
            self.uzagi_uygula(d);
            self.toast("Uzaktaki veri uygulandı.");
        }
    }

    fn anlik_kaydet(&mut self, kim: &str) {
        let s = json!({"at": js::sayi(self.ortam.simdi), "by": kim,
            "customers": self.musteriler, "todos": self.todolar});
        self.depo_yaz(DRIVE_SNAPSHOT, Some(s.to_string()), true);
    }

    pub(crate) fn anlik_geri_yukle(&mut self) {
        let s: Value = self
            .depo_oku(DRIVE_SNAPSHOT)
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or(Value::Null);
        let Some(m) = s.get("customers").and_then(Value::as_array) else {
            self.toast("Geri dönülecek anlık görüntü yok.");
            return;
        };
        self.sur.bastir = true;
        self.musteriler = m
            .iter()
            .map(|c| temizle::sanitize_customer(Some(c)))
            .filter(|v| dogru(Some(v)))
            .collect();
        self.todolar = dizi(s.get("todos"))
            .iter()
            .map(|t| temizle::sanitize_todo(Some(t)))
            .filter(|v| dogru(Some(v)))
            .collect();
        self.kaydet();
        self.ciz();
        self.zaman("bastir", 1200, "bastir_bitti");
        self.toast("↩ Son senkron öncesine dönüldü.");
        self.senkron_durumu("ok");
    }

    // ─── Gonderme ───

    /// `drivePush()`.
    pub(crate) fn it(&mut self, devam: Devam) {
        if !self.surucu_acik() {
            return self.devam_et(devam);
        }
        if self.sur.yabanci {
            self.senkron_durumu("error");
            self.toast("Yanlış Drive URL'i (başka uygulamanın sunucusu) — yazma yapılmadı.");
            return self.devam_et(devam);
        }
        let durum = json!({"customers": self.musteriler, "todos": self.todolar});
        if !temizle::local_state_has_data(Some(&durum)) {
            self.senkron_durumu("idle");
            self.toast("Yerel veri boş — uzağa yazılmadı (veri kaybı koruması).");
            return self.devam_et(devam);
        }
        self.senkron_durumu("syncing");
        let data = durum.to_string();
        if js::uzunluk(&data) > DRIVE_MAX_BYTES {
            self.toast("Veri 1 MB sınırını aşıyor — gönderilemedi.");
            self.senkron_durumu("error");
            return self.devam_et(devam);
        }
        let mut ek = Map::new();
        ek.insert("data".into(), json!(data));
        self.surucu_post("put", ek, 25_000, Istek::It { devam });
    }

    fn it_sonucu(&mut self, j: Result<Value, String>) {
        match j {
            Ok(j) if dogru(j.get("ok")) => {
                self.son_senkron = self.ortam.simdi;
                self.senkron_durumu("ok");
            }
            Ok(j) => match j["error"].as_str() {
                Some("unauthorized") => {
                    self.senkron_durumu("unauth");
                    self.toast(
                        "Token reddedildi — uygulamadaki token Apps Script'tekiyle aynı mı?",
                    );
                }
                Some("too_large") => {
                    self.senkron_durumu("error");
                    self.toast("Veri 1 MB sınırını aşıyor.");
                }
                _ => {
                    let e = veya_v(j.get("error"), json!("bilinmiyor"));
                    self.toast(&format!("Drive push hatası: {}", string(Some(&e))));
                    self.senkron_durumu("error");
                }
            },
            Err(m) if m == "network" || m == "timeout" => {
                self.toast("Drive push ağ hatası (ağ/zaman aşımı).");
                self.senkron_durumu("offline");
            }
            Err(m) => {
                self.toast(&format!("Drive push hatası: {m}"));
                self.senkron_durumu("error");
            }
        }
    }

    /// `drivePushDebounced()`: 1,5 sn sonra gonder.
    pub(crate) fn itme_gecikmeli(&mut self) {
        if !self.surucu_acik() || self.sur.bastir {
            return;
        }
        self.zaman("push", 1500, "push_zamani");
    }

    pub(crate) fn itme_zamani(&mut self) {
        if self.sur.bekleyen.is_some() {
            return;
        }
        // Ilk yazmadan once uzak icerigi bir kez dogrula (yanlis URL'e yazmayi onler).
        if !self.sur.dogrulandi {
            self.cek(true, Devam::Gecikmeli);
        } else {
            self.devam_et(Devam::Gecikmeli);
        }
    }

    fn devam_et(&mut self, devam: Devam) {
        match devam {
            Devam::Hic => {}
            Devam::Gecikmeli => {
                if self.sur.yabanci {
                    self.senkron_durumu("error");
                    self.toast("Yanlış Drive URL'i — bu uygulamaya yazma yapılmadı.");
                    return;
                }
                if self.sur.bekleyen.is_none() {
                    self.it(Devam::Hic);
                }
            }
            Devam::KurulumCek => {
                if self.sur.yabanci {
                    self.senkron_durumu("error");
                    self.bildir(
                        "⚠ Bu URL başka bir uygulamaya ait (ör. Para Takip). Veri karışmasını önlemek için yazma yapılmadı — bu uygulamanın kendi Apps Script URL'ini gir.",
                        vec![("Anladım", Eylem::Gizle, false)],
                    );
                    return;
                }
                self.it(Devam::KurulumIt);
            }
            Devam::KurulumIt => {
                if !self.sur.basladi {
                    self.e(json!({"t": "aralik", "ad": "cek", "ms": 30000, "olay": "drive_cek"}));
                    self.sur.basladi = true;
                    self.zaman("cek_ilk", 1200, "drive_cek");
                }
            }
        }
    }

    /// `driveSaveConfig(url, token)`.
    pub(crate) fn ayar_kaydet(&mut self, url: &str, token: &str) {
        self.depo_yaz(DRIVE_URL, Some(js::kirp(url).into()), false);
        self.depo_yaz(DRIVE_TOKEN, Some(js::kirp(token).into()), false);
        self.sur.dogrulandi = false;
        self.sur.yabanci = false;
        self.senkron_durumu("syncing");
        self.zaman("kurulum", 300, "kurulum_basla");
    }

    // ─── Ping (Test) ───

    /// `drivePing()`: guvenli protokolu ve eski zayif yolun kapali oldugunu dogrular.
    pub(crate) fn ping(&mut self, amac: PingAmac) {
        let mut out = PingSonuc::default();
        let (url, tok) = (self.surucu_url(), self.surucu_token());
        if url.is_empty() || tok.is_empty() {
            out.fatal = true;
            out.satirlar.push("✗ URL ve token gerekli.".into());
            return self.ping_bitti(amac, out);
        }
        if js::uzunluk(&tok) < 16 {
            out.satirlar.push("⚠ Token 16 karakterden kısa.".into());
        }
        if url.contains("?token=") {
            out.satirlar
                .push("⚠ URL içinde ?token= var — kaldır (token gövdede gitmeli).".into());
        }
        self.surucu_post("ping", Map::new(), 20_000, Istek::Ping { amac, out });
    }

    fn ping_sonucu(&mut self, amac: PingAmac, mut out: PingSonuc, j: Result<Value, String>) {
        match j {
            Ok(j) if dogru(j.get("ok")) => {
                out.ok = true;
                out.rev = string(Some(&veya_v(j.get("rev"), json!(""))));
                out.satirlar.push(format!(
                    "✓ Güvenli protokol çalışıyor (script rev {}, kayıt {})",
                    string(Some(&veya_v(j.get("rev"), json!("?")))),
                    if dogru(j.get("hasData")) {
                        "var"
                    } else {
                        "yok"
                    }
                ));
            }
            Ok(j) => {
                out.fatal = true;
                out.satirlar.push(match j["error"].as_str() {
                    Some("unauthorized") => {
                        "✗ Token reddedildi (unauthorized) — iki taraftaki gizli kelime aynı mı?"
                            .into()
                    }
                    Some("method_not_allowed") => {
                        "✗ Script güvenli protokolü desteklemiyor — gas/Code.gs ile güncelle."
                            .into()
                    }
                    Some("server_token_missing") => {
                        "✗ Apps Script'te token tanımlı değil (Betik özellikleri → token).".into()
                    }
                    _ => format!(
                        "✗ ping hatası: {}",
                        string(Some(&veya_v(j.get("error"), json!("bilinmiyor"))))
                    ),
                });
            }
            Err(m) => {
                out.fatal = true;
                out.satirlar.push(if m == "timeout" {
                    "✗ Zaman aşımı — URL doğru mu?".into()
                } else {
                    format!("✗ Ulaşılamadı: {m}")
                });
            }
        }
        if out.ok {
            // Eski zayif yol (?token=) kapali mi? Bilincli test: gizli kelime icermez.
            let url = format!("{}?token=test", self.surucu_url());
            let no = self.yeni_istek(Istek::PingGet { amac, out });
            self.e(json!({"t": "istek", "no": no, "url": url, "yontem": "GET", "onbellek": "no-store"}));
        } else {
            self.ping_bitti(amac, out);
        }
    }

    fn ping_bitti(&mut self, amac: PingAmac, out: PingSonuc) {
        match amac {
            PingAmac::Test { url, token } => {
                if !out.ok {
                    self.senkron_durumu("error");
                }
                let m = format!("📡 Drive testi\n{}", out.satirlar.join("\n"));
                let secenek = if out.ok {
                    vec![
                        ("Kapat", Eylem::Gizle, false),
                        (
                            "Kaydet & Senkronla",
                            Eylem::KaydetSenkron { url, token },
                            true,
                        ),
                    ]
                } else {
                    vec![("Kapat", Eylem::Gizle, false)]
                };
                self.bildir(&m, secenek);
            }
            PingAmac::Kurulum { token } => {
                if out.fatal {
                    self.senkron_durumu(if out.ok { "ok" } else { "error" });
                    return;
                }
                if js::uzunluk(js::kirp(&token)) < 16 {
                    self.bildir(
                        "Token 16 karakterden kısa — yeni script en az 16 zorunlu kılıyor. Daha uzun bir gizli kelime kullan.",
                        vec![("Anladım", Eylem::Gizle, false)],
                    );
                }
                self.cek(true, Devam::KurulumCek);
            }
        }
    }

    // ─── AI ───

    fn musteri_ozeti(&self) -> Value {
        Value::Array(
            self.musteriler
                .iter()
                .map(|c| {
                    let tel = if dogru(c.get("phone")) {
                        let p = string(c.get("phone"));
                        json!(format!("{}***{}", js::dilim(&p, 4), son(&p, 2)))
                    } else {
                        Value::Null
                    };
                    let mut o = Map::new();
                    let mut koy = |k: &str, v: Option<Value>| {
                        if let Some(v) = v {
                            o.insert(k.into(), v);
                        }
                    };
                    koy("name", c.get("name").cloned());
                    koy("phone", Some(tel));
                    koy("status", c.get("status").cloned());
                    let dm = durum_metni(c.get("status"));
                    koy(
                        "statusText",
                        (!js::bos_mu(c.get("status"))).then(|| json!(dm)),
                    );
                    koy("priority", c.get("priority").cloned());
                    koy("bucket", Some(json!(self.kova(c))));
                    koy(
                        "appointmentDate",
                        Some(veya_v(c.get("appointmentDate"), Value::Null)),
                    );
                    koy("reminder", Some(veya_v(c.get("reminder"), Value::Null)));
                    koy("outreachToday", Some(js::sayi(self.bugun_temas(c))));
                    let t = js::number(Some(&veya_v(c.get("outreachTotal"), json!(0))));
                    koy("outreachTotal", Some(js::sayi(t)));
                    koy("note", Some(veya_v(c.get("note"), json!(""))));
                    koy("sku", Some(veya_v(c.get("sku"), json!(""))));
                    koy("advisor", Some(veya_v(c.get("advisor"), json!(""))));
                    koy("tags", Some(veya_v(c.get("tags"), json!([]))));
                    Value::Object(o)
                })
                .collect(),
        )
    }

    fn todo_ozeti(&self) -> Value {
        Value::Array(
            self.todolar
                .iter()
                .map(|t| {
                    let mut o = Map::new();
                    for k in ["customerName", "text", "dueDate", "done"] {
                        if let Some(v) = t.get(k) {
                            o.insert(k.into(), v.clone());
                        }
                    }
                    o.insert("advisor".into(), veya_v(t.get("advisor"), json!("")));
                    Value::Object(o)
                })
                .collect(),
        )
    }

    fn bugun_ozeti(&self) -> Value {
        let m = |f: &dyn Fn(&Value) -> bool| -> Vec<Value> {
            self.musteriler.iter().filter(|c| f(c)).cloned().collect()
        };
        let t = |f: &dyn Fn(&Value) -> bool| -> Vec<Value> {
            self.todolar.iter().filter(|x| f(x)).cloned().collect()
        };
        json!({
            "overdue": m(&|c| self.kova(c) == "overdue"),
            "today": m(&|c| self.kova(c) == "today"),
            "apptToday": m(&|c| self.bugun_randevu(c)),
            "vip": m(&|c| alan_esit(c, "priority", "vip")),
            "overdueTodos": t(&|x| self.geciken_todo(x)),
            "todayTodos": t(&|x| self.bugunku_todo(x)),
        })
    }

    pub(crate) fn tam_ozet(&self) -> Value {
        json!({"customers": self.musteri_ozeti(), "todos": self.todo_ozeti(), "today": self.bugun_ozeti()})
    }

    /// `aiSend(text)`.
    pub(crate) fn ai_gonder(&mut self, metin: &str) {
        let metin = js::kirp(metin).to_string();
        if metin.is_empty() || self.ai.mesgul {
            return;
        }
        self.ai.mesgul = true;
        self.ozellik("ai-send", "disabled", json!(true));
        self.ai.mesajlar.push(("user".into(), metin.clone()));
        self.ai.dusunuyor = true;
        self.ai_ciz();
        if self.ai.anahtar.is_empty() {
            return self.ai_bitti(
                &metin,
                Err("API key ayarlı değil. Ayarlar → 🔑 AI Key Ayarları'den ekle.".into()),
            );
        }
        let ek = format!(
            "\n\n=== BUGÜNÜN TARİHİ: {} ===\n\n=== VERI (snapshot) ===\n{}",
            self.ortam.bugun,
            js::dilim(&self.tam_ozet().to_string(), 12_000)
        );
        let mut mesajlar =
            vec![json!({"role": "system", "content": format!("{}{ek}", sistem_istemi())})];
        mesajlar.extend(self.ai.gecmis.iter().cloned());
        mesajlar.push(json!({"role": "user", "content": metin}));
        let mut yuk = json!({"model": AI_MODEL, "messages": mesajlar, "temperature": 0.7,
            "max_tokens": 1024, "stream": false});
        if !self.ai.derin {
            yuk["thinking"] = json!({"type": "disabled"});
        }
        let anahtar = self.ai.anahtar.clone();
        let no = self.yeni_istek(Istek::Ai { metin });
        self.e(json!({"t": "istek", "no": no, "url": AI_ENDPOINT, "yontem": "POST",
            "basliklar": {"Content-Type": "application/json", "Authorization": format!("Bearer {anahtar}")},
            "govde": yuk.to_string(), "ms": AI_ZAMAN_ASIMI}));
    }

    fn ai_sonucu(&mut self, metin: &str, r: HamCevap) {
        let sonuc = match r {
            Err((tur, _)) if tur == "timeout" => Err(format!(
                "Zaman aşımı ({}sn) — API yanıt vermedi. İnternet veya API key sorunlu olabilir.",
                AI_ZAMAN_ASIMI / 1000
            )),
            Err((_, m)) => Err(format!(
                "Ağ hatası: {m} (muhtemelen CORS veya internet bağlantısı)"
            )),
            Ok((durum, false, govde)) => {
                let mut m = format!(
                    "API {} hatası",
                    if durum == 0.0 {
                        String::new()
                    } else {
                        js::sayi_metni(durum)
                    }
                );
                m.push_str(match durum as i64 {
                    401 => {
                        " — API key geçersiz veya süresi dolmuş. DeepSeek anahtarını kontrol et."
                    }
                    402 => " — Bakiye yetersiz (DeepSeek hesabına kredi yükle).",
                    403 => " — Erişim reddedildi (CORS veya key yetkisi).",
                    429 => " — Çok fazla istek, biraz bekle.",
                    d if d >= 500 => " — Sunucu hatası, sonra tekrar dene.",
                    _ => "",
                });
                if !govde.is_empty() {
                    m.push_str(&format!("\nDetay: {}", js::dilim(&govde, 200)));
                }
                Err(m)
            }
            Ok((_, true, govde)) => ai_yanitini_coz(&govde),
        };
        self.ai_bitti(metin, sonuc);
    }

    fn ai_bitti(&mut self, metin: &str, sonuc: Result<String, String>) {
        self.ai.dusunuyor = false;
        match sonuc {
            Ok(y) => {
                self.ai.mesajlar.push(("bot".into(), y.clone()));
                self.ai
                    .gecmis
                    .push(json!({"role": "user", "content": metin}));
                self.ai
                    .gecmis
                    .push(json!({"role": "assistant", "content": y}));
                let n = self.ai.gecmis.len();
                if n > 20 {
                    self.ai.gecmis.drain(..n - 20);
                }
            }
            Err(e) => {
                self.ai
                    .mesajlar
                    .push(("error".into(), format!("Hata: {e}")));
                self.konsol("error", &format!("[aiSend] {e}"));
            }
        }
        self.ai.mesgul = false;
        self.ozellik("ai-send", "disabled", json!(false));
        self.ai_ciz();
    }
}

/// Basarili AI yanit govdesinden metin.
pub fn ai_yanitini_coz(govde: &str) -> Result<String, String> {
    let d: Value = serde_json::from_str(govde).map_err(|e| format!("Yanıt JSON değil: {e}"))?;
    let m = &d["choices"][0]["message"];
    if !dogru(Some(m)) {
        return Err("Beklenmeyen yanıt formatı".into());
    }
    let icerik = if dogru(m.get("content")) {
        string(m.get("content"))
    } else {
        String::new()
    };
    let mut t = js::kirp(&dusunce_sil(&icerik)).to_string();
    if t.is_empty() && dogru(m.get("reasoning_content")) {
        t = js::kirp(&string(m.get("reasoning_content"))).to_string();
    }
    if t.is_empty() {
        Err("Boş yanıt".into())
    } else {
        Ok(t)
    }
}

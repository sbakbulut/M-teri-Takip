//! Arayuz HTML uretimi: KPI, randevu ve gorev listeleri, lead kartlari, filtreler, AI sohbeti,
//! Drive bildirimi ve CA Excel raporu.
//!
//! Butun metinler HTML kacisli yazilir (eski JS surumu adlari kacissiz ekliyordu).

use std::cmp::Ordering;

use serde_json::{Value, json};

use crate::arayuz::{ADVISORS, Uygulama};
use crate::gorunum;
use crate::js::{self, dogru, number, sayi_metni, string};

// ─── Yardimcilar ───

/// HTML metni / oznitelik kacisi.
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

/// JS sablonundaki `${v}` (kacisli).
pub fn h(v: Option<&Value>) -> String {
    esc(&string(v))
}

/// JS `v || yedek` metin olarak.
pub fn veya(v: Option<&Value>, yedek: &str) -> String {
    if dogru(v) { string(v) } else { yedek.into() }
}

/// JS `Array.prototype.join` (`null`/`undefined` -> bos).
pub fn birlestir(v: Option<&Value>, ayrac: &str) -> String {
    match v {
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| {
                if js::bos_mu(Some(x)) {
                    String::new()
                } else {
                    string(Some(x))
                }
            })
            .collect::<Vec<_>>()
            .join(ayrac),
        _ => String::new(),
    }
}

/// `x || []` dizisi.
pub fn dizi(v: Option<&Value>) -> &[Value] {
    match v {
        Some(Value::Array(a)) => a,
        _ => &[],
    }
}

/// `statusText(s)`; bilinmeyen deger aynen (bos deger -> bos).
pub fn durum_metni(v: Option<&Value>) -> String {
    match v.and_then(Value::as_str) {
        Some("new") => "Yeni müşteri".into(),
        Some("contacted") => "İletişim kuruldu".into(),
        Some("appointment") => "Appointment yapıldı".into(),
        Some("followup") => "Takipte".into(),
        Some("won") => "Satış yapıldı".into(),
        _ if js::bos_mu(v) => String::new(),
        _ => string(v),
    }
}

/// JS sayisi metni (`${Number(x)}`).
pub fn sayi(x: f64) -> String {
    sayi_metni(x)
}

/// Alanin metin degeri `===` karsilastirmasi.
pub fn alan_esit(c: &Value, k: &str, s: &str) -> bool {
    c.get(k).and_then(Value::as_str) == Some(s)
}

/// Turkce siralama anahtari (yaklasik `localeCompare(x, "tr")`).
fn tr_birincil(c: char) -> (u8, u32) {
    const ALFABE: &str = "aâbcçdefgğhıiîjklmnoöpqrsştuûüvwxyz";
    let k = match c {
        'I' => 'ı',
        'İ' => 'i',
        _ => c.to_lowercase().next().unwrap_or(c),
    };
    if let Some(i) = ALFABE.chars().position(|a| a == k) {
        (3, i as u32)
    } else if k.is_ascii_digit() {
        (2, k as u32)
    } else if k.is_alphanumeric() {
        (4, k as u32)
    } else {
        (1, k as u32)
    }
}

/// `a.localeCompare(b, "tr")` yaklasigi: once harf sirasi, sonra kucuk harf once.
pub fn tr_karsilastir(a: &str, b: &str) -> Ordering {
    let pa: Vec<_> = a.chars().map(tr_birincil).collect();
    let pb: Vec<_> = b.chars().map(tr_birincil).collect();
    pa.cmp(&pb).then_with(|| {
        let ka: Vec<bool> = a.chars().map(char::is_uppercase).collect();
        let kb: Vec<bool> = b.chars().map(char::is_uppercase).collect();
        ka.cmp(&kb)
    })
}

/// Esitlige gore tekillestirme (ilk gorulen sira).
pub fn tekil(v: impl IntoIterator<Item = Value>) -> Vec<Value> {
    let mut o: Vec<Value> = Vec::new();
    for x in v {
        if !o.contains(&x) {
            o.push(x);
        }
    }
    o
}

const KOVA_SIRASI: [(&str, u8); 6] = [
    ("overdue", 0),
    ("today", 1),
    ("appointment", 2),
    ("new", 3),
    ("all", 4),
    ("won", 5),
];

fn kova_sirasi(k: &str) -> u8 {
    KOVA_SIRASI
        .iter()
        .find(|(a, _)| *a == k)
        .map_or(4, |(_, n)| *n)
}

pub const HIZLI_FILTRELER: [(&str, &str); 9] = [
    ("open", "Açık"),
    ("today", "Bugün"),
    ("overdue", "Geciken"),
    ("new", "Yeni"),
    ("contacted", "İletişim"),
    ("appointment", "Appointment"),
    ("vip", "VIP"),
    ("won", "Satış"),
    ("all", "Tümü"),
];

pub const TODO_FILTRELER: [(&str, &str); 6] = [
    ("pending", "Açık"),
    ("today", "Bugün"),
    ("overdue", "Geciken"),
    ("upcoming", "Yaklaşan"),
    ("done", "Tamamlanan"),
    ("all", "Tümü"),
];

/// AI sohbetinin bos hali (oneri dugmeleri).
pub const AI_BOS: &str = concat!(
    r#"<div class="ai-empty"> <b>Merhaba, ben senin CRM danışmanınım.</b> "#,
    "Lead'lerin, randevu ve to-do'ların üzerinden sorular sorabilirsin. ",
    r#"<div style="margin-top:14px;display:grid;gap:8px">"#,
    r#"<button class="ai-suggest" data-o="ai_oneri" data-metin="Bugün en önce hangi müşteriyi aramalıyım?">📞 Bugün en önce hangi müşteriyi aramalıyım?</button> "#,
    r#"<button class="ai-suggest" data-o="ai_oneri" data-metin="Geciken takiplerim var mı, varsa kimler?">⏰ Geciken takiplerim var mı, kimler?</button> "#,
    r#"<button class="ai-suggest" data-o="ai_oneri" data-metin="Bu hafta hangi günlerim boş, kaç appointment var?">📅 Bu hafta appointment yoğunluğu nasıl?</button> "#,
    r#"<button class="ai-suggest" data-o="ai_oneri" data-metin="VIP müşterilerim için ne yapmam lazım?">💎 VIP müşteriler için öneri</button> "#,
    "</div></div>"
);

impl Uygulama {
    // ─── Musteri yardimcilari ───

    pub(crate) fn kova(&self, c: &Value) -> &'static str {
        gorunum::bucket(Some(c), &self.ortam.bugun)
    }

    pub(crate) fn bugun_randevu(&self, c: &Value) -> bool {
        gorunum::is_today_appointment(Some(c), &self.ortam.bugun)
    }

    pub(crate) fn bugun_temas(&self, c: &Value) -> f64 {
        gorunum::outreach_today(Some(c), &self.ortam.bugun)
    }

    pub(crate) fn fark(&self, tarih: Option<&Value>) -> f64 {
        gorunum::diff(tarih, &self.ortam.bugun)
    }

    /// `unique(k)`: dolu degerler, tekil.
    pub(crate) fn tekil_alan(&self, k: &str) -> Vec<Value> {
        tekil(
            self.musteriler
                .iter()
                .filter_map(|c| c.get(k))
                .filter(|v| dogru(Some(v)))
                .cloned(),
        )
    }

    fn tum_etiketler(&self) -> Vec<Value> {
        tekil(
            self.musteriler
                .iter()
                .flat_map(|c| dizi(c.get("tags")).iter().cloned()),
        )
    }

    /// Lead formundaki CA onerileri.
    pub(crate) fn ca_secenekleri(&self) -> String {
        let adlar = tekil(
            ADVISORS.iter().map(|a| json!(a)).chain(
                self.tekil_alan("advisor")
                    .into_iter()
                    .filter(|v| v.as_str() != Some("Ece")),
            ),
        );
        adlar
            .iter()
            .map(|n| format!(r#"<option value="{}"></option>"#, h(Some(n))))
            .collect()
    }

    fn filtrelenmis(&self) -> Vec<&Value> {
        let q = gorunum::normalize_text(Some(&json!(self.arama)));
        let mut liste: Vec<(&Value, &'static str)> = self
            .musteriler
            .iter()
            .map(|c| (c, self.kova(c)))
            .filter(|(c, k)| {
                let parca = [
                    birlestir(Some(&json!([c.get("name"), c.get("phone")])), " "),
                    birlestir(Some(&json!([c.get("sku"), c.get("note")])), " "),
                    durum_metni(c.get("status")),
                    gorunum::fmt(Some(&self.randevu_v(c))),
                    birlestir(c.get("tags"), " "),
                ];
                let metin = gorunum::normalize_text(Some(&json!(parca.join(" "))));
                let eslesir = q.is_empty() || metin.contains(&q);
                let f = &self.filtre;
                let durum = c.get("status").and_then(Value::as_str);
                let fk = !q.is_empty()
                    || f == "all"
                    || *k == f
                    || durum == Some(f.as_str())
                    || (f == "open" && durum != Some("won"))
                    || (f == "vip" && alan_esit(c, "priority", "vip"));
                let ca = self.ca == "all" || alan_esit(c, "advisor", &self.ca);
                let et = self.etiket == "all"
                    || dizi(c.get("tags"))
                        .iter()
                        .any(|t| t.as_str() == Some(&self.etiket));
                eslesir && fk && ca && et
            })
            .collect();
        liste.sort_by_key(|(_, k)| kova_sirasi(k));
        liste.into_iter().map(|(c, _)| c).collect()
    }

    /// `apptDate(c)`.
    pub(crate) fn randevu_v(&self, c: &Value) -> Value {
        match c.get("appointmentDate") {
            Some(v) if dogru(Some(v)) => v.clone(),
            _ => json!(""),
        }
    }

    fn kart_sinifi(&self, c: &Value) -> &'static str {
        if self.kova(c) == "overdue" {
            return "overdue";
        }
        for (d, s) in [
            ("won", "status-won"),
            ("appointment", "status-appointment"),
            ("contacted", "status-contacted"),
            ("new", "status-new"),
        ] {
            if alan_esit(c, "status", d) {
                return s;
            }
        }
        if alan_esit(c, "priority", "vip") {
            "vip"
        } else {
            ""
        }
    }

    fn kart(&self, c: &Value) -> String {
        let id = h(c.get("id"));
        let vip = alan_esit(c, "priority", "vip");
        let randevu = self.randevu_v(c);
        let appt = if alan_esit(c, "status", "appointment") && dogru(Some(&randevu)) {
            format!(
                r#"<div class="appointment-line">📅 Appointment: {}</div>"#,
                esc(&gorunum::fmt(Some(&randevu)))
            )
        } else {
            String::new()
        };
        let toplam = number(Some(&json!(veya_v(c.get("outreachTotal"), json!(0)))));
        let temas = format!(
            r#"<div class="outreach-line">📞 Bugünkü outreach: {} • Toplam: {}</div>"#,
            sayi(self.bugun_temas(c)),
            sayi(toplam)
        );
        let danisman = if dogru(c.get("advisor")) {
            format!("• {}", h(c.get("advisor")))
        } else {
            String::new()
        };
        let urun = if dogru(c.get("sku")) {
            format!(r#"<div class="product">Ürün: {}</div>"#, h(c.get("sku")))
        } else {
            String::new()
        };
        let not = if dogru(c.get("note")) {
            format!(r#"<div class="note">{}</div>"#, h(c.get("note")))
        } else {
            String::new()
        };
        let gecmis: String = dizi(c.get("history"))
            .iter()
            .rev()
            .take(5)
            .map(|x| format!(r#"<div class="mini-item"><b>{}</b></div>"#, h(Some(x))))
            .collect();
        let gecmis = if gecmis.is_empty() {
            r#"<div class="mini-item"><span>Henüz hareket yok</span></div>"#.to_string()
        } else {
            gecmis
        };
        let dugme = |sinif: &str, o: &str, yazi: &str, stil: &str| {
            format!(
                r#"<button class="mini{sinif}" data-o="{o}" data-id="{id}"{stil}>{yazi}</button>"#
            )
        };
        format!(
            concat!(
                r#"<div class="card {}"><div class="card-top"><div><div class="name">{}"#,
                r#"<span class="status-badge {}">{}</span></div><div class="meta">{} {} {}</div></div>"#,
                r#"<div style="font-size:18px">{}</div></div>{}{}{}<div class="next">🎯 {}</div>"#,
                r#"<div class="row">{}{}{}{}{}{}</div><details class="details"><summary>Detay &amp; notlar</summary>"#,
                r#"<div class="details-body">{}<div class="mini-list">{}</div></div></details></div>"#
            ),
            self.kart_sinifi(c),
            h(c.get("name")),
            h(c.get("status")),
            esc(&durum_metni(c.get("status"))),
            esc(&veya(c.get("phone"), "")),
            danisman,
            if vip { "• 💎 VIP" } else { "" },
            if vip { "💎" } else { "" },
            urun,
            appt,
            temas,
            esc(&gorunum::next_action(Some(c), &self.ortam.bugun)),
            dugme(" primary", "wa", "WhatsApp", ""),
            dugme(" dark", "ara", "Ara", ""),
            dugme(" green", "randevu", "App.", ""),
            dugme("", "ertele", "+3g", ""),
            dugme("", "duzenle", "Düzenle", ""),
            dugme(
                "",
                "sil",
                "Sil",
                r#" style="background:#fee2e2;color:#991b1b;border-color:#fee2e2""#
            ),
            not,
            gecmis
        )
    }

    fn randevu_listesi(&self, liste: &[&Value]) -> String {
        if liste.is_empty() {
            return r#"<div class="mini-item"><span>Bugün appointment yok.</span></div>"#.into();
        }
        liste
            .iter()
            .map(|c| {
                format!(
                    r#"<div class="mini-item"><b>{}</b><span>{} • {} • {}</span></div>"#,
                    h(c.get("name")),
                    esc(&veya(c.get("advisor"), "-")),
                    esc(&veya(c.get("sku"), "ürün yok")),
                    esc(&veya(c.get("phone"), ""))
                )
            })
            .collect()
    }

    // ─── Gorevler ───

    fn todo_etiketi(&self, t: &Value) -> (&'static str, String) {
        let tarih = t.get("dueDate");
        if !dogru(tarih) {
            return ("normal", "Tarihsiz".into());
        }
        if tarih.and_then(Value::as_str) == Some(self.ortam.bugun.as_str()) {
            return ("today", "Bugün".into());
        }
        let d = self.fark(tarih);
        if d > 0.0 {
            return ("overdue", format!("Geciken • {}", gorunum::fmt(tarih)));
        }
        if d == -1.0 {
            return ("today", "Yarın".into());
        }
        ("upcoming", gorunum::fmt(tarih))
    }

    fn todo_karti(&self, t: &Value) -> String {
        let (sinif, etiket) = self.todo_etiketi(t);
        let id = h(t.get("id"));
        let bitti = dogru(t.get("done"));
        let ca = if dogru(t.get("advisor")) {
            format!(
                r#"<span class="todo-tag">CA: {}</span>"#,
                h(t.get("advisor"))
            )
        } else {
            String::new()
        };
        let gec = if sinif == "overdue" {
            r#"<span class="todo-tag overdue">⚠ Gecikti</span>"#
        } else {
            ""
        };
        format!(
            concat!(
                r#"<div class="todo-item {}"><div class="todo-check {}" data-o="todo_isaret" data-id="{}">{}</div>"#,
                r#"<div class="todo-content"><div class="todo-customer">{}<span class="todo-tag {}">{}</span>{}</div>"#,
                r#"<div class="todo-text">{}</div><div class="todo-meta">{}</div></div><div class="todo-actions">"#,
                r#"<button class="todo-edit" data-o="todo_ac" data-id="{}" title="Düzenle" aria-label="Düzenle">✎</button>"#,
                r#"<button class="todo-del" data-o="todo_sil" data-id="{}" title="Sil" aria-label="Sil">×</button></div></div>"#
            ),
            if bitti { "done" } else { "" },
            if bitti { "checked" } else { "" },
            id,
            if bitti { "✓" } else { "" },
            h(t.get("customerName")),
            sinif,
            esc(&etiket),
            gec,
            h(t.get("text")),
            ca,
            id,
            id
        )
    }

    pub(crate) fn acik_mi(t: &Value) -> bool {
        !dogru(t.get("done"))
    }

    pub(crate) fn geciken_todo(&self, t: &Value) -> bool {
        Self::acik_mi(t) && dogru(t.get("dueDate")) && self.fark(t.get("dueDate")) > 0.0
    }

    pub(crate) fn bugunku_todo(&self, t: &Value) -> bool {
        Self::acik_mi(t) && alan_esit(t, "dueDate", &self.ortam.bugun)
    }

    fn danisman_todolari(&mut self) {
        let mut bugun: Vec<&Value> = self
            .todolar
            .iter()
            .filter(|t| self.bugunku_todo(t))
            .collect();
        bugun.sort_by_key(|a| metin_alan(a, "createdAt"));
        let mut gec: Vec<&Value> = self
            .todolar
            .iter()
            .filter(|t| self.geciken_todo(t))
            .collect();
        gec.sort_by_key(|a| metin_alan(a, "dueDate"));
        gec.extend(bugun);
        let sayi = format!("{} adet", gec.len());
        let html = if gec.is_empty() {
            r#"<div class="todo-empty">Bugün için yapılacak yok. Aşağıdaki butondan ekle.</div>"#
                .into()
        } else {
            gec.iter().map(|t| self.todo_karti(t)).collect()
        };
        self.metin("advisor-todo-count", &sayi);
        self.html("advisor-todo-list", html);
    }

    fn filtrelenmis_todolar(&self) -> Vec<&Value> {
        let f = self.todo_filtre.as_str();
        let mut liste: Vec<&Value> = self
            .todolar
            .iter()
            .filter(|t| match f {
                "pending" => Self::acik_mi(t),
                "today" => self.bugunku_todo(t),
                "overdue" => self.geciken_todo(t),
                "upcoming" => {
                    Self::acik_mi(t) && dogru(t.get("dueDate")) && self.fark(t.get("dueDate")) < 0.0
                }
                "done" => !Self::acik_mi(t),
                _ => true,
            })
            .collect();
        liste.sort_by(|a, b| {
            let (da, db) = (!Self::acik_mi(a), !Self::acik_mi(b));
            da.cmp(&db)
                .then_with(|| metin_alan(a, "dueDate").cmp(&metin_alan(b, "dueDate")))
                .then_with(|| metin_alan(a, "createdAt").cmp(&metin_alan(b, "createdAt")))
        });
        liste
    }

    fn todo_gorunumu(&mut self) {
        let filtre: String = TODO_FILTRELER
            .iter()
            .map(|(id, l)| {
                format!(
                    r#"<button class="chip {}" data-o="todo_filtre" data-filtre="{id}">{l}</button>"#,
                    if self.todo_filtre == *id { "active" } else { "" }
                )
            })
            .collect();
        let acik = self.todolar.iter().filter(|t| Self::acik_mi(t)).count();
        let bitti = self.todolar.len() - acik;
        let liste = self.filtrelenmis_todolar();
        let html = if liste.is_empty() {
            r#"<div class="card"><div class="hint">Bu filtreye uyan to-do yok.</div></div>"#.into()
        } else {
            liste
                .iter()
                .map(|t| {
                    format!(
                        r#"<div class="card todo-card-wrap">{}</div>"#,
                        self.todo_karti(t)
                    )
                })
                .collect()
        };
        self.html("todo-filters", filtre);
        self.metin("todos-pill", &format!("{acik} açık • {bitti} tamamlandı"));
        self.html("todo-list", html);
    }

    // ─── Ana cizim ───

    /// `render()`: sekmeler, KPI, randevu/gorev listeleri, filtreler, lead listesi.
    pub(crate) fn ciz(&mut self) {
        let m = self.mod_.clone();
        for (sekme, mod_) in [
            ("advisor-tab", "advisor"),
            ("todos-tab", "todos"),
            ("settings-tab", "settings"),
        ] {
            self.sinif(sekme, "active", m == mod_);
            self.sinif(mod_, "active", m == mod_);
        }
        let b = &self.ortam.bugun;
        let me = gorunum::metrics(Some(&Value::Array(self.musteriler.clone())), b);
        let temas: f64 = self
            .musteriler
            .iter()
            .filter(|c| dogru(c.get("advisor")))
            .map(|c| self.bugun_temas(c))
            .sum();
        let kpi = format!(
            concat!(
                r#"<div class="kpi"><b>{}</b><span>Açık Lead</span></div>"#,
                r#"<div class="kpi danger"><b>{}</b><span>Geciken</span></div>"#,
                r#"<div class="kpi warn"><b>{}</b><span>Bugünkü App.</span></div>"#,
                r#"<div class="kpi ok"><b>{}</b><span>Bugünkü Outreach</span></div>"#
            ),
            h(me.get("open")),
            h(me.get("overdue")),
            h(me.get("appointmentToday")),
            sayi(temas)
        );
        self.html("advisor-kpis", kpi);
        let randevular: Vec<&Value> = self
            .musteriler
            .iter()
            .filter(|c| {
                self.bugun_randevu(c) && (self.ca == "all" || alan_esit(c, "advisor", &self.ca))
            })
            .collect();
        let (n, liste) = (randevular.len(), self.randevu_listesi(&randevular));
        self.metin("advisor-appt-count", &format!("{n} adet"));
        self.html("advisor-appt-list", liste);
        self.danisman_todolari();
        if m == "todos" {
            self.todo_gorunumu();
        }
        let filtre: String = HIZLI_FILTRELER
            .iter()
            .map(|(id, l)| {
                format!(
                    r#"<button class="chip {}" data-o="filtre" data-filtre="{id}">{l}</button>"#,
                    if self.filtre == *id { "active" } else { "" }
                )
            })
            .collect();
        self.html("quick-filters", filtre);
        let secili = |a: &str, v: &Value| {
            if v.as_str() == Some(a) {
                " selected"
            } else {
                ""
            }
        };
        let ca: String = self
            .tekil_alan("advisor")
            .iter()
            .filter(|v| v.as_str() != Some("Ece"))
            .map(|v| format!("<option{}>{}</option>", secili(&self.ca, v), h(Some(v))))
            .collect();
        let et: String = self
            .tum_etiketler()
            .iter()
            .map(|v| format!("<option{}>{}</option>", secili(&self.etiket, v), h(Some(v))))
            .collect();
        self.html(
            "ca-filter",
            format!(r#"<option value="all">Tüm CA</option>{ca}"#),
        );
        self.html(
            "tag-filter",
            format!(r#"<option value="all">Tüm Etiket</option>{et}"#),
        );
        let liste = self.filtrelenmis();
        let sayi_ = format!("{} lead", liste.len());
        let html = if liste.is_empty() {
            r#"<div class="card"><div class="hint">Bu filtrede lead yok.</div></div>"#.into()
        } else {
            liste.iter().map(|c| self.kart(c)).collect()
        };
        self.metin("list-count", &sayi_);
        self.html("customer-list", html);
    }

    /// AI sohbet kutusu.
    pub(crate) fn ai_ciz(&mut self) {
        let mut o = String::new();
        if self.ai.mesajlar.is_empty() && !self.ai.dusunuyor {
            o.push_str(AI_BOS);
        }
        for (rol, metin) in &self.ai.mesajlar {
            let sinif = match rol.as_str() {
                "user" => "user",
                "error" => "error",
                _ => "bot",
            };
            o.push_str(&format!(
                r#"<div class="ai-msg {sinif}">{}</div>"#,
                esc(metin)
            ));
        }
        if self.ai.dusunuyor {
            o.push_str(r#"<div class="ai-msg bot thinking"><span class="ai-typing"><span></span><span></span><span></span></span></div>"#);
        }
        self.html("ai-msgs", o);
        self.e(json!({"t": "kaydir", "id": "ai-msgs"}));
    }

    // ─── CA Excel raporu ───

    fn rapor_musterileri(&self) -> Vec<&Value> {
        let ca = (self.ca != "all").then_some(self.ca.as_str());
        let mut l: Vec<&Value> = self
            .musteriler
            .iter()
            .filter(|c| ca.is_none_or(|a| alan_esit(c, "advisor", a)))
            .collect();
        l.sort_by(|a, b| {
            let (x, y) = (!self.bugun_randevu(a), !self.bugun_randevu(b));
            x.cmp(&y)
                .then_with(|| tr_karsilastir(&veya(a.get("name"), ""), &veya(b.get("name"), "")))
        });
        l
    }

    fn rapor_satirlari(&self) -> Vec<Vec<(&'static str, String)>> {
        let fmt = |v: Option<&Value>| gorunum::fmt(v);
        let bugun = fmt(Some(&json!(self.ortam.bugun)));
        self.rapor_musterileri()
            .into_iter()
            .map(|c| {
                vec![
                    ("Rapor Tarihi", bugun.clone()),
                    ("Client Advisor", veya(c.get("advisor"), "")),
                    ("Müşteri Adı", veya(c.get("name"), "")),
                    ("Telefon", veya(c.get("phone"), "")),
                    ("Ürün / SKU", veya(c.get("sku"), "")),
                    ("Durum", durum_metni(c.get("status"))),
                    ("Kayıt Tarihi", fmt(c.get("visitDate"))),
                    ("Takip Tarihi", fmt(c.get("reminder"))),
                    ("Appointment Tarihi", fmt(Some(&self.randevu_v(c)))),
                    (
                        "Bugünkü Appointment",
                        if self.bugun_randevu(c) {
                            "Evet"
                        } else {
                            "Hayır"
                        }
                        .into(),
                    ),
                    ("Bugünkü Outreach", sayi(self.bugun_temas(c))),
                    (
                        "Toplam Outreach",
                        sayi(number(Some(&veya_v(c.get("outreachTotal"), json!(0))))),
                    ),
                    (
                        "Son Outreach Tarihi",
                        if dogru(c.get("outreachTotal")) {
                            fmt(c.get("outreachDate"))
                        } else {
                            "-".into()
                        },
                    ),
                    (
                        "Satış Yapıldı mı",
                        if alan_esit(c, "status", "won") {
                            "Evet"
                        } else {
                            "Hayır"
                        }
                        .into(),
                    ),
                    ("Müşteri Notu / Detay", veya(c.get("note"), "")),
                    ("Geçmiş Kayıtları", birlestir(c.get("history"), " | ")),
                    ("Etiketler", birlestir(c.get("tags"), ", ")),
                    (
                        "Önerilen Aksiyon",
                        gorunum::next_action(Some(c), &self.ortam.bugun),
                    ),
                    ("Müşteri ID", veya(c.get("id"), "")),
                ]
            })
            .collect()
    }

    fn rapor_ozeti(&self) -> Vec<Vec<(&'static str, String)>> {
        let satir = self.rapor_musterileri();
        let ad = |c: &Value| veya(c.get("advisor"), "CA yok");
        let mut adlar: Vec<String> = Vec::new();
        for c in &satir {
            let a = ad(c);
            if !adlar.contains(&a) {
                adlar.push(a);
            }
        }
        let bugun = gorunum::fmt(Some(&json!(self.ortam.bugun)));
        adlar
            .into_iter()
            .map(|n| {
                let ic: Vec<&&Value> = satir.iter().filter(|c| ad(c) == n).collect();
                vec![
                    ("Rapor Tarihi", bugun.clone()),
                    ("Client Advisor", n.clone()),
                    ("Toplam Lead", ic.len().to_string()),
                    (
                        "Bugünkü Appointment",
                        ic.iter()
                            .filter(|c| self.bugun_randevu(c))
                            .count()
                            .to_string(),
                    ),
                    (
                        "Bugünkü Outreach",
                        sayi(ic.iter().map(|c| self.bugun_temas(c)).sum()),
                    ),
                    (
                        "Satış",
                        ic.iter()
                            .filter(|c| alan_esit(c, "status", "won"))
                            .count()
                            .to_string(),
                    ),
                    (
                        "Geciken Takip",
                        ic.iter()
                            .filter(|c| self.kova(c) == "overdue")
                            .count()
                            .to_string(),
                    ),
                ]
            })
            .collect()
    }

    /// `caExcelHtml()`.
    pub(crate) fn rapor_html(&self) -> String {
        format!(
            concat!(
                r#"<html><head><meta charset="UTF-8"><style>td,th{{mso-number-format:"\@";white-space:pre-wrap;vertical-align:top</style></head>"#,
                "<body><h3>Müşteri Detaylı CA Günlük Raporu</h3>{}<br><h3>CA Günlük Özet</h3>{}</body></html>"
            ),
            tablo(&self.rapor_satirlari()),
            tablo(&self.rapor_ozeti())
        )
    }

    /// Rapor dosya adi: `ca-gunluk-rapor-<ca>-<gun>.xls`.
    pub(crate) fn rapor_dosya_adi(&self) -> String {
        let ca = if self.ca != "all" {
            self.ca.as_str()
        } else {
            "tum-ca"
        };
        let mut ad = String::new();
        let mut aradaydi = false;
        for c in gorunum::tr_kucuk(ca).chars() {
            if c.is_ascii_alphanumeric() || "ğüşöçıİĞÜŞÖÇ".contains(c) {
                ad.push(c);
                aradaydi = false;
            } else if !aradaydi {
                ad.push('-');
                aradaydi = true;
            }
        }
        format!("ca-gunluk-rapor-{ad}-{}.xls", self.ortam.bugun)
    }
}

/// `x || yedek` (deger olarak).
pub fn veya_v(v: Option<&Value>, yedek: Value) -> Value {
    match v {
        Some(x) if dogru(Some(x)) => x.clone(),
        _ => yedek,
    }
}

fn metin_alan(v: &Value, k: &str) -> String {
    veya(v.get(k), "")
}

/// Rapor tablosu (eski `tableHtml` kacisi: `& < > "`).
fn tablo(satirlar: &[Vec<(&'static str, String)>]) -> String {
    let k = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let sutun: Vec<&str> = satirlar
        .first()
        .map_or(vec!["Bilgi"], |s| s.iter().map(|(a, _)| *a).collect());
    let bas: String = sutun.iter().map(|c| format!("<th>{}</th>", k(c))).collect();
    let govde: String = if satirlar.is_empty() {
        "<tr><td>Kayıt yok</td></tr>".into()
    } else {
        satirlar
            .iter()
            .map(|s| {
                let td: String = s
                    .iter()
                    .map(|(_, v)| format!("<td>{}</td>", k(v)))
                    .collect();
                format!("<tr>{td}</tr>")
            })
            .collect()
    };
    format!(r#"<table border="1"><thead><tr>{bas}</tr></thead><tbody>{govde}</tbody></table>"#)
}

/**
 * Tarayici duman testi (Playwright + Chromium): index.html gercek tarayicida acilir ve
 * kullanici senaryosu oynatilir (lead ekle/duzenle/sil, filtreler, arama, to-do, CA adi,
 * AI sohbeti, Drive test + senkron, CA Excel raporu).
 *
 * Her adimda gorunen metinler, localStorage, acilan URL'ler ve ag istek govdeleri kaydedilir.
 *
 * Kullanim:
 *   node tests/duman.js                      # index.html: senaryo + kontroller
 *   ESKI=eski.html node tests/duman.js       # ayrica eski surumle adim adim karsilastir
 *
 * Gereksinim: playwright (npm i playwright; npx playwright install chromium)
 */
"use strict";
const fs = require("fs");
const os = require("os");
const path = require("path");
const { chromium } = require("playwright");

const KOK = path.resolve(__dirname, "..");
const SAAT = new Date("2026-03-09T10:00:00");

let gecen = 0;
let kalan = 0;
function kontrol(ad, kosul, ayrinti) {
  if (kosul) gecen++;
  else {
    kalan++;
    console.log("FAIL | " + ad + (ayrinti ? " | " + ayrinti : ""));
  }
}

const TOHUM_MUSTERI = [
  { id: "1001", name: "Ayşe Yılmaz", phone: "0532 111 22 33", sku: "Knot ring", advisor: "Safa", status: "new",
    visitDate: "2026-03-01", reminder: "2026-03-05", note: "hediye bakıyor", priority: "vip", tags: ["hediye"],
    history: ["Lead oluşturuldu"], outreachTotal: 2, outreachToday: 1, outreachDate: "2026-03-09" },
  { id: "1002", name: "Ömer Çelik", phone: "05441234567", sku: "", advisor: "Ece", status: "appointment",
    visitDate: "2026-03-02", reminder: "2026-03-09", appointmentDate: "2026-03-09", note: "", history: [] },
  { id: "1003", name: "İlker Işık", phone: "+90 555 000 11 22", advisor: "Mert", status: "contacted",
    visitDate: "2026-03-03", reminder: "2026-03-12", note: "alyans", tags: ["alyans"], outreachTotal: 1,
    outreachToday: 3, outreachDate: "2026-03-08" },
  { id: "1004", name: "zeynep su", phone: "0533", advisor: "Safa", status: "won", visitDate: "2026-02-20",
    reminder: "2026-02-25", note: "", history: ["Satış"] },
  { id: "1005", name: "Can", phone: "0535 999", advisor: "Mert", status: "followup", visitDate: "2026-03-04",
    reminder: "2026-03-09", note: "fiyat bekliyor", priority: "normal" },
];
const TOHUM_TODO = [
  { id: "t1", customerId: "1001", customerName: "Ayşe Yılmaz", advisor: "Safa", text: "Foto at",
    dueDate: "2026-03-09", done: false, createdAt: "2026-03-08" },
  { id: "t2", customerId: "1003", customerName: "İlker Işık", advisor: "Mert", text: "Fiyat teyit",
    dueDate: "2026-03-07", done: false, createdAt: "2026-03-06" },
  { id: "t3", customerId: "1005", customerName: "Can", advisor: "Mert", text: "Ara", dueDate: "2026-03-15",
    done: false, createdAt: "2026-03-01" },
  { id: "t4", customerId: "1002", customerName: "Ömer Çelik", advisor: "Ece", text: "Tamam", dueDate: "2026-03-01",
    done: true, createdAt: "2026-03-01" },
];

/* Sahte Apps Script sunucusu (tek kayit) */
function sahteDrive() {
  const s = { kayit: JSON.stringify({ customers: TOHUM_MUSTERI.slice(0, 3), todos: [] }), istekler: [] };
  s.isle = async (route) => {
    const r = route.request();
    const cors = { "Access-Control-Allow-Origin": "*", "Content-Type": "application/json" };
    if (r.method() === "OPTIONS") return route.fulfill({ status: 204, headers: { ...cors, "Access-Control-Allow-Headers": "*" } });
    if (r.method() === "GET") {
      s.istekler.push({ yontem: "GET", url: r.url() });
      return route.fulfill({ status: 200, headers: cors, body: JSON.stringify({ error: "method_not_allowed" }) });
    }
    const g = JSON.parse(r.postData() || "{}");
    s.istekler.push({ yontem: "POST", govde: g });
    if (g.token !== "gizli-kelime-1234567890") return route.fulfill({ status: 200, headers: cors, body: '{"error":"unauthorized"}' });
    let y = { error: "bad_action" };
    if (g.action === "ping") y = { ok: true, rev: "3", hasData: !!s.kayit };
    if (g.action === "get") y = { ok: true, data: s.kayit };
    if (g.action === "put") { s.kayit = g.data; y = { ok: true }; }
    return route.fulfill({ status: 200, headers: cors, body: JSON.stringify(y) });
  };
  return s;
}

async function senaryo(dosya) {
  const tarayici = await chromium.launch();
  const ctx = await tarayici.newContext({ acceptDownloads: true, locale: "tr-TR", timezoneId: "Europe/Istanbul" });
  const sayfa = await ctx.newPage();
  await sayfa.clock.setFixedTime(SAAT);
  const kayit = [];
  const hatalar = [];
  sayfa.on("pageerror", (e) => hatalar.push(String(e)));
  sayfa.on("dialog", (d) => d.accept(d.type() === "prompt" ? "Mert Yeni" : undefined));
  await sayfa.addInitScript(({ m, t }) => {
    Math.random = () => 0.5;
    window.__acilan = [];
    window.open = (u, h) => { window.__acilan.push([String(u), h]); return null; };
    if (!localStorage.getItem("__tohum")) {
      localStorage.setItem("__tohum", "1");
      localStorage.setItem("tiffany-clean-ui-v1", JSON.stringify(m)); // eski anahtar -> tasima
      localStorage.setItem("tiffany-clean-ui-v2-todos", JSON.stringify(t));
    }
  }, { m: TOHUM_MUSTERI, t: TOHUM_TODO });
  const drive = sahteDrive();
  await sayfa.route("https://script.google.example/**", drive.isle);
  const aiGovde = [];
  await sayfa.route("https://api.deepseek.com/**", async (route) => {
    const r = route.request();
    const cors = { "Access-Control-Allow-Origin": "*", "Access-Control-Allow-Headers": "*", "Content-Type": "application/json" };
    if (r.method() === "OPTIONS") return route.fulfill({ status: 204, headers: cors });
    aiGovde.push(JSON.parse(r.postData()));
    return route.fulfill({ status: 200, headers: cors,
      body: JSON.stringify({ choices: [{ message: { content: "<think>gizli</think> Önce Ayşe'yi ara." } }] }) });
  });

  async function an(adim) {
    await sayfa.waitForTimeout(60);
    const v = await sayfa.evaluate(() => {
      const t = (id) => { const e = document.getElementById(id); return e ? e.innerText.replace(/\s+/g, " ").trim() : null; };
      const depo = {};
      for (let i = 0; i < localStorage.length; i++) {
        const k = localStorage.key(i);
        if (k !== "__tohum" && k !== "tiffany_drive_snapshot") depo[k] = localStorage.getItem(k);
      }
      const acik = [...document.querySelectorAll(".modal.open,.ai-modal.open,.drive-modal.open")].map((e) => e.id);
      return {
        metin: ["advisor-kpis", "advisor-appt-count", "advisor-appt-list", "advisor-todo-count", "advisor-todo-list",
          "quick-filters", "ca-filter", "tag-filter", "list-count", "customer-list", "todos-pill", "todo-filters",
          "todo-list", "toast", "sync-text", "ai-msgs", "modal-title", "todo-modal-title"].map((id) => [id, t(id)]),
        aktif: [...document.querySelectorAll(".switch button.active,section.active")].map((e) => e.id),
        acik, depo, acilan: window.__acilan.slice(),
        bildirim: (() => { const e = document.getElementById("drive-notice"); return e && e.classList.contains("open") ? e.innerText.replace(/\s+/g, " ").trim() : null; })(),
      };
    });
    kayit.push({ adim, ...v });
    return v;
  }
  const tikla = (s) => sayfa.locator(s).first().click();
  const kart = (ad) => sayfa.locator("#customer-list .card", { hasText: ad }).first();

  await sayfa.goto("file://" + path.resolve(dosya));
  await sayfa.waitForFunction(() => document.getElementById("list-count").textContent.length > 0);
  await an("acilis");
  for (const f of ["today", "overdue", "new", "contacted", "appointment", "vip", "won", "all", "open"]) {
    await tikla(`#quick-filters button:has-text("${{ today: "Bugün", overdue: "Geciken", new: "Yeni", contacted: "İletişim", appointment: "Appointment", vip: "VIP", won: "Satış", all: "Tümü", open: "Açık" }[f]}")`);
    await an("filtre " + f);
  }
  await sayfa.fill("#search", "ışık");
  await an("arama");
  await sayfa.fill("#search", "");
  await sayfa.selectOption("#ca-filter", "Mert");
  await an("ca filtre");
  await sayfa.selectOption("#ca-filter", "all");
  await sayfa.selectOption("#tag-filter", "hediye");
  await an("etiket filtre");
  await sayfa.selectOption("#tag-filter", "all");

  // Lead ekle
  await tikla("#quick-add");
  await an("lead formu");
  await sayfa.fill('#lead-form [name="name"]', "Deniz Ak");
  await sayfa.fill('#lead-form [name="phone"]', " 0500 000 00 00 ");
  await sayfa.fill('#lead-form [name="sku"]', "Ring");
  await sayfa.fill('#lead-form [name="note"]', "VIP hediye");
  await sayfa.selectOption('#lead-form [name="reminderPreset"]', "3");
  await tikla('#lead-form button[type="submit"]');
  await an("lead eklendi");
  await tikla("#float-add");
  await tikla('#lead-form button[type="submit"]');
  await an("bos form");
  await tikla("#cancel-form");

  // Kart eylemleri
  await kart("Deniz Ak").locator("button", { hasText: "WhatsApp" }).click();
  await an("whatsapp");
  await kart("Can").locator("button", { hasText: "Ara" }).click();
  await an("ara");
  await kart("Can").locator("button", { hasText: "+3g" }).click();
  await an("ertele");
  await kart("Deniz Ak").locator("button", { hasText: "Düzenle" }).click();
  await an("duzenle formu");
  await sayfa.selectOption('#lead-form [name="status"]', "appointment");
  await an("durum appointment");
  await tikla('#lead-form button[type="submit"]');
  await an("duzenlendi");
  await tikla('#quick-filters button:has-text("Tümü")');
  await kart("zeynep").locator("button", { hasText: "App." }).click();
  await an("randevu formu");
  await tikla("#close-modal");
  await kart("zeynep").locator("button", { hasText: "Sil" }).click();
  await an("silindi");

  // To-do
  await tikla("#todos-tab");
  await an("todo sekmesi");
  for (const l of ["Bugün", "Geciken", "Yaklaşan", "Tamamlanan", "Tümü", "Açık"]) {
    await tikla(`#todo-filters button:has-text("${l}")`);
    await an("todo filtre " + l);
  }
  await tikla("#open-todo-form-2");
  await an("todo formu");
  await tikla('#todo-form button[type="submit"]');
  await sayfa.selectOption('#todo-form [name="customerId"]', "1003");
  await sayfa.fill('#todo-form [name="text"]', "Yeni not");
  await tikla('#todo-form button[type="submit"]');
  await an("todo eklendi");
  await tikla('#todo-list [data-todo-toggle="t1"], #todo-list [data-o="todo_isaret"][data-id="t1"]');
  await an("todo isaret");
  await tikla('#todo-list [data-todo-edit="t3"], #todo-list [data-o="todo_ac"][data-id="t3"]');
  await an("todo duzenle formu");
  await sayfa.fill('#todo-form [name="text"]', "Ara ve teyit al");
  await tikla('#todo-form button[type="submit"]');
  await an("todo duzenlendi");
  await tikla('#todo-list [data-todo-del="t2"], #todo-list [data-o="todo_sil"][data-id="t2"]');
  await an("todo silindi");
  await tikla("#advisor-tab");

  // CA adi
  await sayfa.selectOption("#ca-filter", "Mert");
  await tikla("#rename-ca");
  await an("ca adi");
  await sayfa.selectOption("#ca-filter", "all");

  // Excel raporu
  const [indirme] = await Promise.all([sayfa.waitForEvent("download"), tikla("#ca-excel-report")]);
  const rapor = fs.readFileSync(await indirme.path(), "utf8");
  await an("excel");
  kayit[kayit.length - 1].rapor = { ad: indirme.suggestedFilename(), icerik: rapor };

  // AI
  await tikla("#ai-fab");
  await sayfa.fill("#ai-input", "Kimi arayayım?");
  await tikla("#ai-send");
  await an("ai anahtarsiz");
  await tikla("#close-ai");
  await tikla("#settings-tab");
  await tikla("#open-aikey");
  await sayfa.fill("#aikey-input", "sk-test");
  await tikla("#aikey-save");
  await tikla("#ai-fab");
  await sayfa.fill("#ai-input", "Bugün kimi aramalıyım?");
  await sayfa.press("#ai-input", "Enter");
  await sayfa.waitForFunction(() => document.querySelectorAll("#ai-msgs .ai-msg.bot:not(.thinking)").length > 0);
  await an("ai yanit");
  await tikla("#close-ai");

  // Drive
  await tikla("#open-drive");
  await sayfa.fill("#drive-url", "https://script.google.example/exec");
  await sayfa.fill("#drive-token", "gizli-kelime-1234567890");
  await tikla("#drive-test");
  await sayfa.waitForFunction(() => /Drive testi/.test(document.getElementById("drive-notice")?.innerText || ""));
  await an("drive test");
  await sayfa.locator("#drive-notice button", { hasText: "Kaydet" }).click();
  await sayfa.waitForTimeout(2500);
  await an("drive kurulum");
  // Uzak veri yereli ezecek kadar buyuk: sunucuya yeni bir kayit koy, periyodik cekmeyi bekle
  drive.kayit = JSON.stringify({ customers: TOHUM_MUSTERI.concat([{ id: "2001", name: "Uzak Kişi", phone: "0500" }]), todos: [] });
  await sayfa.waitForTimeout(31000);
  await an("drive cekme");
  await tikla("#open-drive");
  await tikla("#drive-restore");
  await an("geri don");

  await tarayici.close();
  const temizIstek = drive.istekler.map((r) => r.govde && r.govde.data ? { ...r, govde: { ...r.govde, data: JSON.parse(r.govde.data) } } : r);
  return { kayit, hatalar, drive: temizIstek, ai: aiGovde };
}

function esitMi(a, b) {
  return JSON.stringify(a) === JSON.stringify(b);
}

function ilkFark(a, b, yol) {
  if (esitMi(a, b)) return null;
  if (a && b && typeof a === "object" && typeof b === "object") {
    for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) {
      const f = ilkFark(a[k], b[k], yol + "." + k);
      if (f) return f;
    }
  }
  return yol + "\n   yeni: " + JSON.stringify(a)?.slice(0, 400) + "\n   eski: " + JSON.stringify(b)?.slice(0, 400);
}

(async () => {
  const yeni = await senaryo(path.join(KOK, "index.html"));
  kontrol("sayfa hatasi yok", yeni.hatalar.length === 0, yeni.hatalar.join(" ; "));
  const adim = (ad) => yeni.kayit.find((k) => k.adim === ad);
  const m = (ad, id) => adim(ad).metin.find((x) => x[0] === id)[1];
  kontrol("acilis: lead listesi dolu", /lead$/.test(m("acilis", "list-count")) && m("acilis", "list-count") !== "0 lead");
  kontrol("v1 verisi tasindi", !("tiffany-clean-ui-v1" in adim("acilis").depo) && "tiffany-clean-ui-v2" in adim("acilis").depo);
  kontrol("Ece -> Safa", !/Ece/.test(m("acilis", "ca-filter")));
  kontrol("lead eklendi", /Deniz Ak/.test(m("lead eklendi", "customer-list")));
  kontrol("whatsapp acildi", adim("whatsapp").acilan.some((a) => a[0] === "https://wa.me/905000000000" && a[1] === "_blank"));
  kontrol("tel acildi", adim("ara").acilan.some((a) => a[0].startsWith("tel:0535")));
  kontrol("todo eklendi", /Yeni not/.test(m("todo eklendi", "todo-list")));
  kontrol("ca adi degisti", /Mert Yeni/.test(m("ca adi", "ca-filter")));
  kontrol("excel dosya adi", adim("excel").rapor.ad === "ca-gunluk-rapor-tum-ca-2026-03-09.xls", adim("excel").rapor.ad);
  kontrol("excel icerik", /Deniz Ak/.test(adim("excel").rapor.icerik));
  kontrol("ai anahtarsiz hata", /API key ayarlı değil/.test(m("ai anahtarsiz", "ai-msgs")));
  kontrol("ai yanit", /Önce Ayşe'yi ara\./.test(m("ai yanit", "ai-msgs")) && !/gizli/.test(m("ai yanit", "ai-msgs")));
  kontrol("ai istegi", yeni.ai.length === 1 && yeni.ai[0].model === "deepseek-flash" && yeni.ai[0].thinking?.type === "disabled");
  kontrol("drive test bildirimi", /Güvenli protokol çalışıyor/.test(adim("drive test").bildirim || "") && /token yolu kapalı/.test(adim("drive test").bildirim || ""));
  kontrol("token govdede", yeni.drive.filter((r) => r.yontem === "POST").every((r) => r.govde.token === "gizli-kelime-1234567890"));
  kontrol("drive put yapildi", yeni.drive.some((r) => r.govde && r.govde.action === "put"));
  kontrol("drive cekme uygulandi", /Uzak Kişi/.test(m("drive cekme", "customer-list") || "") || /Uzak Kişi/.test(adim("drive cekme").depo["tiffany-clean-ui-v2"]));
  kontrol("geri donus", !/Uzak Kişi/.test(adim("geri don").depo["tiffany-clean-ui-v2"]));

  if (process.env.ESKI) {
    const eski = await senaryo(path.resolve(process.env.ESKI));
    kontrol("eski: sayfa hatasi yok", eski.hatalar.length === 0, eski.hatalar.join(" ; "));
    kontrol("adim sayisi", yeni.kayit.length === eski.kayit.length);
    for (let i = 0; i < Math.min(yeni.kayit.length, eski.kayit.length); i++) {
      const f = ilkFark(yeni.kayit[i], eski.kayit[i], yeni.kayit[i].adim);
      kontrol("esdeger adim: " + yeni.kayit[i].adim, !f, f);
    }
    kontrol("esdeger AI istek govdesi", esitMi(yeni.ai, eski.ai), ilkFark(yeni.ai, eski.ai, "ai"));
    kontrol("esdeger Drive istekleri", esitMi(yeni.drive, eski.drive), ilkFark(yeni.drive, eski.drive, "drive"));
  }
  console.log((kalan ? "FAIL" : "OK") + " | duman: " + gecen + " gecti, " + kalan + " kaldi");
  process.exit(kalan ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(1); });

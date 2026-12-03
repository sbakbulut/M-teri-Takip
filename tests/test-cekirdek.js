/**
 * Rust/WASM cekirdegi esdegerlik testi (bagimliliksiz: node + vm).
 *
 * - index.html icindeki gomulu WASM + PK yukleyicisi bir vm baglaminda calisir.
 * - tests/eski-cekirdek.js (v2.4 JS cekirdegi) ayri bir vm baglaminda calisir.
 * - Ayni rastgele girdilerle iki taraf karsilastirilir.
 *
 * Kullanim: node tests/test-cekirdek.js   (farkli saat dilimi: TZ=America/New_York node ...)
 */
"use strict";
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const KOK = path.resolve(__dirname, "..");
const html = fs.readFileSync(path.join(KOK, "index.html"), "utf8");
const BUGUN = "2026-03-09";

let gecen = 0;
let kalan = 0;
function kontrol(ad, kosul, ayrinti) {
  if (kosul) gecen++;
  else {
    kalan++;
    console.log("FAIL | " + ad + (ayrinti ? " | " + ayrinti : ""));
  }
}

/* ---- yeni (WASM) baglam ---- */
function yeniBaglam() {
  const m = html.match(/<script>\n(\/\* =+\n   CEKIRDEK[\s\S]*?)<\/script>/);
  if (!m) throw new Error("cekirdek yukleyicisi index.html icinde yok");
  const ctx = vm.createContext({ TextEncoder, TextDecoder, WebAssembly, atob, BigInt, Uint8Array, JSON, Number, String, Error });
  vm.runInContext(m[1] + "\nthis.PK=PK;", ctx);
  return ctx;
}

/* ---- eski (JS) baglam ---- */
function eskiBaglam() {
  const ctx = vm.createContext({ BUGUN, STATE: { customers: [], todos: [] }, DRIVE_KEY_PREFIX: "test", console });
  vm.runInContext(fs.readFileSync(path.join(__dirname, "eski-cekirdek.js"), "utf8"), ctx);
  return ctx;
}

/* ---- karsilastirma ---- */
function esit(a, b) {
  if (typeof a === "number" && typeof b === "number") {
    if (Number.isNaN(a) && Number.isNaN(b)) return true;
    return a === b || Math.abs(a - b) <= 1e-12 * Math.max(1, Math.abs(a));
  }
  if (a === null || b === null || typeof a !== "object" || typeof b !== "object") return a === b;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const ka = Object.keys(a), kb = Object.keys(b);
  if (ka.length !== kb.length) return false;
  if (Array.isArray(a)) return a.every((x, i) => esit(x, b[i]));
  /* nesne anahtar sirasi da ayni olmali (JSON.stringify ciktisi Drive'a gider) */
  return ka.every((k, i) => k === kb[i] && esit(a[k], b[k]));
}

/* ---- deterministik rastgele girdi ---- */
let tohum = 12345;
function r() {
  tohum = (tohum * 1103515245 + 12345) % 2147483648;
  return tohum / 2147483648;
}
const sec = (l) => l[Math.floor(r() * l.length)];
const TARIHLER = ["", BUGUN, "2026-03-08", "2026-03-10", "2026-02-28", "2026-02-30", "2026-13-01", "2026-00-10",
  "2026-04-00", "2024-02-29", "2025-12-31", "2026-03-09T10:00", "09.03.2026", "abc", undefined, null, 0, "1999-01-01"];
const METIN = ["", " Ayşe Işık ", "İSTANBUL", "VIP müşteri", "hediye için alyans", "Ring / yüzük", "<b>x</b>",
  "a".repeat(130), "😀 emoji", "Ece", " Safa ", "gift wedding", undefined, null, 42, true];
const DURUM = ["new", "contacted", "appointment", "followup", "won", "kotu", "", undefined, 3];
function deger() {
  return sec([sec(METIN), sec(TARIHLER), r() * 200 - 50, "12", "1e3", "-5", "abc", NaN, Infinity, null, undefined, true, [], {}]);
}
function musteri() {
  const c = {};
  const alanlar = {
    id: () => sec(["c1", "a<b>c", "x".repeat(50), 7, "", undefined]),
    name: () => sec(METIN), phone: () => sec(["+90 (532) 111-22-33", "0532 111 2233", "abc", "", 5321112233, undefined]),
    status: () => sec(DURUM), priority: () => sec(["vip", "normal", "VIP", undefined]),
    appointmentDate: () => sec(TARIHLER), reminder: () => sec(TARIHLER), visitDate: () => sec(TARIHLER),
    note: () => sec(METIN), sku: () => sec(METIN), advisor: () => sec(METIN),
    outreachTotal: deger, outreachToday: deger, outreachDate: () => sec(TARIHLER),
    tags: () => sec([["vip", "", 5, null, "x".repeat(40)], [], "vip", undefined, Array.from({ length: 25 }, (_, i) => "t" + i)]),
    history: () => sec([["a", "", "b".repeat(200)], Array.from({ length: 60 }, (_, i) => "h" + i), undefined, "x"]),
    ekstra: () => sec([1, "x", { a: 1 }, undefined]),
  };
  for (const k of Object.keys(alanlar)) if (r() < 0.8) c[k] = alanlar[k]();
  return c;
}
function gorev() {
  const t = {};
  const alanlar = {
    id: () => sec(["t1", 5, "", undefined]), text: () => sec(METIN), done: () => sec([true, false, 1, "", undefined]),
    customerId: () => sec(["c1", 9, undefined]), customerName: () => sec(METIN), advisor: () => sec(METIN),
    dueDate: () => sec(TARIHLER), createdAt: () => sec(TARIHLER),
  };
  for (const k of Object.keys(alanlar)) if (r() < 0.8) t[k] = alanlar[k]();
  return t;
}
function uzak() {
  return sec([
    () => ({ customers: Array.from({ length: Math.floor(r() * 6) }, musteri), todos: Array.from({ length: Math.floor(r() * 4) }, gorev) }),
    () => ({ customers: sec([[], "x", null]), todos: sec([[gorev()], undefined]) }),
    () => sec([null, undefined, "metin", [], [musteri()], 5]),
    () => ({ expenses: [], customers: [musteri()] }),
  ])();
}

/* undefined dizi elemanlari JSON'da null olur; iki tarafa ayni girdiyi vermek icin klonla */
const klon = (v) => (v === undefined ? undefined : JSON.parse(JSON.stringify(v)));

async function main() {
  const yeni = yeniBaglam();
  await vm.runInContext("PK.hazir", yeni);
  const PK = yeni.PK;
  const eski = eskiBaglam();

  /* ad, eski cagri, yeni cagri, girdi ureteci */
  const durumlar = [
    ["looksForeign", (x) => eski.looksForeign(x), (x) => PK.cagir("looksForeign", [x]), uzak],
    ["sStr", (x) => eski.sStr(x, 5), (x) => PK.cagir("sStr", [x, 5]), deger],
    ["sDate", (x) => eski.sDate(x), (x) => PK.cagir("sDate", [x]), () => sec(TARIHLER)],
    ["sNum", (x) => eski.sNum(x, 0, 100), (x) => PK.cagir("sNum", [x, 0, 100]), deger],
    ["sanitizeCustomer", (x) => eski.sanitizeCustomer(x), (x) => PK.cagir("sanitizeCustomer", [x]), musteri],
    ["sanitizeTodo", (x) => eski.sanitizeTodo(x), (x) => PK.cagir("sanitizeTodo", [x]), gorev],
    ["sanitizeRemote", (x) => eski.sanitizeRemote(x), (x) => PK.cagir("sanitizeRemote", [x]), uzak],
    ["remoteSuspicious", (x) => eski.remoteSuspicious(x.a, x.b), (x) => PK.cagir("remoteSuspicious", [x.a, x.b]),
      () => ({ a: { customers: Array.from({ length: Math.floor(r() * 5) }, () => 1) }, b: { customers: Array.from({ length: Math.floor(r() * 20) }, () => 1) } })],
    ["localStateHasData", (x) => { eski.STATE = x; return eski.localStateHasData(); }, (x) => PK.cagir("localStateHasData", [x]),
      () => ({ customers: sec([[], [1]]), todos: sec([[], [1], undefined]) })],
    ["diff", (x) => eski.diff(x), (x) => PK.cagir("diff", [x, BUGUN]), () => sec(TARIHLER)],
    ["addDays", (x) => eski.addDays(x.n, x.b), (x) => PK.cagir("addDays", [x.n, x.b]),
      () => ({ n: sec([0, 1, 3, 7, -1, -30, 400, -0.5, 1.5, 2.7]), b: sec(TARIHLER.filter((t) => typeof t === "string" && t)) })],
    ["fmt", (x) => eski.fmt(x), (x) => PK.cagir("fmt", [x]), () => sec(TARIHLER)],
    ["isTodayAppointment", (x) => eski.isTodayAppointment(x), (x) => PK.cagir("isTodayAppointment", [x, BUGUN]), musteri],
    ["bucket", (x) => eski.bucket(x), (x) => PK.cagir("bucket", [x, BUGUN]), musteri],
    ["nextAction", (x) => eski.nextAction(x), (x) => PK.cagir("nextAction", [x, BUGUN]), musteri],
    ["metrics", (x) => { eski.STATE = { customers: x }; return eski.metrics(); }, (x) => PK.cagir("metrics", [x, BUGUN]),
      () => Array.from({ length: Math.floor(r() * 12) }, musteri)],
    ["outreachToday", (x) => eski.outreachToday(x), (x) => PK.cagir("outreachToday", [x, BUGUN]),
      () => ({ outreachDate: sec([BUGUN, "", "2026-03-08"]), outreachToday: deger() })],
    ["normalizeText", (x) => eski.normalizeText(x), (x) => PK.cagir("normalizeText", [x]), () => sec(METIN)],
    ["normalizeAdvisorName", (x) => eski.normalizeAdvisorName(x), (x) => PK.cagir("normalizeAdvisorName", [x]), () => sec(METIN)],
    ["tagify", (x) => eski.tagify(x), (x) => PK.cagir("tagify", [x]), () => sec(METIN.filter((m) => typeof m !== "number" && m !== true))],
    ["phoneDigits", (x) => eski.phoneDigits(x), (x) => PK.cagir("phoneDigits", [x]),
      () => sec(["+90 (532) 111 22 33", "0532", "", undefined, "abc123", "1".repeat(15)])],
  ];

  for (const [ad, eskiF, yeniF, uret] of durumlar) {
    const N = 300;
    let karsilastirilan = 0;
    let ilkFark = null;
    let fark = 0;
    for (let i = 0; i < N; i++) {
      const x = klon(uret());
      let beklenen;
      try { beklenen = klon(eskiF(klon(x))); } catch (e) { continue; } /* eski JS hata atiyorsa karsilastirma disi */
      const gercek = klon(yeniF(klon(x)));
      karsilastirilan++;
      if (!esit(beklenen, gercek)) {
        fark++;
        if (!ilkFark) ilkFark = JSON.stringify(x) + " -> eski " + JSON.stringify(beklenen) + " / yeni " + JSON.stringify(gercek);
      }
    }
    kontrol("esdeger: " + ad, fark === 0, fark ? fark + " fark; ilk: " + ilkFark : "");
    kontrol("kapsam: " + ad + " (" + karsilastirilan + "/" + N + ")", karsilastirilan >= N * 0.9);
  }

  /* toplu kova = tek tek kova */
  const liste = Array.from({ length: 50 }, musteri).map(klon);
  const toplu = PK.cagir("buckets", [liste, BUGUN]);
  kontrol("buckets = bucket", esit(toplu, liste.map((c) => PK.cagir("bucket", [c, BUGUN]))));

  /* v2.5 duzeltmesi: "VIP" tr kucuk harfte "vıp" olur; artik yine vip etiketi eklenir */
  kontrol("tagify buyuk harf VIP/RING/GIFT", esit(PK.cagir("tagify", ["VIP RING GIFT"]), ["vip", "hediye", "ring"]));

  /* bilinmeyen fonksiyon hata atar */
  let hata = "";
  try { PK.cagir("yok", []); } catch (e) { hata = e.message; }
  kontrol("bilinmeyen fonksiyon hatasi", /bilinmeyen/.test(hata));

  console.log((kalan ? "HATA" : "OK") + " | cekirdek esdegerlik: " + gecen + " gecti, " + kalan + " kaldi (TZ=" + (process.env.TZ || "yerel") + ")");
  process.exit(kalan ? 1 : 0);
}

main().catch((e) => { console.error(e); process.exit(1); });

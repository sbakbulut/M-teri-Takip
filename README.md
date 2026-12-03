# Tiffany Lead Tracker (Müşteri Takip)

Tiffany & Co. potansiyel müşteri (lead) takip uygulaması. **Tek dosya** (`index.html`), kurulum gerekmez, veriler tarayıcıda (`localStorage`) durur.

- **Canlı:** https://sbakbulut.github.io/M-teri-Takip/
- **Sürüm:** `v3.0`

## v3.0 — Arayüz de Rust/WebAssembly

Uygulamanın tamamı artık Rust'ta: durum, olay işleme, HTML üretimi, Drive senkronu ve AI sohbeti. `index.html` hâlâ **tek dosya**dır (WASM base64 olarak gömülü).

| Katman | Dil | İçerik |
|---|---|---|
| Uygulama (`cekirdek/src/arayuz.rs`) | Rust → WASM | Durum (lead, to-do, filtre, arama, sekme), olay işleme, lead/to-do formları, CA adı değiştirme, `localStorage` taşıma (v1 → v2) |
| Çizim (`cekirdek/src/cizim.rs`) | Rust → WASM | KPI, randevu/to-do listeleri, lead kartları, filtreler, AI sohbet kutusu, CA Excel raporu |
| Drive + AI (`cekirdek/src/surucu.rs`) | Rust → WASM | Güvenli Drive protokolü (ping/get/put, şüpheli veri, yabancı şema, anlık görüntü), DeepSeek isteği ve yanıtı |
| Çekirdek (`temizle.rs`, `gorunum.rs`) | Rust → WASM | v2.5'teki saf hesaplama (değişmedi) |
| Köprü (`index.html` içinde ~150 satır) | JS | DOM olaylarını Rust'a iletir; Rust'ın döndürdüğü yan etkileri uygular |
| Sunucu (`gas/Code.gs`) | JS | Google Apps Script yalnız JS çalıştırır |

- **Mimari (Elm tarzı):** her DOM olayı `uy_olay({olay, veri, ortam})` ile Rust'a gider. Rust durumu günceller ve bir **yan etki listesi** döndürür (`html`, `metin`, `sinif`, `deger`, `depo`, `istek`, `zaman`, `aralik`, `ac`, `dosya`, `onay`, `sor`, ...). Köprü bunları sırayla uygular. Ağ yanıtları ve zamanlayıcılar yine olay olarak Rust'a döner.
- **İşaretleme:** düğmelerde `data-o="olay"`; alan olayları `data-o-giris` / `data-o-degis` / `data-o-enter`; alan değerleri `data-al="id,..."` ile gelir.
- **Davranış aynı:** tarayıcı duman testi aynı senaryoyu v2.5 ve v3.0'da oynatır; ekran metinleri, `localStorage` içeriği, açılan URL'ler, AI ve Drive istek gövdeleri **birebir aynı** çıkar (68/68).
- **İyileştirme:** müşteri adı, not, ürün gibi metinler artık HTML kaçışlı yazılır (eski sürüm ham HTML olarak ekliyordu).
- **Not:** `gas/Code.gs` JS kalır (Apps Script yalnız JS çalıştırır).

### Geliştirme

```
cekirdek/derle.sh            # Rust -> WASM derle + index.html içine göm
cekirdek/derle.sh --denetle  # gömülü WASM güncel mi (CI)
cd cekirdek && cargo test    # Rust birim testleri
node tests/test-cekirdek.js  # eski JS (tests/eski-cekirdek.js) ile eşdeğerlik testi
node tests/duman.js          # Playwright + Chromium ile uçtan uca senaryo
ESKI=tests/eski-v2.5.html node tests/duman.js   # ayrıca v2.5 ile adım adım karşılaştır
```

Gereksinim: Rust 1.97.0 + `wasm32-unknown-unknown` (`cekirdek/rust-toolchain.toml`). Duman testi için `playwright` (Chromium).

## v2.5 — Rust/WebAssembly çekirdek

Saf hesaplama kodu Rust'a taşındı; `index.html` içine WebAssembly (base64) olarak gömülür. Uygulama hâlâ **tek dosya**dır.

| Katman | Dil | İçerik |
|---|---|---|
| Çekirdek (`cekirdek/`) | Rust → WASM | Drive verisi temizliği (`sanitize*`, `looksForeign`, `remoteSuspicious`, `localStateHasData`), tarih (`diff`, `addDays`, `fmt`), kova/sıralama (`bucket`, `buckets`), `nextAction`, `metrics`, `outreachToday`, Türkçe metin (`normalizeText`, `tagify`, `normalizeAdvisorName`, `phoneDigits`) |
| Arayüz | JS | DOM, `localStorage`, Drive ağ çağrıları, AI, saat (`today()`) |
| Sunucu (`gas/Code.gs`) | JS | Google Apps Script yalnız JS çalıştırır |

- **Tek giriş:** `PK.cagir(ad, [argümanlar])` (JSON). Eski fonksiyon adları aynı kalır; her biri bu girişi çağıran ince bir sarmalayıcıdır.
- **Açılış:** WASM async yüklenir; `load()/render()` ve Drive açılışı `pkCekirdekHazir` sonrası çalışır.
- **Liste sıralaması:** kovalar tek çağrıyla hesaplanır (`buckets`).
- **Düzeltilen hata:** `tagify` büyük harfli "VIP", "RING", "GIFT" yazılarını kaçırıyordu (Türkçe küçük harf "vıp", "rıng", "gıft" verir). Artık eşleşme öncesi `ı` → `i` yapılır.

## v2.4 — Veri kaybı koruması

| # | Değişiklik | Ayrıntı |
|---|---|---|
| 1 | **Eski anahtar (v1) verisi artık taşınıyor, silinmiyor** | Önceki sürüm `tiffany-clean-ui-v1` / `-todos` anahtarlarını **okumadan siliyordu**. Artık `migrateLegacyStorage()` önce v2 anahtarı boşsa v1'deki müşteri/görev verisini **v2'ye kopyalar**, sonra eski anahtarı temizler ve "Eski veriler yeni sürüme taşındı" bildirimi gösterir. Böylece eski bir kopya/depo yüzünden veri sessizce yok olamaz. |
| 2 | **Boş yerel veri uzağı ezmiyor** | `drivePush()` artık `localStateHasData()` kontrolü yapar: yerelde **hiç müşteri ve hiç görev yoksa** otomatik `put` yapılmaz, senkron "Beklemede" kalır ve *"Yerel veri boş — uzağa yazılmadı (veri kaybı koruması)"* bildirimi çıkar. Uzak veri doluysa `drivePull` zaten yereli geri getirir; bu koruma yalnızca boş bir durumun dolu uzak veriyi ezmesini engeller. |
| 3 | **Sürüm etiketi** | `<title>` → `Tiffany Lead Tracker v2.4 - DeepSeek AI + Drive Sync`. |

### Doğrulama (v2.4, jsdom ile uçtan uca)

```
$ NODE_PATH=… node /tmp/mteri-v24-smoke.js
PASS | kaynak: inline JS sozdizimi gecerli (node --check)
PASS | kaynak: surum etiketi v2.4
PASS | kaynak: goc fonksiyonu var (migrateLegacyStorage)
PASS | kaynak: v1 anahtari silinmeden once kopyalanir
PASS | kaynak: drivePush bos-veri korumasini cagiriyor
PASS | v1 musteri verisi v2 anahtarina tasindi (kaybolmadi)
PASS | v1 todo verisi v2-todos anahtarina tasindi
PASS | v1 anahtarlari temizlendi
PASS | tasinan musteri arayuzde gorunuyor (state'e yuklendi)
PASS | localStateHasData(): bos durumda false
PASS | bos yerel veri uzaga YAZILMADI (ag cagrisi yok)
PASS | localStateHasData(): veri varken true
PASS | veri varken push calisir (ag cagrisi yapildi)
PASS | konsol hatasi yok

ALL PASS  14/14
```

`publish.sh` kontrolleri de geçti: `<title>` sürüm etiketi + inline JS `node --check` + token URL'ye eklenmiyor.

## v2.3 — Sesli sohbet kaldırıldı

| # | Değişiklik | Ayrıntı |
|---|---|---|
| 1 | **🎙️ Sesli Sohbet sekmesi kaldırıldı** | **✦ AI Danışman** panelindeki sohbet/sesli sohbet sekme çubuğu kaldırıldı; panel artık doğrudan **yazışarak sor** modunu açar (sohbet kutusu, hızlı sorular, **Gönder** aynen duruyor). |
| 2 | **Mikrofon (STT) ve TTS kaldırıldı** | `SpeechRecognition` / `webkitSpeechRecognition` (mikrofon girişi), `speechSynthesis` + `SpeechSynthesisUtterance` (sesli okuma), **Canlı (Live) modu**, ses seçici ve hız ayarı, `_voice*` fonksiyonları, `voice-live` fab animasyonu ve ilgili CSS kuralları silindi. |
| 3 | **localStorage temizliği** | Artık `tiff_voice_id` ve `tiff_voice_speed` anahtarları yazılmaz; tarayıcıda kalan eski değerler kullanılmaz (uygulama okumaz, işlevsiz kalır). |
| 4 | **Diğer AI fonksiyonlarına dokunulmadı** | `callAI()` (DeepSeek V4.1 Flash), **✦** butonuyla açılan AI danışman sohbeti, hızlı sorular, `buildFullSnapshot()` bağlamı, **🔑 AI Key** ayarı ve Drive senkron protokolü aynen çalışır. |

### Doğrulama (v2.3, jsdom ile uçtan uca)

```
$ NODE_PATH=… jsdom node /tmp/mteri-smoke.js
PASS | kaynak: 'Sesli Sohbet' metni yok
PASS | kaynak: speechSynthesis/SpeechRecognition yok
PASS | kaynak: tiff_voice_* anahtari yok
PASS | kaynak: .ai-tab / setAITab kalmadi
PASS | DOM: #ai-voice-tab yok / #ai-voice-btn yok / .ai-tab yok
PASS | DOM: #ai-chat-tab duruyor ve gorunur
PASS | DOM: AI sohbet kutusu + gonder butonu + 4 hizli soru duruyor
PASS | JS: callAI / buildFullSnapshot / aiSend tanimli
PASS | AI paneli aciliyor (✦) ve kapaniyor (Kapat)
PASS | konsol hatasi yok

ALL PASS  17/17
```

`publish.sh` kontrolleri de geçti: `<title>` sürüm etiketi + inline JS `node --check` + token URL'ye eklenmiyor.

## v2.2 — Yönetici paneli kaldırıldı, yerine Ayarlar

| # | Değişiklik | Ayrıntı |
|---|---|---|
| 1 | **Yönetici sekmesi kaldırıldı** | Üçüncü sekme artık **Ayarlar** ve yalnızca iki ayar girişi içerir: **☁️ Drive Ayarları** ve **🔑 AI Key Ayarları**. |
| 2 | **Yönetici paneli içeriği kaldırıldı** | Mağaza KPI'ları, günlük rapor metni, CA performans/outreach çubukları, bugünkü appointment ve acil listeleri ile **Excel Rapor Paylaş** / **Metin Raporu Kopyala** düğmeleri kaldırıldı; ilgili kod da temizlendi (`renderBars`, `renderOutreachBars`, `reportText`, `excelRows`/`excelHtml`/`shareExcelReport`). |
| 3 | **Raporlama korundu** | Müşteri bazlı rapor **Client Advisor → CA Günlük Excel Rapor** düğmesindedir; veri modeli, Drive senkron protokolü ve AI özellikleri değişmedi. |

## v2.1 — Drive senkron düzeltmesi + DeepSeek AI

| # | Değişiklik | Ayrıntı |
|---|---|---|
| 1 | **Drive senkron çalışmıyordu → düzeltildi** | Uygulama **eski protokolü** kullanıyordu: `GET /exec?token=…&key=…` ve `POST /exec?token=…`. Güvenli script `doGet`'i her zaman `method_not_allowed` ile reddediyor ve token'ı **yalnızca istek gövdesinden** okuyordu → senkron tamamen başarısız oluyordu (`method_not_allowed` + `unauthorized`). Artık istemci Para Takip v11.1 ile aynı protokolü kullanır: **sadece POST**, token **gövdede** → `{action:"ping"\|"get"\|"put", token, data}`. |
| 2 | **Ayrı Apps Script zorunlu** | Yeni sunucu veriyi tek kayıtta tutar (`key` ayrımı yoktur). Para Takip'in script'i paylaşılırsa **iki uygulama birbirinin verisini ezer**. Bu uygulama için ayrı proje + ayrı gizli kelime kullanılır. |
| 3 | **Veri korumaları eklendi** | Uzak veri uygulanmadan önce **doğrulanır** (tip / zorunlu alan / boyut sınırları, beyaz liste), **anlık görüntü** alınır (**↩ Son senkron öncesine dön**), uzak veri boş/çok küçükse **çakışma onayı** sorulur (*Uzağı uygula / Yereli gönder / Yok say*), 1 MB veri + 1.2 MB yanıt sınırı; sunucuda dakikada 60 istek limiti. Uzak veri uygulanırken geri push bastırılır (döngü olmaz). |
| 4 | **MiniMax → DeepSeek V4.1 Flash** | Sohbet/analiz artık `https://api.deepseek.com/chat/completions`, model `deepseek-flash`. Anahtar `pk_ai_key`'de saklanır (Para Takip ile aynı anahtar paylaşılır). 401/402/403/429 için Türkçe hata mesajları. |
| 5 | **TTS tarayıcıya taşındı** | MiniMax TTS kaldırıldı; sesli okuma tarayıcının `speechSynthesis` motoruyla yapılır. Ses seçici artık cihazdaki sesleri listeler (Türkçe varsa otomatik seçilir, hız ayarı korunur). |
| 6 | **📡 Test düğmesi** | Kurulumu doğrular: güvenli protokolün çalıştığını ve **URL'de token yolunun kapalı** olduğunu ölçer. |

### Kurulum (bir kez)

1. Apps Script'te **yeni proje** aç → bu depodaki **`gas/Code.gs`** içeriğini yapıştır (iki uygulama aynı script kodunu kullanır, ama **ayrı projeler** olmalıdır — ayrıntı: [`gas/KURULUM.md`](gas/KURULUM.md)).
2. **Proje Ayarları → Komut Dosyası Özellikleri → Özellik ekle** → ad: `token`, değer: **en az 16 karakter** gizli kelime.
3. **Dağıt → Yeni dağıtım → Web uygulaması** · *Şu kullanıcı olarak çalıştır:* **Ben** · *Erişimi olanlar:* **Herkes** → `/exec` URL'ini kopyala.
4. Uygulamada **Ayarlar → ☁️ Drive Ayarları** → URL + aynı gizli kelime → **Test Et & Kaydet** → `✓ Güvenli protokol çalışıyor` + `✓ URL'de token yolu kapalı`.
5. **Ayarlar → 🔑 AI Key Ayarları** → `sk-…` anahtarını gir.

### Doğrulama (yayındaki uçta)

| Test | Beklenen | Sonuç |
|---|---|---|
| `POST {action:"ping"}` | `ok:true` | ✅ `{"ok":true,"rev":"3","hasData":false}` |
| `POST {action:"get"}` | `ok:true` | ✅ `{"ok":true,"rev":"3","dataRev":"","data":""}` |
| `GET <url>?token=…` | `method_not_allowed` | ✅ |
| `POST` yanlış token | `unauthorized` | ✅ |

### Notlar / bilinen sınırlar

- Tek `index.html`; React/htm CDN'den gelir — internet yoksa uygulama açılmaz.
- Veriler tarayıcıda `localStorage`'da tutulur (`tiffany-clean-ui-v2`, `…-todos`); Drive senkron yedek ve çoklu cihaz içindir.
- Drive ayarları `tiffany_drive_url` / `tiffany_drive_token`; anlık görüntü `tiffany_drive_snapshot` anahtarındadır.
- Token **hiçbir zaman URL'de taşınmaz** (ne istemcide ne sunucuda kabul edilir).

## Depo yapısı

| Dosya | Açıklama |
|---|---|
| `index.html` | Uygulamanın tamamı (tek dosya: HTML + CSS + gömülü WASM + JS köprüsü) |
| `cekirdek/` | Rust kaynağı (→ WASM); `derle.sh` ile `index.html` içine gömülür |
| `tests/` | Eşdeğerlik testi (`test-cekirdek.js`) + tarayıcı duman testi (`duman.js`) |
| `gas/Code.gs` | Apps Script sunucusu (Drive senkron, güvenli protokol rev 3) |
| `gas/KURULUM.md` | Adım adım kurulum + 4 curl doğrulama testi |
| `publish.sh` | Doğrula (JS sözdizimi + token URL kontrolü) → commit → push |
| `README.md` | Bu dosya (sürüm notları) |

## Geliştirme / yayın

```bash
python3 -m http.server 8080     # yerel önizleme → http://localhost:8080
./publish.sh -n "deneme"        # doğrula + commit et (push yok)
./publish.sh "commit mesajı"    # doğrula + commit + push
```

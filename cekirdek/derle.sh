#!/usr/bin/env bash
# derle.sh — cekirdegi WebAssembly'ye derler ve index.html icine (base64) gomer.
#
# Kullanim (depo kokunden ya da cekirdek/ icinden):
#   cekirdek/derle.sh            # derle + index.html'e gom
#   cekirdek/derle.sh --denetle  # derle; gomulu WASM ile ayni degilse hata (CI)
#
# Gereksinim: rustup target add wasm32-unknown-unknown
set -euo pipefail
KOK="$(cd "$(dirname "$0")/.." && pwd)"
cd "$KOK/cekirdek"
cargo build -q --release --target wasm32-unknown-unknown \
  --config "build.rustflags=['--remap-path-prefix=$HOME=~','--remap-path-prefix=$KOK=.']"
WASM="target/wasm32-unknown-unknown/release/musteri_cekirdek.wasm"
python3 -I - "$KOK/index.html" "$WASM" "${1:-}" <<'PY'
import base64, re, sys
html_yolu, wasm_yolu, kip = sys.argv[1], sys.argv[2], sys.argv[3]
b64 = base64.b64encode(open(wasm_yolu, "rb").read()).decode()
html = open(html_yolu, encoding="utf-8").read()
desen = re.compile(r'(var PK_CEKIRDEK_WASM=")([A-Za-z0-9+/=]*)(";)')
m = desen.search(html)
if not m:
    sys.exit("HATA: index.html icinde PK_CEKIRDEK_WASM satiri yok")
if kip == "--denetle":
    if m.group(2) != b64:
        sys.exit("HATA: gomulu WASM guncel degil -> cekirdek/derle.sh calistirin")
    print(f"OK: gomulu WASM guncel ({len(b64)} karakter)")
else:
    html = html[:m.start(2)] + b64 + html[m.end(2):]
    open(html_yolu, "w", encoding="utf-8").write(html)
    print(f"OK: WASM gomuldu ({len(b64)} karakter base64)")
PY

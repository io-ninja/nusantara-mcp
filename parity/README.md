# Uji kesetaraan TS vs Rust

Dipakai saat rewrite v2.0.0 untuk membuktikan keluaran Rust sama persis dengan
versi TypeScript v1.7.3 (commit `76981be`, kode TS di `src/*.ts`). Server TS
(8196) dan Rust (8197) dijalankan di belakang proxy cache (8190), sehingga
keduanya menerima data upstream yang sama persis, lalu teks hasil setiap tool
dibandingkan (`compare.py`, 94 kasus termasuk validasi argumen). Proxy juga
mencatat URL upstream yang hanya diminta Rust (harus 0).

```sh
# dari root repo; .env berisi MOTIS_API_BASE/MOTIS_USER/MOTIS_PASS
git worktree add /tmp/nmcp-ts 76981be && (cd /tmp/nmcp-ts && npm ci && npm run build)
cargo build --release
set -a; . ./.env; set +a
python3 parity/proxy.py 8190 &
export NUSANTARA_API_BASE=http://127.0.0.1:8190/nus \
       NUSANTARA_CC_BASE=http://127.0.0.1:8190/cc \
       MOTIS_API_BASE=http://127.0.0.1:8190/motis
PORT=8196 node /tmp/nmcp-ts/dist/server.js &
PORT=8197 target/release/nusantara-mcp &
cd parity && python3 compare.py        # atau: python3 compare.py get_ships cc_news
```

`get_live_trains`/`get_live_train` hanya dibandingkan strukturnya: tiap proses
punya koneksi WebSocket 168Railway sendiri. Photon, Nominatim, dan ArcGIS tidak
lewat proxy (URL-nya tetap), jadi bisa berbeda bila datanya berubah di tengah uji.

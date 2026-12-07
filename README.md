# NUSANTARA MCP

MCP server untuk **NUSANTARA** — peta live Indonesia (kereta, kapal, pesawat, komoditas) di https://nusantara.i-o.my.id.

Server ini mengekspos backend NUSANTARA sebagai MCP tools lewat **Streamable HTTP** (stateless), supaya asisten/AI lain bisa bertanya soal posisi kapal, pesawat, pelabuhan, bandara, dan jadwal kereta Indonesia — tanpa membuka halamannya.

**Live:** https://nmcp.i-o.my.id/mcp
**Repo aplikasi:** https://github.com/io-ninja/nusantara

## Tools

| Tool | Fungsi |
|---|---|
| `get_ships` | Kapal di suatu area (`bbox` "S,W,N,E", `zoom` opsional). AIS gabungan: MarineTraffic + Open Waters + PELNI. Maks 50 kapal + total. |
| `get_planes` | Pesawat di suatu area (`bbox`). ADS-B gabungan: Flightradar24 + OpenSky + adsb.fi + adsb.lol. Maks 50 pesawat + total. |
| `get_ports` | 676 pelabuhan BMKG (nama + koordinat). Bisa disaring dengan `query`. |
| `get_airports` | 82 bandara Indonesia (OurAirports, large + medium). Bisa disaring dengan `query`. |
| `search_trains` | Cari kereta dari 3.700 jadwal GAPEKA (nama/kode/relasi/stasiun). |
| `get_train` | Detail satu kereta berdasarkan kode (mis. `"KA 10"`). |
| `plan_trip` | Rencanakan perjalanan antar-moda (jalan, bus, kereta, pesawat) lewat MOTIS: dari nama tempat/koordinat ke nama tempat/koordinat, kembalikan daftar perjalanan + yang tercepat dan yang transitnya paling sedikit. |
| `geocode_place` | Cari tempat berdasarkan nama (stasiun, halte, alamat, landmark). |
| `search_food_prices` | Harga pangan di 223 pasar (WFP; data terakhir 2026-11-15). Cari per pasar/provinsi, per komoditas, atau pasar terdekat. |
| `search_minerals` | Titik mineral logam (2.509, BIG). Cari per jenis mineral/lokasi. |
| `search_fishing_ports` | Pelabuhan perikanan (538, BIG). Cari per nama/jenis/status. |
| `search_commodity_datasets` | Katalog 79 dataset komoditas berkoordinat + link sumber. |
| `commodity_polygons` | Poligon komoditas live dari ArcGIS (sawit, PITTI, IUP tambang, budidaya, sawah) per area. |
| `commodity_summary` | Ringkasan komoditas satu tempat: semua layer + titik dalam radius (disaring jarak, bukan nama). |
| `get_live_trains` | Posisi GPS live kereta yang sedang melaporkan lokasi (168Railway). |
| `get_live_train` | Posisi GPS live satu kereta berdasarkan kode. |
| `nearest_transit` | Moda & transit terdekat di satu tempat: stasiun, halte MOTIS per moda, pelabuhan, bandara + kendaraan live di sekitar. |
| `nusantara_status` | Status backend + jumlah data + URL aplikasi. |

## Trip planner (MOTIS)

`plan_trip` memanggil routing engine **MOTIS** (OSM + GTFS) yang berjalan di
https://gtmt.nginovasi.id — instance yang dikelola sendiri, dengan data GTFS
yang di-update manual. MOTIS mengembalikan perjalanan antar-moda lengkap
(jalan kaki, bus, kereta, pesawat + transitnya); nmcp meringkasnya jadi
durasi, jumlah transit, dan langkah per langkah (nama trayek, operator, jam
berangkat/tiba WIB) plus penanda **tercepat** dan **transit tersedikit**.

Geocoding (nama tempat → titik) berlapis, supaya nama biasa tetap ketemu:
1. **MOTIS geocode** — kenal halte/stasiun + moda (hasilnya stop ID yang
   langsung bisa di-routing).
2. **Photon** (Komoot) — cadangan, toleran typo, tanpa key.
3. **Nominatim** — cadangan terakhir (1 request/detik, User-Agent jelas).
Hasil yang sering dicari di-cache di memori.

**Harga belum tersedia:** GTFS di MOTIS saat ini tidak berisi data tarif,
jadi `fares` selalu null. Perjalanan diurutkan berdasarkan tercepat dan
transit tersedikit; harga ditandai belum ada datanya. Kalau GTFS Fares diisi,
`withFares=true` sudah dikirim dan harga akan muncul otomatis.

## Data komoditas

- **Harga pasar:** 223 pasar WFP via HDX — harga per komoditas (beras,
  telur, gula, minyak, baput, bamer, cabai, rawit) + tanggal; terakhir
  2026-11-15. Harga selalu dikembalikan bersama tanggalnya.
- **Mineral logam (2.509) + pelabuhan perikanan (538):** BIG Satu Peta,
  dibundel di `data/commodity-points.json`.
- **Katalog 79 dataset:** hasil riset dataset komoditas (`data/datasets.json`).
- **Poligon live:** sawit (Kementan IGT_Sawit_2023), PITTI, IUP tambang,
  perikanan budidaya, lahan baku sawah — query langsung ke ArcGIS REST per
  bbox (`data/poly-layers.json`); yang dikembalikan jumlah di area + sampel
  atribut (bukan semua poligon).

## Posisi live kereta (GPS)

`get_live_trains` / `get_live_train` memakai WebSocket publik 168Railway
(`wss://realtime.168railway.com/ws/trains?v=2`) — sumber yang sama dengan
SEPOOR. Server menjaga satu koneksi tetap hidup (ping 30 detik, sambung ulang
otomatis) dan meng-cache posisi rata-rata per kereta; entri lebih tua dari 10
menit tidak ditampilkan. Privasi: field `usernames` di feed tidak pernah
dibaca/disimpan.

## Cara kerja

```
MCP client ──POST /mcp──► nusantara-mcp (:8096)
                              ├─ kapal/pesawat/pelabuhan/bandara → backend NUSANTARA
                              │   http://127.0.0.1:8094/api/* (proxy di repo nusantara)
                              └─ kereta → data/trains-index.json (3.700 jadwal GAPEKA,
                                 indeks ringkas; jadwal per-stasiun lengkap belum ada)
```

Dibangun dengan **TypeScript SDK v2** (`@modelcontextprotocol/server` + `@modelcontextprotocol/node`, stateless `NodeStreamableHTTPServerTransport`), mengikuti contoh resmi di https://github.com/modelcontextprotocol/typescript-sdk.

## Jalan lokal

```bash
npm install
npm run build
npm start
# → http://127.0.0.1:8096/mcp
```

Env: `PORT` (default 8096), `MCP_HOST` (default `127.0.0.1`; isi `0.0.0.0` kalau jalan di container dengan bridge network), `NUSANTARA_API_BASE` (default `http://127.0.0.1:8094`; di luar VPS isi `https://nusantara.i-o.my.id`).

Trip planner (MOTIS): `MOTIS_API_BASE` (default `https://gtmt.nginovasi.id`), `MOTIS_USER`, `MOTIS_PASS`. Kredensial **hanya** di file `.env` di server (mode 600, dibaca service systemd lewat `EnvironmentFile`, dan di compose lewat `${MOTIS_USER}` dari `.env` host) — jangan pernah tulis di repo, di compose, atau di chat.

Cek hidup: `curl http://127.0.0.1:8096/health`

## Docker

```bash
docker compose up -d --build
docker compose logs -f
```

Compose memakai `network_mode: host` supaya container bisa mencapai backend NUSANTARA di `http://127.0.0.1:8094` (loopback mesin host). Container adalah **alternatif** dari service systemd `nusantara-mcp` — keduanya memakai port 8096, jadi jangan jalankan bersamaan (lihat catatan di `docker-compose.yml`).

Tanpa compose:

```bash
docker build -t nusantara-mcp .
docker run --rm --network host \
  -e PORT=8096 -e MCP_HOST=0.0.0.0 \
  -e NUSANTARA_API_BASE=http://127.0.0.1:8094 \
  nusantara-mcp
```

## Sambungkan ke MCP client

Streamable HTTP, endpoint:

```
https://nmcp.i-o.my.id/mcp
```

Contoh (Claude Desktop / MCP Inspector / klien apa pun yang mendukung Streamable HTTP):

```json
{
  "mcpServers": {
    "nusantara": {
      "url": "https://nmcp.i-o.my.id/mcp"
    }
  }
}
```

Tes cepat dengan curl (stateless, balasan JSON langsung):

```bash
curl -s https://nmcp.i-o.my.id/mcp \
  -H 'Content-Type: application/json' \
  -H 'Accept: application/json, text/event-stream' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'
```

## Deploy (VPS "uy")

```bash
# di VPS ~/apps/nusantara-mcp/ (lihat nusantara-mcp.service)
npm install && npm run build
systemctl --user restart nusantara-mcp
```

Cloudflare Tunnel "uy": `nmcp.i-o.my.id → http://localhost:8096` (lihat `cf_add_mcp.js`, file lokal — tidak masuk repo karena berisi ID zone/tunnel).

## Batasan

- Data kapal/pesawat adalah posisi terakhir dari sumber gratis (bukan real-time detik-per-detik); sumber tidak resmi (MarineTraffic/FR24) bisa berubah sewaktu-waktu.
- `search_trains`/`get_train` memakai indeks ringkas (kode, nama, relasi, jam berangkat/tiba, jumlah pemberhentian) — jadwal per-stasiun lengkap belum diekspos.
- Pemakaian pribadi, non-komersial.

# NUSANTARA MCP

MCP server untuk **NUSANTARA** — peta live Indonesia (kereta, kapal, pesawat, komoditas, kopdes, bus live) di https://nusantara.i-o.my.id.

Server ini mengekspos backend NUSANTARA sebagai MCP tools lewat **Streamable HTTP** (stateless), supaya asisten/AI lain bisa bertanya soal posisi kapal, pesawat, pelabuhan, bandara, dan jadwal kereta Indonesia — tanpa membuka halamannya.

**Live:** https://nmcp.i-o.my.id/mcp
**Repo aplikasi:** https://github.com/io-ninja/nusantara

## Tools

Tool komoditas dan Kopdes (9, dicoret di bawah) disembunyikan sejak v2.3.0
karena tidak dipakai lagi: tidak muncul di `tools/list` dan ditolak saat
dipanggil. Kodenya tetap; aktifkan lagi dengan menghapus namanya dari
`HIDDEN` di `src/server.rs` dan menambahkannya ke `HEALTH_TOOLS` di
`src/main.rs`. Tool aktif: 26.

| Tool | Fungsi |
|---|---|
| `get_ships` | Kapal di suatu area (`bbox` "S,W,N,E", `zoom` opsional). AIS gabungan: MarineTraffic + Open Waters + PELNI. Maks 50 kapal + total. |
| `get_planes` | Pesawat di suatu area (`bbox`). ADS-B gabungan: Flightradar24 + OpenSky + adsb.fi + adsb.lol. Maks 50 pesawat + total. |
| `get_ports` | 676 pelabuhan BMKG (nama + koordinat). Bisa disaring dengan `query`. |
| `get_airports` | 82 bandara Indonesia (OurAirports, large + medium). Bisa disaring dengan `query`. |
| `search_trains` | Cari kereta dari 3.700 jadwal GAPEKA (nama/kode/relasi/stasiun). |
| `get_train` | Detail satu kereta berdasarkan kode (mis. `"KA 10"`). |
| `plan_trip` | Rencanakan perjalanan antar-moda (jalan, bus, kereta, pesawat) lewat MOTIS: dari nama tempat/koordinat ke nama tempat/koordinat, kembalikan daftar perjalanan terurut menurut skor kepraktisan (indeks 0 = rekomendasi, berlabel + alasan) + yang tercepat dan yang transitnya paling sedikit. |
| `geocode_place` | Cari tempat berdasarkan nama (stasiun, halte, alamat, landmark). |
| ~~`search_food_prices`~~ | **Disembunyikan sejak v2.3.0.** Harga pangan di 223 pasar (WFP; data terakhir 2026-11-15). Cari per pasar/provinsi, per komoditas, atau pasar terdekat. |
| ~~`search_minerals`~~ | **Disembunyikan sejak v2.3.0.** Titik mineral logam (2.509, BIG). Cari per jenis mineral/lokasi. |
| ~~`search_fishing_ports`~~ | **Disembunyikan sejak v2.3.0.** Pelabuhan perikanan (538, BIG). Cari per nama/jenis/status. |
| ~~`search_commodity_datasets`~~ | **Disembunyikan sejak v2.3.0.** Katalog 79 dataset komoditas berkoordinat + link sumber. |
| ~~`commodity_polygons`~~ | **Disembunyikan sejak v2.3.0.** Poligon komoditas live dari ArcGIS (sawit, PITTI, IUP tambang, budidaya, sawah) per area. |
| ~~`commodity_summary`~~ | **Disembunyikan sejak v2.3.0.** Ringkasan komoditas satu tempat: semua layer + titik dalam radius (disaring jarak, bukan nama). |
| ~~`search_kopdes`~~ | **Disembunyikan sejak v2.3.0.** Cari Koperasi Desa Merah Putih (83.308 titik) per nama/desa/kecamatan/kabupaten/provinsi; bisa disaring provinsi, hanya titik gerai asli, atau omzet minimum. |
| ~~`kopdes_summary`~~ | **Disembunyikan sejak v2.3.0.** Rekap Kopdes: tanpa parameter = nasional (total, 38 provinsi, titik gerai vs posisi desa, total omzet + transaksi, koordinat meragukan, 10 provinsi terbanyak); isi `kabupaten`/`kecamatan`/`provinsi` untuk rekap satu wilayah (total, beroperasi, total omzet + transaksi). |
| ~~`kopdes_near`~~ | **Disembunyikan sejak v2.3.0.** Kopdes terdekat dari koordinat (haversine, default radius 25 km). |
| `get_live_trains` | Posisi GPS live kereta yang sedang melaporkan lokasi (168Railway). |
| `get_live_train` | Posisi GPS live satu kereta berdasarkan kode. |
| `nearest_transit` | Moda & transit terdekat di satu tempat: stasiun, halte MOTIS per moda, pelabuhan, bandara + kendaraan live di sekitar. |
| `list_bus_services` | 5 layanan bus live MitraDarat FMS: BRT Nusantara (17), Teman Bus (7), KSPN (15), Perintis (32), AKAP. |
| `list_bus_koridor` | Daftar koridor (rute) satu layanan bus. Alias: `bus_routes`. |
| `get_live_buses` | Posisi GPS live bus di satu koridor (BRT/Teman Bus/KSPN/Perintis), maks 50 + total. |
| `get_live_akap` | Posisi GPS live bus AKAP se-Indonesia (bbox + filter plat/jenis opsional), maks 50 + total; tiap bus berisi `jenis`, `jenis_label`, `po` (null — FMS tidak menyediakan nama PO). |
| `nusantara_status` | Status backend + jumlah data + URL aplikasi. |
| `cc_news` | Berita transportasi/logistik Command Center (23 feed), saring `kategori`/`q`. |
| `cc_weather` | Cuaca saat ini (Open-Meteo) di satu koordinat. |
| `cc_geoportal_layers` | Katalog layer Geoportal (GeoPackage Kemenhub; 12 per 2026-12-09, termasuk jalur kereta api). |
| `cc_geoportal_features` | Fitur satu layer Geoportal dalam `bbox` (atribut + titik). |
| `cc_data_sources` | Semua sumber data Command Center (40 per 2026-12-09): poll, TTL cache, sukses terakhir; referensi/atribusi. |
| `cc_oncall_network` | On Call · Jaringan Distribusi, snapshot publik (tanpa kontak). |
| `cc_guide` | Panduan Command Center: halaman, status, kesegaran, definisi metrik, simulasi, cara pakai fitur. |
| `mudik_jalur` | Jalur mudik Pantau Mudik (Pantura, Pansela, Barat, Tol Trans Jawa): asal-tujuan, waktu tempuh, jarak, titik awal/akhir, bbox garis, jumlah titik layanan per kategori. |
| `mudik_titik` | Titik layanan mudik (posko, rest area, terminal, bengkel siaga, rawan kecelakaan, buffer zone, SPBU, SPKLU): rekap per kategori/jalur, atau cari per nama, kategori, jalur, terdekat dari koordinat. |

## Data Command Center (`cc_*`)

Tool `cc_*` membaca API publik module Nusantara di djitm-platform
(`NUSANTARA_CC_BASE`, default `https://djitm-platform.nginovasi.id/nusantara`):
`api/berita`, `api/weather`, `api/geoportal`, `api/sources`, `api/oncall`,
`api/panduan`. Hanya GET tanpa kredensial akun, dengan cache memori 2–10 menit.
Panggilan On Call tanpa sesi login sehingga hanya menerima snapshot tamu yang
sudah disaring server. Dipakai Asisten Nusantara (chat di Command Center).

**Cookie sesi peta.** Sejak 11 Des 2026 endpoint data djitm (semua di atas
kecuali On Call) menolak request tanpa cookie `nc_sesi` (401). nmcp
mengambilnya seperti browser: `GET {base}/api/sesi` (204 + Set-Cookie,
berlaku 30 menit), disimpan per base, dipakai ulang, diperbarui dari
Set-Cookie respons, dan diambil ulang sekali saat 401 (`src/djitm.rs`).
Request server ke server tanpa header `Origin`/`Sec-Fetch-Site` lolos cek
same-origin djitm. `api/sesi` dibatasi 30/menit/IP; satu cookie dipakai
bersama semua panggilan per base, jadi nmcp memintanya paling sering sekitar
3 kali per jam per base.

## Pantau Mudik (`mudik_*`)

Tool `mudik_*` membaca API halaman `/mudik` djitm-platform
(`NUSANTARA_MUDIK_BASE`, default `https://djitm-platform.nginovasi.id/mudik`):
`api/jalur` dan `api/titik`, data Mitrashare Ditjen Perhubungan Darat
(Kemenhub), lewat cookie sesi peta yang sama. Cache memori: jalur 30 menit,
titik 10 menit (titik ±4 MB, 6,3 rb titik per 11 Des 2026).

- `mudik_jalur`: hanya jalur yang punya garis (4 per 11 Des 2026). Polyline
  tidak dikirim; diganti titik awal/akhir dan `bbox` garis, yang bisa
  langsung dipakai `get_live_akap` untuk bus di sepanjang jalur.
- `mudik_titik`: tanpa parameter = rekap per kategori dan per jalur
  (termasuk jalur tanpa garis seperti Trans Sumatra). Dengan filter = daftar
  maks 50, terdekat dulu bila `lat`/`lon` diisi. Isian kosong upstream
  (`-`) dibuang, alamat dirapikan, titik kembar (nama, kategori, koordinat
  sama) digabung.
- Bila Mitrashare belum tersedia, tool menjawab `tersedia: false`, bukan error.
- Statistik dan Alert `/mudik` khusus petugas internal (sesi staf djitm),
  tidak diambil nmcp.

## Trip planner (MOTIS)

`plan_trip` memanggil routing engine **MOTIS** (OSM + GTFS) yang berjalan di
https://gtmt.nginovasi.id — instance yang dikelola sendiri, dengan data GTFS
yang di-update manual. MOTIS mengembalikan perjalanan antar-moda lengkap
(jalan kaki, bus, kereta, pesawat + transitnya); nmcp meringkasnya jadi
durasi, jumlah transit, dan langkah per langkah (nama trayek, operator, jam
berangkat/tiba WIB) plus penanda **tercepat** dan **transit tersedikit**.

**Ranking (sejak v2.4.0).** Perjalanan duplikat (urutan mode+trayek+dari+ke
sama, jam beda) digabung: yang paling awal dipertahankan, jam lain (maks 3) di
`keberangkatan_lain`. Lalu diurutkan menurut
`skor = duration_min + 10 × transfers + jalan_m / 100` (seri: transit lebih
sedikit, jalan lebih pendek, durasi lebih singkat). Indeks 0 = `rekomendasi`,
berlabel "paling praktis"; lainnya "tercepat", "transit tersedikit", atau
"alternatif", masing-masing dengan `alasan` (mis. "44 menit, tanpa transit,
jalan 120 m"). Per leg ada `jarak_m` (`distance` MOTIS untuk jalan kaki,
selain itu panjang `legGeometry`); per perjalanan `jalan_m` dan `jalan_mnt`.

**Garis rute untuk peta (`rute_id`).** Tiap perjalanan hasil `plan_trip`
membawa `rute_id` (24 hex acak, `src/rute.rs`). Geometrinya (`legGeometry`
MOTIS, presisi 6) disimpan di memori 2 jam (maks 2000 rute) dan dilayani
`GET /rute/{id}` sebagai GeoJSON FeatureCollection: satu LineString per
segmen dengan `mode, rute, dari, ke, berangkat, tiba`; 404 bila tidak ada
atau kedaluwarsa. Dipakai djitm `/mudik` untuk tombol chat `[[rute:ID]]`.
ID acak dipakai karena asal perjalanan bisa berupa lokasi pengguna. Segmen
bus/kereta tanpa GTFS `shapes` hanya berisi titik halte (garis lurus).

Geocoding (nama tempat → titik) berlapis, supaya nama biasa tetap ketemu:
1. **MOTIS geocode** — kenal halte/stasiun + moda. Hasil bertipe STOP
   di-routing dengan stop ID; tempat/alamat OSM dikirim sebagai koordinat
   (MOTIS membalas 404 untuk ID OSM `node/…`).
2. **Photon** (Komoot) — cadangan, toleran typo, tanpa key.
3. **Nominatim** — cadangan terakhir (1 request/detik, User-Agent jelas).
Hasil yang sering dicari di-cache di memori.

**Harga belum tersedia:** GTFS di MOTIS saat ini tidak berisi data tarif,
jadi `fares` selalu null. Perjalanan diurutkan berdasarkan tercepat dan
transit tersedikit; harga ditandai belum ada datanya. Kalau GTFS Fares diisi,
`withFares=true` sudah dikirim dan harga akan muncul otomatis.

## Data komoditas (disembunyikan sejak v2.3.0)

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

## Data Kopdes (Koperasi Desa Merah Putih) (disembunyikan sejak v2.3.0)

- **83.308 titik se-Indonesia, 38 provinsi** — SIMKOPDES snapshot 13 Agustus
  2026 via mirror publik danylaksono kopdes-report (CC-BY-4.0), diperkaya
  titik gerai asli + data RMS; dataset yang sama dengan layer Kopdes di
  aplikasi KOMODITAS / NUSANTARA. Di repo datanya berupa
  `data/kopdes-points.json.b64` (base64 dari gzip — karena push hanya
  menerima file UTF-8); artefak deploy `data/kopdes-points.json.gz`
  (gzip langsung, di-SFTP ke VPS) dibaca lebih dulu bila ada.
- **Label kejujuran:** 82.268 titik bersumber "portal" = **posisi desa** dari
  SIMKOPDES, **bukan lokasi gerai**. Hanya **1.039 titik** yang merupakan
  lokasi gerai asli (`sumber_koordinat: "titik_gerai"`). Semua tool Kopdes
  mengembalikan `jenis_titik` ("Titik gerai asli" / "Posisi desa
  (SIMKOPDES)") beserta catatan ini.
- **427 titik bertanda `koordinat_meragukan=1`** (koordinat portal lebih dari
  25 km dari centroid desa Kemendagri-nya) — tool mengembalikan peringatan
  untuk baris tersebut.
- **Angka nasional:** 10.237 baris beromzet (total omzet
  Rp284.661.448.596), total transaksi 29.223.984.

## Posisi live bus (MitraDarat FMS)

`list_bus_services` / `list_bus_koridor` (`bus_routes`) / `get_live_buses` /
`get_live_akap` memakai endpoint `/api/bus/*` backend NUSANTARA (proxy
:8094). MCP tidak pernah memanggil FMS langsung dan tidak menangani
kredensial FMS (token JWT 2j24m di-refresh backend; hanya IP VPS backend
yang di-whitelist). **Koordinat sudah dikoreksi backend:** di API mentah
FMS, lat/lon bus BRT & Teman Bus tertukar — backend memperbaikinya, jadi
lat/lon di tool ini sudah benar. Hasil kosong ("Data Not Found") adalah
kondisi normal: tidak ada bus live di layanan/koridor itu saat itu.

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

Dibangun dengan **Rust** dan SDK MCP resmi [`rmcp`](https://github.com/modelcontextprotocol/rust-sdk) (Streamable HTTP stateless, balasan JSON, mendukung protokol sampai 2026-07-28). Sampai v1.7.3 server ini ditulis dalam TypeScript; keluaran v2.0.0 diuji sama persis dengan versi itu (lihat `parity/`). Skema dan deskripsi tool ada di `tools.json`.

## Jalan lokal

```bash
cargo build --release
target/release/nusantara-mcp   # jalankan dari root repo supaya folder data/ ditemukan
# → http://127.0.0.1:8096/mcp
```

Env: `PORT` (default 8096), `MCP_HOST` (default `127.0.0.1`; isi `0.0.0.0` kalau jalan di container dengan bridge network), `NUSANTARA_API_BASE` (default `http://127.0.0.1:8094`; di luar VPS isi `https://nusantara.i-o.my.id`), `NUSANTARA_CC_BASE` (default `https://djitm-platform.nginovasi.id/nusantara`), `NUSANTARA_MUDIK_BASE` (default `https://djitm-platform.nginovasi.id/mudik`).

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
git pull && cargo build --release
systemctl --user restart nusantara-mcp
```

Sekali saja saat pindah dari v1.x (Node) ke v2 (Rust): pasang Rust
(`curl https://sh.rustup.rs -sSf | sh`), salin unit baru lalu muat ulang:

```bash
cp nusantara-mcp.service ~/.config/systemd/user/
systemctl --user daemon-reload && systemctl --user restart nusantara-mcp
curl http://127.0.0.1:8096/health   # version harus "2.0.0"
```

Cloudflare Tunnel "uy": `nmcp.i-o.my.id → http://localhost:8096` (lihat `cf_add_mcp.js`, file lokal — tidak masuk repo karena berisi ID zone/tunnel).

## Batasan

- Data kapal/pesawat adalah posisi terakhir dari sumber gratis (bukan real-time detik-per-detik); sumber tidak resmi (MarineTraffic/FR24) bisa berubah sewaktu-waktu.
- `search_trains`/`get_train` memakai indeks ringkas (kode, nama, relasi, jam berangkat/tiba, jumlah pemberhentian) — jadwal per-stasiun lengkap belum diekspos.
- Pemakaian pribadi, non-komersial.

## Riwayat versi

- **v2.4.0** (2026-12-29) — ranking `plan_trip`: dedupe rute sama jam beda
  (`keberangkatan_lain`), data jalan kaki (`jarak_m`, `jalan_m`, `jalan_mnt`),
  urutan menurut skor deterministik + `rekomendasi`, `skor`, `label`, `alasan`.
  `fastest`/`fewest_transfers` mengikuti urutan baru. `fares_note` melarang
  baris tarif kosong.
- **v2.3.0** (2026-12-12) — 9 tool komoditas dan Kopdes disembunyikan
  (`server::HIDDEN`), kode dan data tetap ada. Tool aktif 35 → 26.
- **v2.2.0** (2026-12-12) — `plan_trip` memberi `rute_id` per perjalanan
  + endpoint `GET /rute/{id}` (GeoJSON garis rute, 2 jam) untuk peta
  `/mudik` djitm. `decode_polyline` pindah ke `geo.rs` dengan presisi.
  Perbaikan: tujuan berupa tempat OSM (mis. "Bandung") tidak lagi gagal
  404 karena ID OSM dikirim sebagai stop ID.

- **v2.1.0** (2026-12-12) — +2 tool Pantau Mudik (`mudik_jalur`,
  `mudik_titik`) dari `/mudik` djitm (env `NUSANTARA_MUDIK_BASE`). Tool
  `cc_*` memakai cookie sesi peta djitm (`nc_sesi`, `src/djitm.rs`):
  sejak proteksi endpoint djitm 11 Des 2026, v2.0.0 mendapat 401 untuk
  berita, cuaca, Geoportal, sumber data, dan panduan. Total 35 tool.
- **v2.0.0** (2026-12-11) — rewrite ke Rust (`rmcp`). 33 tool dengan keluaran
  sama persis dengan v1.7.3 (94 kasus uji, 0 beda); memori ~2x lebih hemat dan
  pencarian Kopdes jauh lebih cepat. Kode TypeScript dihapus.
- **v1.7.3** (2026-12-09) — `GET /health` menampilkan `version` (dibaca dari
  `package.json`, sama dengan versi handshake MCP).
- **v1.7.2** (2026-12-09) — deskripsi `cc_geoportal_layers` menyebut jalur
  kereta api (layer Relka baru di djitm; 12 layer).
- **v1.7.1** (2026-12-09) — deskripsi `cc_data_sources` tidak lagi menyebut
  jumlah sumber tetap (djitm kini 40 sumber, +VTMS Navidok).
- **v1.7.0** (2026-12-09) — +7 tool Command Center (`cc_news`, `cc_weather`,
  `cc_geoportal_layers`, `cc_geoportal_features`, `cc_data_sources`,
  `cc_oncall_network`, `cc_guide`) dari API module Nusantara djitm-platform
  (env `NUSANTARA_CC_BASE`). Total 33 tool.
- **v1.6.3** (2026-12-08) — `get_live_akap` (dan bus live lain) kini
  mengembalikan `jenis` + `jenis_label` bahasa sederhana (AKAP =
  angkutan penumpang antarkota antarprovinsi; Barang = angkutan barang
  bila FMS mengirimnya) dan `po`. Dump raw `lastPositionAKAP`
  2026-12-08 (1.485 bus, semuanya `jenis: "AKAP"`, keys hanya
  `jenis/plate_number/latitude/longitude/last_update/direct/speed`)
  membuktikan FMS tidak menyediakan nama PO/perusahaan/operator, jadi
  `po` selalu `null` dan catatan tool menyatakannya — PO tidak ditebak
  dari plat.
- **v1.6.2** (2026-12-08) — perbaiki tool bus non-AKAP: `list_bus_koridor`
  tanpa `code` kini mengagregasi koridor semua layanan (dulu error
  backend 400), `get_live_buses` dengan `code` tanpa `koridor`
  mengagregasi semua koridor layanan itu, dan tanpa `code`
  mengembalikan panduan + daftar kode yang tersedia (bukan error, bukan
  kosong menyesatkan). Kode KSPN/Perintis berbentuk kota
  (`MDN-Medan`, `BNA-Banda Aceh`); Metro Jabar Trans ditandai belum
  tersedia (FMS tidak memberi kodenya); bus live kini membawa `rute`.
- **v1.6.1** (2026-12-08) — `kopdes_summary` bisa difilter `provinsi`/`kabupaten`/`kecamatan` (rekap satu wilayah: total, beroperasi, total omzet + transaksi) supaya pertanyaan lanjutan per wilayah terjawab; tanpa filter tetap nasional seperti sebelumnya.
- **v1.6.0** (2026-12-08) — +4 tool Bus (`list_bus_services`, `list_bus_koridor` + alias `bus_routes`, `get_live_buses`, `get_live_akap`): posisi live bus MitraDarat FMS via backend NUSANTARA `/api/bus/*` (BRT Nusantara 17 layanan, Teman Bus 7, KSPN 15, Perintis 32, AKAP ~1.484 bus live); koordinat sudah dikoreksi backend (lat/lon BRT & Teman Bus tertukar di API mentah).
- **v1.5.0** (2026-12-08) — +3 tool Kopdes (`search_kopdes`, `kopdes_summary`, `kopdes_near`): 83.308 Koperasi Desa Merah Putih, SIMKOPDES snapshot 13 Agu 2026, dengan label kejujuran (titik portal = posisi desa, 1.039 titik gerai asli, 427 koordinat meragukan).
- **v1.4.0** (2026-12-07) — +`nearest_transit` (stasiun, halte MOTIS, pelabuhan, bandara + kendaraan live terdekat).

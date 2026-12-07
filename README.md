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
| `nusantara_status` | Status backend + jumlah data + URL aplikasi. |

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

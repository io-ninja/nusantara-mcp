/**
 * NUSANTARA MCP server — Streamable HTTP (stateless).
 *
 * v1.7.3: /health menampilkan version (dibaca dari package.json, sama dengan
 * versi handshake MCP).
 *
 * v1.7.2: deskripsi cc_geoportal_layers menyebut jalur kereta api (layer
 * Relka baru di djitm, 12 layer).
 *
 * v1.7.1: deskripsi cc_data_sources tanpa jumlah sumber tetap (djitm
 * menambah VTMS Navidok → 40 sumber).
 *
 * v1.7.0: +7 tool Command Center (cc_news, cc_weather, cc_geoportal_layers,
 * cc_geoportal_features, cc_data_sources, cc_oncall_network, cc_guide) —
 * data module Nusantara di djitm-platform (env NUSANTARA_CC_BASE) supaya
 * Asisten Nusantara bisa menjawab isi Command Center, bukan hanya feed live.
 *
 * v1.6.3: get_live_akap mengembalikan jenis/jenis_label/po per bus
 * (po null — FMS tidak menyediakan nama PO/perusahaan).
 *
 * v1.6.1: kopdes_summary bisa difilter provinsi/kabupaten/kecamatan
 * (rekap satu wilayah: total, beroperasi, total omzet + transaksi) supaya
 * pertanyaan lanjutan per wilayah bisa dijawab — sebelumnya hanya nasional.
 *
 * v1.6.0: +4 tool Bus (list_bus_services, list_bus_koridor / bus_routes,
 * get_live_buses, get_live_akap) — posisi live bus MitraDarat FMS via
 * backend NUSANTARA /api/bus/* (BRT Nusantara, Teman Bus, KSPN, Perintis,
 * AKAP). Koordinat sudah dikoreksi backend (lat/lon BRT & Teman Bus yang
 * tertukar di API mentah FMS sudah diperbaiki di hulu).
 *
 * v1.5.0: +3 tool Kopdes (search_kopdes, kopdes_summary, kopdes_near) —
 * 83.308 Koperasi Desa Merah Putih dari SIMKOPDES snapshot 13 Agu 2026.
 *
 * Mengekspos backend NUSANTARA (https://nusantara.i-o.my.id) sebagai MCP tools:
 * kapal, pesawat, pelabuhan, bandara (via proxy :8094) + pencarian kereta
 * (indeks lokal data/trains-index.json).
 *
 * Jalankan:
 *   npm install && npm run build && npm start
 *   → http://127.0.0.1:8096/mcp  (endpoint MCP; GET /health untuk cek hidup)
 *
 * Env:
 *   PORT (default 8096), NUSANTARA_API_BASE (default http://127.0.0.1:8094),
 *   NUSANTARA_CC_BASE (default https://djitm-platform.nginovasi.id/nusantara)
 *
 * Dibangun dengan TypeScript SDK v2 (@modelcontextprotocol/server +
 * @modelcontextprotocol/node), mengikuti contoh resmi Streamable HTTP stateless.
 */
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import { McpServer } from "@modelcontextprotocol/server";
import {
  hostHeaderValidation,
  NodeStreamableHTTPServerTransport,
} from "@modelcontextprotocol/node";
import * as z from "zod/v4";
import {
  getAirports,
  getHealth,
  getPlanes,
  getPorts,
  getShips,
  getTrain,
  loadTrains,
  parseBbox,
  searchTrains,
} from "./nusantara.js";
import { geocodeCandidates, planTrip } from "./motis.js";
import {
  commoditySummary,
  listPolyLayers,
  queryPolygons,
  searchDatasets,
  searchFishingPorts,
  searchFoodPrices,
  searchMinerals,
} from "./commodity.js";
import { ensureLiveFeed, getLiveTrain, getLiveTrains } from "./livetrains.js";
import { nearestTransit } from "./transit.js";
import { kopdesNear, kopdesSummary, searchKopdes } from "./kopdes.js";
import {
  getLiveAkap,
  getLiveBuses,
  listBusKoridor,
  listBusServices,
} from "./bus.js";
import {
  ccDataSources,
  ccGeoportalFeatures,
  ccGeoportalLayers,
  ccGuide,
  ccNews,
  ccOncall,
  ccWeather,
} from "./commandcenter.js";

// Satu sumber versi: package.json (selalu di ../package.json dari dist/server.js, juga di image Docker).
const VERSION: string = JSON.parse(
  readFileSync(new URL("../package.json", import.meta.url), "utf8"),
).version;

const PORT = process.env.PORT ? Number(process.env.PORT) : 8096;
// Bind address. Default 127.0.0.1 (loopback only — Cloudflare Tunnel is the
// only ingress). In Docker (bridge network) set MCP_HOST=0.0.0.0, otherwise
// published ports cannot reach the server.
const HOST = process.env.MCP_HOST ?? "127.0.0.1";
const PUBLIC_URL = "https://nmcp.i-o.my.id/mcp";

const BBOX_DESC =
  'Kotak area "S,W,N,E" (lintang min, bujur min, lintang max, bujur max). Seluruh Indonesia: "-11,95,6,141".';

function text(obj: unknown) {
  return {
    content: [{ type: "text" as const, text: JSON.stringify(obj, null, 2) }],
  };
}

function createMcpServer() {
  const server = new McpServer({
    name: "nusantara-mcp",
    version: VERSION,
  });

  server.registerTool(
    "get_ships",
    {
      description:
        "Kapal di suatu area (AIS gabungan: MarineTraffic + Open Waters + PELNI). Kembalikan maks 50 kapal + total.",
      inputSchema: z.object({
        bbox: z.string().describe(BBOX_DESC),
        zoom: z
          .number()
          .int()
          .min(3)
          .max(12)
          .optional()
          .describe("Zoom peta (default 6)."),
      }),
    },
    async ({ bbox, zoom }) => {
      const d = await getShips(parseBbox(bbox), zoom ?? 6);
      return text({
        total: d.total,
        truncated: d.truncated,
        sources: d.sources,
        ships: (d.ships ?? []).slice(0, 50).map((s: any) => ({
          id: s.id,
          name: s.name,
          lat: s.lat,
          lon: s.lon,
          sog_kn: s.sog,
          cog: s.cog,
          type: s.type,
          typeLabel: s.typeLabel,
          flag: s.flag,
          destination: s.dest,
          mmsi: s.mmsi,
          sources: s.sources,
        })),
      });
    },
  );

  server.registerTool(
    "get_planes",
    {
      description:
        "Pesawat di suatu area (ADS-B gabungan: Flightradar24 + OpenSky + adsb.fi + adsb.lol). Kembalikan maks 50 pesawat + total.",
      inputSchema: z.object({
        bbox: z.string().describe(BBOX_DESC),
      }),
    },
    async ({ bbox }) => {
      const d = await getPlanes(parseBbox(bbox));
      return text({
        total: d.total,
        sources: d.sources,
        planes: (d.planes ?? []).slice(0, 50).map((p: any) => ({
          hex: p.hex,
          callsign: p.callsign,
          flight: p.flight,
          reg: p.reg,
          type: p.type,
          lat: p.lat,
          lon: p.lon,
          alt_ft: p.alt_ft,
          gs_kt: p.gs_kt,
          track: p.track,
          origin: p.origin,
          destination: p.dest,
          on_ground: p.on_ground,
          sources: p.sources,
        })),
      });
    },
  );

  server.registerTool(
    "get_ports",
    {
      description:
        "Daftar 676 pelabuhan BMKG di Indonesia (nama + koordinat). Bisa disaring dengan nama.",
      inputSchema: z.object({
        query: z
          .string()
          .optional()
          .describe("Saring berdasarkan nama pelabuhan (sebagian, tidak peka huruf)."),
      }),
    },
    async ({ query }) => {
      const d = await getPorts();
      let ports = d.ports ?? [];
      if (query) {
        const q = query.toLowerCase();
        ports = ports.filter((p: any) => p.name.toLowerCase().includes(q));
      }
      return text({ total: ports.length, ports });
    },
  );

  server.registerTool(
    "get_airports",
    {
      description:
        "Daftar 82 bandara Indonesia (OurAirports, large + medium). Bisa disaring dengan nama/kota/kode IATA.",
      inputSchema: z.object({
        query: z
          .string()
          .optional()
          .describe("Saring berdasarkan nama/kota/kode IATA (sebagian, tidak peka huruf)."),
      }),
    },
    async ({ query }) => {
      const d = await getAirports();
      let airports = d.airports ?? [];
      if (query) {
        const q = query.toLowerCase();
        airports = airports.filter((a: any) =>
          [a.name, a.city, a.iata, a.icao].join(" ").toLowerCase().includes(q),
        );
      }
      return text({ total: airports.length, airports });
    },
  );

  server.registerTool(
    "search_trains",
    {
      description:
        "Cari kereta dari 3.700 jadwal GAPEKA (berdasarkan nama/kode/relasi/stasiun). Kembalikan maks 20 (atau sesuai limit).",
      inputSchema: z.object({
        query: z
          .string()
          .describe('Kata kunci, mis. "Argo", "KA 10", "Gambir", "BD". Kosongkan untuk semua (pakai limit).'),
        type: z
          .string()
          .optional()
          .describe("Jenis kereta: intercity, krl, local, freight, whoosh, dll."),
        limit: z.number().int().min(1).max(50).optional().describe("Default 20."),
      }),
    },
    async ({ query, type, limit }) => {
      const hits = searchTrains(query ?? "", type, limit ?? 20);
      return text({ total: hits.length, trains: hits });
    },
  );

  server.registerTool(
    "get_train",
    {
      description:
        "Detail satu kereta berdasarkan kodenya (mis. \"KA 10\", \"BK1\"): nama, relasi, stasiun awal/akhir, jam berangkat/tiba, jumlah pemberhentian.",
      inputSchema: z.object({
        code: z.string().describe('Kode kereta, mis. "KA 10".'),
      }),
    },
    async ({ code }) => {
      const t = getTrain(code);
      if (!t) return text({ found: false, code });
      return text({ found: true, train: t });
    },
  );

  server.registerTool(
    "plan_trip",
    {
      description:
        "Rencanakan perjalanan antar-moda dari satu tempat ke tempat lain lewat MOTIS (jalan kaki, bus, kereta, pesawat, dan kombinasinya). Terima nama tempat (mis. 'Semarang Poncol', 'Gambir'), koordinat 'lat,lon', atau stop ID. Kembalikan daftar perjalanan + yang tercepat dan yang transitnya paling sedikit. Harga belum tersedia (GTFS belum berisi tarif).",
      inputSchema: z.object({
        from: z
          .string()
          .describe("Tempat berangkat: nama tempat, 'lat,lon', atau stop ID."),
        to: z
          .string()
          .describe("Tempat tujuan: nama tempat, 'lat,lon', atau stop ID."),
        time: z
          .string()
          .optional()
          .describe(
            "Waktu berangkat ISO 8601, mis. '2026-12-08T07:00:00+07:00'. Kosong = sekarang.",
          ),
        numItineraries: z
          .number()
          .int()
          .min(1)
          .max(10)
          .optional()
          .describe("Jumlah pilihan perjalanan (default 5)."),
        maxTransfers: z
          .number()
          .int()
          .min(0)
          .optional()
          .describe("Batas transit (0 = langsung, tanpa ganti kendaraan)."),
      }),
    },
    async ({ from, to, time, numItineraries, maxTransfers }) => {
      const result = await planTrip({
        from,
        to,
        time,
        numItineraries: numItineraries ?? 5,
        maxTransfers,
      });
      return text(result);
    },
  );

  server.registerTool(
    "geocode_place",
    {
      description:
        "Cari tempat berdasarkan nama (stasiun, halte, alamat, landmark) dan kembalikan kandidat koordinatnya. Urutan sumber: MOTIS (kenal halte + moda) -> Photon -> Nominatim.",
      inputSchema: z.object({
        query: z.string().describe("Nama tempat, mis. 'Semarang Poncol'."),
        limit: z.number().int().min(1).max(10).optional().describe("Default 5."),
      }),
    },
    async ({ query, limit }) => {
      const candidates = await geocodeCandidates(query, limit ?? 5);
      return text({ total: candidates.length, candidates });
    },
  );

  server.registerTool(
    "search_food_prices",
    {
      description:
        "Harga pangan di 223 pasar Indonesia (WFP via HDX; data terakhir 2026-11-15 — harga selalu dikembalikan bersama tanggalnya). Cari berdasarkan nama pasar/provinsi/kabupaten, komoditas (beras, telur, gula, minyak, baput/bawang putih, bamer/bawang merah, cabai, rawit), atau pasar terdekat dari koordinat.",
      inputSchema: z.object({
        query: z.string().optional().describe("Nama pasar/provinsi/kabupaten (sebagian)."),
        commodity: z.string().optional().describe("Komoditas: beras, telur, gula, minyak, baput, bamer, cabai, rawit (alias 'bawang putih'/'bawang merah' diterima)."),
        lat: z.number().optional().describe("Lintang titik acuan (untuk pasar terdekat)."),
        lon: z.number().optional().describe("Bujur titik acuan."),
        radius_km: z.number().optional().describe("Batas jarak dari titik acuan (km)."),
        limit: z.number().int().min(1).max(50).optional().describe("Default 20."),
      }),
    },
    async ({ query, commodity, lat, lon, radius_km, limit }) => {
      return text({
        total: searchFoodPrices({ query, commodity, lat, lon, radius_km, limit: limit ?? 20 }).length,
        markets: searchFoodPrices({ query, commodity, lat, lon, radius_km, limit: limit ?? 20 }),
        note: "Harga dalam Rupiah per satuan WFP; tanggal harga tertera per komoditas (data terakhir 2026-11-15).",
      });
    },
  );

  server.registerTool(
    "search_minerals",
    {
      description:
        "Titik mineral logam di Indonesia (2.509 titik, BIG Satu Peta). Cari berdasarkan nama mineral (mis. 'Emas Primer', 'Nikel', 'Timah') atau lokasi.",
      inputSchema: z.object({
        query: z.string().optional().describe("Nama mineral/lokasi (sebagian)."),
        type: z.string().optional().describe("Jenis mineral persis, mis. 'Nikel'."),
        limit: z.number().int().min(1).max(50).optional().describe("Default 20."),
      }),
    },
    async ({ query, type, limit }) => {
      const hits = searchMinerals({ query, type, limit: limit ?? 20 });
      return text({ total: hits.length, minerals: hits });
    },
  );

  server.registerTool(
    "search_fishing_ports",
    {
      description:
        "Pelabuhan perikanan di Indonesia (538 titik, BIG Satu Peta). Cari berdasarkan nama/jenis/operator, atau saring berdasarkan status (Operasional, Tidak Beroperasional, Tahap Perencanaan).",
      inputSchema: z.object({
        query: z.string().optional().describe("Nama/jenis/operator (sebagian)."),
        status: z.string().optional().describe("Status: Operasional / Tidak Beroperasional / Tahap Perencanaan."),
        limit: z.number().int().min(1).max(50).optional().describe("Default 20."),
      }),
    },
    async ({ query, status, limit }) => {
      const hits = searchFishingPorts({ query, status, limit: limit ?? 20 });
      return text({ total: hits.length, ports: hits });
    },
  );

  server.registerTool(
    "search_commodity_datasets",
    {
      description:
        "Katalog 79 dataset komoditas Indonesia berkoordinat (riset dataset: BIG, Kementan, dll). Cari berdasarkan nama/komoditas/kategori/sumber, lengkap dengan link dataset + unduhan dan keterangan ada-tidaknya koordinat.",
      inputSchema: z.object({
        query: z.string().optional().describe("Kata kunci (nama/komoditas/sumber/cakupan)."),
        commodity: z.string().optional().describe("Komoditas, mis. 'sawit', 'padi'."),
        hasCoordinates: z.boolean().optional().describe("True = hanya yang ada koordinatnya."),
        limit: z.number().int().min(1).max(50).optional().describe("Default 20."),
      }),
    },
    async ({ query, commodity, hasCoordinates, limit }) => {
      const hits = searchDatasets({ query, commodity, hasCoordinates, limit: limit ?? 20 });
      return text({ total: hits.length, datasets: hits });
    },
  );

  server.registerTool(
    "commodity_polygons",
    {
      description:
        "Poligon komoditas di suatu area, diambil LIVE dari ArcGIS REST (BIG Satu Peta + Kementan Geoportal). Layer: sawit, pitti (perencanaan ruang perkebunan), iup (izin tambang), budidaya (perikanan budidaya), sawah (lahan baku sawah). Kembalikan jumlah fitur di area + sampel atribut (maks 20).",
      inputSchema: z.object({
        layer: z.string().describe("Layer: sawit | pitti | iup | budidaya | sawah."),
        bbox: z.string().describe('Kotak area "S,W,N,E". Kecilkan area untuk hasil cepat (mis. "-2,101,1,104").'),
        limit: z.number().int().min(1).max(20).optional().describe("Jumlah sampel fitur (default 10)."),
      }),
    },
    async ({ layer, bbox, limit }) => {
      return text(await queryPolygons({ layer, bbox, limit: limit ?? 10 }));
    },
  );

  server.registerTool(
    "get_live_trains",
    {
      description:
        "Posisi GPS LIVE kereta yang sedang melaporkan lokasi (WebSocket 168Railway, sama seperti SEPOOR). Kembalikan kereta yang posisinya masih segar (<10 menit) + nama/relasi dari jadwal GAPEKA bila cocok. Bisa disaring dengan nama/kode kereta.",
      inputSchema: z.object({
        query: z.string().optional().describe("Nama/kode kereta (sebagian), mis. 'Argo', 'KA 10'."),
        limit: z.number().int().min(1).max(50).optional().describe("Default 20."),
      }),
    },
    async ({ query, limit }) => {
      return text(getLiveTrains({ query, limit: limit ?? 20 }));
    },
  );

  server.registerTool(
    "get_live_train",
    {
      description:
        "Posisi GPS live satu kereta berdasarkan kodenya (mis. 'KA 10'). Kalau kereta tidak sedang melaporkan GPS, kembalikan found:false — cek jadwalnya di get_train.",
      inputSchema: z.object({
        code: z.string().describe('Kode kereta, mis. "KA 10".'),
      }),
    },
    async ({ code }) => {
      return text(getLiveTrain(code));
    },
  );

  server.registerTool(
    "commodity_summary",
    {
      description:
        "Ringkasan komoditas di satu tempat, sekali panggil: geocode nama tempat, lalu kumpulkan semua sumber dalam radius — poligon live ArcGIS (sawit, PITTI, IUP tambang, budidaya, sawah) + pasar & harga terdekat + mineral + pelabuhan perikanan. Titik disaring berdasarkan JARAK (bukan nama), jadi 'Semarang' di Halmahera tidak ikut saat menanyakan Semarang, Jawa Tengah.",
      inputSchema: z.object({
        place: z.string().describe("Nama tempat, mis. 'Indramayu', 'Semarang'."),
        radius_km: z.number().min(1).max(100).optional().describe("Radius pencarian (default 25 km)."),
      }),
    },
    async ({ place, radius_km }) => {
      return text(await commoditySummary({ place, radius_km: radius_km ?? 25 }));
    },
  );

  server.registerTool(
    "search_kopdes",
    {
      description:
        "Cari Koperasi Desa/Kelurahan Merah Putih (83.308 titik se-Indonesia, SIMKOPDES snapshot 13 Agustus 2026) berdasarkan nama kopdes/desa/kecamatan/kabupaten/provinsi. CATATAN KEJUJURAN: sebagian besar titik menunjukkan POSISI DESA dari SIMKOPDES, bukan lokasi gerai — hanya 1.039 titik yang merupakan lokasi gerai asli (jenis_titik 'Titik gerai asli'); 427 titik bertanda koordinat_meragukan=1 (koordinat kemungkinan salah tempat).",
      inputSchema: z.object({
        query: z
          .string()
          .describe('Kata kunci, mis. "Marengmang", "Sukajaya", "Kalijati".'),
        provinsi: z
          .string()
          .optional()
          .describe('Saring provinsi persis, mis. "Jawa Barat".'),
        gerai_only: z
          .boolean()
          .optional()
          .describe("True = hanya titik gerai asli (1.039 titik)."),
        min_omzet: z
          .number()
          .min(0)
          .optional()
          .describe("Omzet minimum (Rupiah), mis. 1000000."),
        limit: z.number().int().min(1).max(30).optional().describe("Default 10, maks 30."),
      }),
    },
    async ({ query, provinsi, gerai_only, min_omzet, limit }) => {
      return text(
        searchKopdes({ query, provinsi, gerai_only, min_omzet, limit: limit ?? 10 }),
      );
    },
  );

  server.registerTool(
    "kopdes_summary",
    {
      description:
        "Ringkasan Koperasi Desa Merah Putih: total titik, jumlah titik gerai asli vs posisi desa, jumlah beroperasi, total omzet + transaksi, dan jumlah koordinat meragukan. Tanpa parameter = nasional (83.308 titik, 38 provinsi). Isi kabupaten/kecamatan/provinsi untuk rekap satu wilayah — WAJIB dipakai saat pertanyaan lanjutan membahas satu wilayah (mis. 'dan berapa yang beroperasi di Indramayu?'). Data SIMKOPDES snapshot 13 Agustus 2026 — titik portal = posisi desa, bukan lokasi gerai; status operasional kosong berarti tidak tercatat, bukan berarti tidak beroperasi.",
      inputSchema: z.object({
        provinsi: z.string().optional().describe("Nama provinsi, mis. 'Jawa Barat'."),
        kabupaten: z.string().optional().describe("Nama kabupaten/kota, mis. 'Kabupaten Indramayu'."),
        kecamatan: z.string().optional().describe("Nama kecamatan, mis. 'Kalijati'."),
      }),
    },
    async ({ provinsi, kabupaten, kecamatan }) => {
      return text(kopdesSummary({ provinsi, kabupaten, kecamatan }));
    },
  );

  server.registerTool(
    "kopdes_near",
    {
      description:
        "Koperasi Desa Merah Putih terdekat dari satu koordinat (jarak haversine, diurutkan terdekat dulu). CATATAN KEJUJURAN: titik menunjukkan posisi desa dari SIMKOPDES (snapshot 13 Agustus 2026), bukan lokasi gerai — hanya titik ber-jenis 'Titik gerai asli' yang merupakan lokasi gerai; waspadai koordinat_meragukan=1.",
      inputSchema: z.object({
        lat: z.number().min(-11).max(6).describe("Lintang, mis. -6.55."),
        lon: z.number().min(95).max(141).describe("Bujur, mis. 107.75."),
        radius_km: z
          .number()
          .min(1)
          .max(200)
          .optional()
          .describe("Radius pencarian (default 25 km, maks 200 km)."),
        limit: z.number().int().min(1).max(30).optional().describe("Default 10, maks 30."),
      }),
    },
    async ({ lat, lon, radius_km, limit }) => {
      return text(kopdesNear({ lat, lon, radius_km: radius_km ?? 25, limit: limit ?? 10 }));
    },
  );

  server.registerTool(
    "nearest_transit",
    {
      description:
        "Moda & transit terdekat di satu tempat, sekali panggil: stasiun kereta terdekat (995 stasiun), halte MOTIS per moda (bus, kereta, pesawat, ...), pelabuhan & bandara terdekat, plus kendaraan live yang sedang berada di sekitar (kereta GPS, kapal, pesawat).",
      inputSchema: z.object({
        place: z.string().describe("Nama tempat, mis. 'Semarang', atau 'lat,lon'."),
        radius_km: z.number().min(1).max(100).optional().describe("Radius pencarian (default 10 km)."),
      }),
    },
    async ({ place, radius_km }) => {
      return text(await nearestTransit({ place, radius_km: radius_km ?? 10 }));
    },
  );

  server.registerTool(
    "list_bus_services",
    {
      description:
        "Daftar 5 layanan bus live dari MitraDarat FMS (BRT Nusantara 17 layanan, Teman Bus 7, KSPN 15, Perintis 32, AKAP) beserta layanan/koridornya. Pakai ini dulu sebelum menanyakan koridor atau posisi live bus.",
      inputSchema: z.object({}),
    },
    async () => {
      return text(await listBusServices());
    },
  );

  const busKoridorSchema = z.object({
    service: z
      .enum(["brt", "tbs", "kspn", "perintis"])
      .describe("Layanan: brt (BRT Nusantara), tbs (Teman Bus), kspn (KSPN), perintis (Perintis)."),
    code: z
      .string()
      .optional()
      .describe('Kode layanan, mis. "TSMG" (BRT Trans Semarang), "TBBS" (Teman Bus). Kosong = semua koridor layanan itu.'),
  });

  const busKoridorHandler = async ({ service, code }: { service: "brt" | "tbs" | "kspn" | "perintis"; code?: string }) => {
    return text(await listBusKoridor({ service, code }));
  };

  server.registerTool(
    "list_bus_koridor",
    {
      description:
        "Daftar koridor (rute) satu layanan bus: nama koridor, rute asal–tujuan, jam operasional. Isi code untuk satu layanan (mis. TSMG, TBBS, MDN-Medan), kosongkan untuk agregasi semua koridor layanan itu per layanan.",
      inputSchema: busKoridorSchema,
    },
    busKoridorHandler,
  );

  server.registerTool(
    "bus_routes",
    {
      description:
        "Alias dari list_bus_koridor: daftar koridor (rute) satu layanan bus (BRT Nusantara, Teman Bus, KSPN, Perintis).",
      inputSchema: busKoridorSchema,
    },
    busKoridorHandler,
  );

  server.registerTool(
    "get_live_buses",
    {
      description:
        "Posisi GPS LIVE bus non-AKAP (BRT Nusantara, Teman Bus, KSPN, Perintis) dari MitraDarat FMS. Isi code+koridor untuk satu koridor (mis. code TSMG koridor 1; KSPN code MDN-Medan), atau code saja untuk semua koridor layanan itu. Tanpa code tidak ada data semua-bus di FMS — tool mengembalikan panduan + daftar kode, bukan error. Kembalikan maks 50 bus + total. Bila tidak ada bus live, daftar kosong itu normal (KSPN/Perintis hampir selalu kosong), bukan error. Koordinat sudah dikoreksi backend.",
      inputSchema: z.object({
        service: z
          .enum(["brt", "tbs", "kspn", "perintis"])
          .describe("Layanan: brt, tbs, kspn, perintis."),
        code: z
          .string()
          .optional()
          .describe('Kode layanan, mis. "TSMG" (BRT), "TBBS" (Teman Bus), "MDN-Medan" (KSPN), "BNA-Banda Aceh" (Perintis). Kosong = panduan memilih code.'),
        koridor: z
          .string()
          .optional()
          .describe('Kode koridor, mis. "1" atau "ID-SU-K01".'),
        limit: z.number().int().min(1).max(50).optional().describe("Default 50."),
      }),
    },
    async ({ service, code, koridor, limit }) => {
      return text(await getLiveBuses({ service, code, koridor, limit: limit ?? 50 }));
    },
  );

  server.registerTool(
    "get_live_akap",
    {
      description:
        "Posisi GPS LIVE bus AKAP (antar kota antar provinsi) se-Indonesia dari MitraDarat FMS — sekitar 1.400+ bus saat jam sibuk. Bisa disaring bbox dan/atau plat/nomor/jenis bus. Setiap bus berisi jenis + jenis_label (AKAP/barang sesuai data FMS) dan po (null: FMS tidak menyediakan nama PO/perusahaan). Kembalikan maks 50 bus + total. Koordinat sudah benar (tidak tertukar).",
      inputSchema: z.object({
        bbox: z.string().optional().describe(BBOX_DESC),
        q: z
          .string()
          .optional()
          .describe('Saring plat/nomor/jenis bus, mis. "B 7298 FAB", "7298", atau "AKAP".'),
        limit: z.number().int().min(1).max(50).optional().describe("Default 50."),
      }),
    },
    async ({ bbox, q, limit }) => {
      return text(await getLiveAkap({ bbox, q, limit: limit ?? 50 }));
    },
  );

  server.registerTool(
    "nusantara_status",
    {
      description:
        "Status backend NUSANTARA: apakah proxy kapal/pesawat hidup, jumlah pelabuhan/bandara/kereta yang tersedia, dan URL aplikasi.",
      inputSchema: z.object({}),
    },
    async () => {
      const health = await getHealth().catch((e: any) => ({ ok: false, error: String(e) }));
      return text({
        backend_ok: (health as any).ok === true,
        backend: health,
        ports_total: 676,
        airports_total: 82,
        trains_total: loadTrains().length,
        bus_services: ["brt", "tbs", "kspn", "perintis", "akap"],
        app: "https://nusantara.i-o.my.id",
        mcp: PUBLIC_URL,
      });
    },
  );

  // ---- Command Center (djitm-platform /nusantara/api/*) ----
  server.registerTool(
    "cc_news",
    {
      description:
        "Berita transportasi/logistik dari Nusantara Command Center (23 feed: RSS resmi Kemenhub/BMKG, media, Google News). Saring per kategori atau kata kunci. Kembalikan judul, sumber, waktu terbit, ringkasan, link.",
      inputSchema: z.object({
        kategori: z
          .enum(["laut", "udara", "kereta", "darat", "perkotaan", "logistik", "multimoda", "kebijakan", "pangan", "cuaca", "keselamatan"])
          .optional()
          .describe("Kategori berita."),
        q: z.string().max(80).optional().describe("Kata kunci di judul/ringkasan."),
        limit: z.number().int().min(1).max(30).optional().describe("Default 10."),
      }),
    },
    async (a) => text(await ccNews(a)),
  );

  server.registerTool(
    "cc_weather",
    {
      description:
        "Cuaca saat ini (model Open-Meteo, bukan peringatan resmi BMKG) di satu koordinat: kondisi, suhu, kelembapan, hujan, angin. Untuk nama tempat, cari koordinatnya dulu (mis. geocode_place, get_ports, get_airports).",
      inputSchema: z.object({
        lat: z.number().min(-15).max(10),
        lon: z.number().min(90).max(145),
      }),
    },
    async ({ lat, lon }) => text(await ccWeather(lat, lon)),
  );

  server.registerTool(
    "cc_geoportal_layers",
    {
      description:
        "Katalog layer Geoportal Command Center (GeoPackage Kemenhub): bandara, ruang udara, alur pelayaran, pelabuhan laut/SDP, sarana bantu navigasi, jalur kereta api, stasiun kereta, terminal bus/barang/khusus, beserta jumlah fiturnya.",
      inputSchema: z.object({}),
    },
    async () => text(await ccGeoportalLayers()),
  );

  server.registerTool(
    "cc_geoportal_features",
    {
      description:
        "Fitur satu layer Geoportal di dalam bbox: jumlah + atribut (nama, kode, wilayah, operator, status) + koordinat titik. Layer boleh id atau sebagian nama (mis. \"pelabuhan laut\", \"terminal bus\").",
      inputSchema: z.object({
        layer: z.string().min(2).describe("Id layer atau sebagian namanya."),
        bbox: z.string().describe(BBOX_DESC + " Batasi ke wilayah yang ditanya; area luas bisa terpotong."),
        limit: z.number().int().min(1).max(50).optional().describe("Default 20."),
      }),
    },
    async ({ layer, bbox, limit }) => text(await ccGeoportalFeatures(layer, parseBbox(bbox), limit ?? 20)),
  );

  server.registerTool(
    "cc_data_sources",
    {
      description:
        "Status semua sumber data Command Center (kapal, pesawat, bus, cuaca, komoditas, berita, dll.): interval polling, TTL cache, waktu sukses terakhir (null = belum/gagal), URL; tanpa q juga daftar referensi/atribusi (peta dasar, pustaka, dataset).",
      inputSchema: z.object({
        q: z.string().max(60).optional().describe("Saring id/label, mis. \"kapal\", \"bus\", \"bmkg\"."),
      }),
    },
    async ({ q }) => text(await ccDataSources(q)),
  );

  server.registerTool(
    "cc_oncall_network",
    {
      description:
        "On Call · Jaringan Distribusi (snapshot publik): jumlah dan daftar titik komoditas, permintaan angkutan, armada/kapal yang ditawarkan, serta pilihan tipe titik/kapal. Kontak tidak pernah ikut.",
      inputSchema: z.object({}),
    },
    async () => text(await ccOncall()),
  );

  server.registerTool(
    "cc_guide",
    {
      description:
        "Panduan Command Center: halaman, moda, status kendaraan, aturan kesegaran data + ambang per moda, definisi metrik KPI, kategori komoditas, arti data simulasi, sumber nyata, dan cara memakai fitur (pencarian, filter, layer, radius, kartu_detail, playback, tiga_d, cuaca, geoportal, pratinjau_peran, tema, chat).",
      inputSchema: z.object({
        topik: z.string().max(40).optional().describe("Kunci topik, mis. \"metrik\", \"kesegaran\", \"playback\". Kosong = semua."),
      }),
    },
    async ({ topik }) => text(await ccGuide(topik)),
  );

  return server;
}

const validateHost = hostHeaderValidation([
  "nmcp.i-o.my.id",
  "localhost",
  "localhost:8096",
  "127.0.0.1",
  "127.0.0.1:8096",
]);

const httpServer = createServer(async (req, res) => {
  if (req.url === "/health" && req.method === "GET") {
    res.writeHead(200, { "Content-Type": "application/json" });
    res.end(
      JSON.stringify({
        ok: true,
        mcp: "nusantara-mcp",
        version: VERSION,
        endpoint: "/mcp",
        tools: [
          "get_ships",
          "get_planes",
          "get_ports",
          "get_airports",
          "search_trains",
          "get_train",
          "plan_trip",
          "geocode_place",
          "search_food_prices",
          "search_minerals",
          "search_fishing_ports",
          "search_commodity_datasets",
          "commodity_polygons",
          "commodity_summary",
          "search_kopdes",
          "kopdes_summary",
          "kopdes_near",
          "get_live_trains",
          "get_live_train",
          "nearest_transit",
          "list_bus_services",
          "list_bus_koridor",
          "bus_routes",
          "get_live_buses",
          "get_live_akap",
          "nusantara_status",
          "cc_news",
          "cc_weather",
          "cc_geoportal_layers",
          "cc_geoportal_features",
          "cc_data_sources",
          "cc_oncall_network",
          "cc_guide",
        ],
      }),
    );
    return;
  }
  if (req.url === "/mcp") {
    // Tolak Host di luar daftar (perlindungan DNS rebinding). Loopback-only:
    // yang bisa mencapai server ini hanyalah Cloudflare Tunnel + localhost.
    if (!validateHost(req, res)) return;
    const server = createMcpServer();
    const transport = new NodeStreamableHTTPServerTransport({
      sessionIdGenerator: undefined,
      enableJsonResponse: true,
    });
    try {
      await server.connect(transport);
      await transport.handleRequest(req, res);
    } catch (e) {
      if (!res.headersSent) {
        res.writeHead(500, { "Content-Type": "application/json" });
        res.end(JSON.stringify({ error: String(e) }));
      }
    }
    return;
  }
  res.writeHead(404, { "Content-Type": "application/json" });
  res.end(JSON.stringify({ error: "not found", mcp: "/mcp", health: "/health" }));
});

httpServer.listen(PORT, HOST, () => {
  console.log(`nusantara-mcp: http://${HOST}:${PORT}/mcp`);
  console.log(`health: http://${HOST}:${PORT}/health`);
  // Panaskan cache GPS kereta sejak awal, supaya query pertama setelah
  // restart tidak mendapati cache kosong (koneksi WS malas di tool).
  ensureLiveFeed();
});

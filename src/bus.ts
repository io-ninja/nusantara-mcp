/**
 * Posisi LIVE bus (MitraDarat FMS via backend NUSANTARA).
 *
 * MCP ini TIDAK PERNAH memanggil FMS langsung dan tidak pernah menangani
 * kredensial FMS: token JWT FMS (masa berlaku 2j24m) di-refresh oleh
 * backend, dan hanya IP VPS backend yang di-whitelist. Semua data diambil
 * dari backend NUSANTARA (proxy :8094) — endpoint /api/bus/*:
 *   - GET /api/bus/services — 5 layanan (BRT Nusantara, Teman Bus, KSPN,
 *     Perintis, AKAP) beserta daftar layanan/koridornya.
 *   - GET /api/bus/koridor?service=brt|tbs|kspn|perintis&code=... — koridor
 *     satu layanan (atau semua koridor bila tanpa code).
 *   - GET /api/bus/live?service=...&code=...&koridor=... — posisi live bus
 *     di satu koridor.
 *   - GET /api/bus/akap — posisi live bus AKAP se-Indonesia (opsional
 *     bbox + filter plat/nomor).
 *
 * PENTING — koordinat: di API mentah FMS, field latitude/longitude bus
 * BRT & Teman Bus TERTUKAR (lat berisi bujur, lon berisi lintang).
 * KSPN & AKAP mentahnya sudah benar (terverifikasi live 2026-12-08:
 * KSPN Manado CAB031 lat 1.532, lon 124.916). Backend mengoreksi
 * berdasarkan rentang koordinat Indonesia, jadi lat/lon di sini sudah
 * benar untuk semua layanan — jangan di-swap lagi di MCP.
 *
 * Parameter: backend mewajibkan code+koridor untuk posisi live satu
 * koridor. Tool ini TIDAK meneruskan panggilan kurang parameter ke
 * backend (dulu menghasilkan error 400 "backend 400 untuk
 * /api/bus/live?service=brt"): list_bus_koridor tanpa code mengagregasi
 * semua layanan, get_live_buses dengan code tanpa koridor mengagregasi
 * semua koridor layanan itu, dan tanpa code mengembalikan panduan
 * memilih code (bukan error, bukan daftar kosong yang menyesatkan).
 *
 * "Data Not Found" / hasil kosong adalah kondisi normal: tidak ada bus
 * yang sedang live di layanan/koridor itu saat ini. Kembalikan daftar
 * kosong + catatan ramah, BUKAN error.
 */
import { getJson } from "./nusantara.js";

export type BusService = "brt" | "tbs" | "kspn" | "perintis";

export const BUS_SERVICES: Record<BusService, string> = {
  brt: "BRT Nusantara",
  tbs: "Teman Bus",
  kspn: "KSPN",
  perintis: "Perintis",
};

function asArray(d: any): any[] {
  if (Array.isArray(d)) return d;
  if (d && Array.isArray(d.buses)) return d.buses;
  if (d && Array.isArray(d.positions)) return d.positions;
  if (d && Array.isArray(d.data)) return d.data;
  if (d && Array.isArray(d.items)) return d.items;
  if (d && Array.isArray(d.results)) return d.results;
  return [];
}

export interface LiveBus {
  id: string | null;
  bus: string | null;
  plate: string | null;
  service: string | null;
  layanan: string | null;
  koridor: string | null;
  rute: string | null;
  jenis: string | null;
  jenis_label: string | null;
  po: string | null;
  lat: number | null;
  lon: number | null;
  speed_kmh: number | null;
  heading: number | null;
  last_update: string | null;
}

function toNum(v: any): number | null {
  if (v == null || v === "") return null;
  const n = Number(v);
  return Number.isFinite(n) ? n : null;
}

function normBus(b: any): LiveBus {
  return {
    id: b.id ?? b.bus_id ?? null,
    bus: b.bus ?? b.label ?? b.name ?? null,
    plate: b.plate ?? b.plate_number ?? b.nomor_kendaraan ?? null,
    service: b.service ?? b.layanan_nama ?? null,
    layanan: b.layanan ?? b.layanan_code ?? b.code ?? null,
    koridor: b.koridor ?? b.koridor_code ?? null,
    rute: b.rute ?? b.route ?? b.origin_toward ?? null,
    jenis: b.jenis ?? null,
    jenis_label: b.jenis_label ?? b.jenis ?? null,
    po: b.po ?? b.nama_po ?? b.perusahaan ?? b.nama_perusahaan ?? b.perusahaan_otobus ?? b.operator ?? b.company ?? b.company_name ?? null,
    lat: toNum(b.lat ?? b.latitude),
    lon: toNum(b.lon ?? b.longitude),
    speed_kmh: toNum(b.speed ?? b.speed_kmh),
    heading: toNum(b.heading ?? b.direct ?? b.cog),
    last_update: b.last_update ?? b.updated_at ?? null,
  };
}

export async function listBusServices() {
  const d = await getJson("/api/bus/services");
  const services = d.services ?? asArray(d);
  const unavailable: string[] = [];
  for (const svc of Array.isArray(services) ? services : []) {
    for (const lay of svc.layanan ?? []) {
      if (lay.available === false || !lay.code) unavailable.push(lay.name);
    }
  }
  return {
    services,
    note:
      "Layanan bus dari MitraDarat FMS (via backend NUSANTARA): BRT Nusantara, Teman Bus, KSPN, Perintis, AKAP. " +
      "Kode layanan KSPN/Perintis berbentuk kota, mis. MDN-Medan, BNA-Banda Aceh." +
      (unavailable.length
        ? ` Belum bisa dipilih karena FMS tidak memberi kodenya: ${unavailable.join(", ")}.`
        : ""),
  };
}

async function layananOf(service: BusService) {
  const d = await getJson("/api/bus/services");
  const svc = (d.services ?? []).find((x: any) => x.service === service);
  return (svc?.layanan ?? []) as any[];
}

export async function listBusKoridor(opts: {
  service: BusService;
  code?: string;
}) {
  if (!opts.code) {
    // Semua koridor layanan ini: agregasi per layanan (backend
    // mewajibkan code, daftar koridor di-cache backend 1 jam).
    const layanan = await layananOf(opts.service);
    const perLayanan = [];
    let total = 0;
    for (const lay of layanan) {
      if (!lay.code) {
        perLayanan.push({
          code: null, name: lay.name, city: lay.city ?? null,
          koridor_count_claimed: lay.koridor_count ?? null, total: 0,
          koridor: [],
          note: "Kode layanan tidak tersedia dari FMS, koridornya tidak bisa diambil.",
        });
        continue;
      }
      const one: any = await listBusKoridor({ service: opts.service, code: lay.code });
      total += one.total;
      perLayanan.push({
        code: lay.code, name: lay.name, city: lay.city ?? null,
        koridor_count_claimed: lay.koridor_count ?? null,
        total: one.total, koridor: one.koridor,
      });
    }
    return {
      service: opts.service,
      service_name: BUS_SERVICES[opts.service],
      code: null,
      total,
      layanan: perLayanan,
      note: "total = koridor yang benar-benar dikembalikan FMS; koridor_count_claimed = klaim jumlah koridor di daftar layanan FMS (untuk KSPN/Perintis klaimnya jauh lebih besar daripada yang dikembalikan endpoint koridor).",
    };
  }
  const qs = new URLSearchParams({ service: opts.service, code: opts.code });
  const d = await getJson(`/api/bus/koridor?${qs.toString()}`);
  const koridor = d.koridor ?? asArray(d);
  return {
    service: opts.service,
    service_name: BUS_SERVICES[opts.service],
    code: opts.code,
    total: koridor.length,
    koridor,
    note:
      koridor.length === 0
        ? "FMS tidak mengembalikan koridor untuk layanan ini saat ini (bukan berarti layanannya tidak ada — cek koridor_count di list_bus_services)."
        : undefined,
  };
}

export async function getLiveBuses(opts: {
  service: BusService;
  code?: string;
  koridor?: string;
  limit?: number;
}) {
  const limit = Math.max(1, Math.min(opts.limit ?? 50, 50));
  if (!opts.code) {
    // Backend mewajibkan code+koridor; jangan teruskan panggilan kurang
    // parameter (dulu: error 400). Kembalikan panduan + kode yang ada.
    const layanan = await layananOf(opts.service);
    return {
      service: opts.service,
      service_name: BUS_SERVICES[opts.service],
      code: null,
      koridor: opts.koridor ?? null,
      total: 0,
      buses: [],
      note:
        "Butuh code layanan (dan koridor) untuk posisi live non-AKAP — FMS tidak punya endpoint semua bus untuk layanan ini. " +
        "Panggil list_bus_services / list_bus_koridor dulu, lalu get_live_buses dengan code+koridor, " +
        "atau code saja untuk semua koridor layanan itu.",
      available_codes: layanan.filter((l: any) => l.code).map((l: any) => l.code),
    };
  }
  if (!opts.koridor) {
    // Semua koridor satu layanan: agregasi (bounded, maks ~21 koridor).
    const kor: any = await listBusKoridor({ service: opts.service, code: opts.code });
    const all: LiveBus[] = [];
    const perKoridor = [];
    for (const k of kor.koridor ?? []) {
      const one: any = await getLiveBuses({
        service: opts.service, code: opts.code, koridor: String(k.koridor), limit: 50,
      });
      perKoridor.push({ koridor: String(k.koridor), rute: k.rute ?? null, total: one.total });
      all.push(...one.buses);
    }
    return {
      service: opts.service,
      service_name: BUS_SERVICES[opts.service],
      code: opts.code,
      koridor: null,
      total: all.length,
      returned: Math.min(all.length, limit),
      per_koridor: perKoridor,
      buses: all.slice(0, limit),
      note:
        all.length === 0
          ? "Tidak ada bus yang sedang live di layanan ini saat ini (Data Not Found dari FMS — normal bila tidak ada bus beroperasi; KSPN/Perintis memang hampir selalu kosong)."
          : "Posisi GPS live semua koridor layanan ini dari MitraDarat FMS (via backend NUSANTARA); koordinat sudah dikoreksi backend.",
    };
  }
  const qs = new URLSearchParams({
    service: opts.service, code: opts.code, koridor: opts.koridor,
  });
  const d = await getJson(`/api/bus/live?${qs.toString()}`);
  const all = asArray(d).map(normBus);
  return {
    service: opts.service,
    service_name: BUS_SERVICES[opts.service],
    code: opts.code,
    koridor: opts.koridor,
    total: all.length,
    buses: all.slice(0, limit),
    note:
      all.length === 0
        ? "Tidak ada bus yang sedang live di layanan/koridor ini saat ini (Data Not Found dari FMS — normal bila tidak ada bus beroperasi)."
        : "Posisi GPS live dari MitraDarat FMS (via backend NUSANTARA); koordinat sudah dikoreksi backend (lat/lon BRT & Teman Bus yang tertukar di API mentah sudah diperbaiki; KSPN mentahnya sudah benar).",
  };
}

export async function getLiveAkap(opts: {
  bbox?: string;
  q?: string;
  limit?: number;
}) {
  const qs = new URLSearchParams();
  if (opts.bbox) qs.set("bbox", opts.bbox);
  if (opts.q) qs.set("q", opts.q);
  const d = await getJson(`/api/bus/akap?${qs.toString()}`);
  const allRaw = asArray(d);
  const q = (opts.q ?? "").trim().toLowerCase();
  const filtered = q
    ? allRaw.filter((b: any) =>
        [b.plate ?? b.plate_number ?? "", b.bus ?? b.label ?? "", b.jenis ?? "", b.jenis_label ?? "", b.po ?? ""]
          .join(" ")
          .toLowerCase()
          .includes(q),
      )
    : allRaw;
  const all = filtered.map(normBus);
  const limit = Math.max(1, Math.min(opts.limit ?? 50, 50));
  return {
    service: "akap",
    service_name: "Bus AKAP",
    total: all.length,
    returned: Math.min(all.length, limit),
    buses: all.slice(0, limit),
    note:
      all.length === 0
        ? "Tidak ada bus AKAP yang sedang live (atau tidak ada yang cocok dengan filter) saat ini."
        : "Posisi GPS live bus AKAP dari MitraDarat FMS (via backend NUSANTARA). Setiap bus membawa jenis + jenis_label (mis. AKAP = angkutan penumpang antarkota antarprovinsi; Barang = angkutan barang bila FMS mengirimnya). Field po selalu null saat ini: dump raw lastPositionAKAP 2026-12-08 hanya berisi jenis/plate_number/latitude/longitude/last_update/direct/speed, tidak ada nama PO/perusahaan/operator dari FMS — jangan menebak PO dari plat.",
  };
}

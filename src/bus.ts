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
 * Backend sudah mengoreksinya, jadi lat/lon di sini sudah benar — jangan
 * di-swap lagi di MCP.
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
    lat: toNum(b.lat ?? b.latitude),
    lon: toNum(b.lon ?? b.longitude),
    speed_kmh: toNum(b.speed ?? b.speed_kmh),
    heading: toNum(b.heading ?? b.direct ?? b.cog),
    last_update: b.last_update ?? b.updated_at ?? null,
  };
}

export async function listBusServices() {
  const d = await getJson("/api/bus/services");
  const services = asArray(d);
  return {
    services:
      services.length > 0
        ? services
        : (d.services ?? d),
    note: "Layanan bus dari MitraDarat FMS (via backend NUSANTARA): BRT Nusantara, Teman Bus, KSPN, Perintis, AKAP.",
  };
}

export async function listBusKoridor(opts: {
  service: BusService;
  code?: string;
}) {
  const qs = new URLSearchParams({ service: opts.service });
  if (opts.code) qs.set("code", opts.code);
  const d = await getJson(`/api/bus/koridor?${qs.toString()}`);
  const koridor = asArray(d);
  return {
    service: opts.service,
    service_name: BUS_SERVICES[opts.service],
    code: opts.code ?? null,
    total: koridor.length,
    koridor:
      koridor.length > 0
        ? koridor
        : (d.koridor ?? d),
  };
}

export async function getLiveBuses(opts: {
  service: BusService;
  code?: string;
  koridor?: string;
  limit?: number;
}) {
  const qs = new URLSearchParams({ service: opts.service });
  if (opts.code) qs.set("code", opts.code);
  if (opts.koridor) qs.set("koridor", opts.koridor);
  const d = await getJson(`/api/bus/live?${qs.toString()}`);
  const all = asArray(d).map(normBus);
  const limit = Math.max(1, Math.min(opts.limit ?? 50, 50));
  return {
    service: opts.service,
    service_name: BUS_SERVICES[opts.service],
    code: opts.code ?? null,
    koridor: opts.koridor ?? null,
    total: all.length,
    buses: all.slice(0, limit),
    note:
      all.length === 0
        ? "Tidak ada bus yang sedang live di layanan/koridor ini saat ini (Data Not Found dari FMS — normal bila tidak ada bus beroperasi)."
        : "Posisi GPS live dari MitraDarat FMS (via backend NUSANTARA); koordinat sudah dikoreksi backend (lat/lon BRT & Teman Bus yang tertukar di API mentah sudah diperbaiki).",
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
        [b.plate ?? b.plate_number ?? "", b.bus ?? b.label ?? "", b.jenis ?? ""]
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
        : "Posisi GPS live bus AKAP dari MitraDarat FMS (via backend NUSANTARA).",
  };
}

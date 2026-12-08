/**
 * Klien data NUSANTARA.
 *
 * Kapal/pesawat/pelabuhan/bandara diambil dari backend NUSANTARA
 * (proxy/proxy.py di repo io-ninja/nusantara) — default di mesin yang sama:
 * http://127.0.0.1:8094. Saat jalan di luar VPS, isi env NUSANTARA_API_BASE
 * (mis. https://nusantara.i-o.my.id).
 *
 * Kereta tidak ada di backend (datanya ter-embed di frontend), jadi server ini
 * memuat indeks ringkasnya sendiri dari data/trains-index.json (3.700 kereta
 * GAPEKA: kode, nama, relasi, jam berangkat/tiba, jumlah pemberhentian).
 */
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

export const API_BASE =
  process.env.NUSANTARA_API_BASE ?? "http://127.0.0.1:8094";

export async function getJson(pathname: string, timeoutMs = 30000): Promise<any> {
  const ctrl = new AbortController();
  const t = setTimeout(() => ctrl.abort(), timeoutMs);
  try {
    const res = await fetch(`${API_BASE}${pathname}`, {
      headers: { "User-Agent": "nusantara-mcp/1.0" },
      signal: ctrl.signal,
    });
    if (!res.ok) throw new Error(`backend ${res.status} untuk ${pathname}`);
    return await res.json();
  } finally {
    clearTimeout(t);
  }
}

export type Bbox = [number, number, number, number]; // S, W, N, E

export function parseBbox(s: string): Bbox {
  const parts = s.split(",").map(Number);
  if (parts.length !== 4 || parts.some((n) => Number.isNaN(n))) {
    throw new Error('bbox harus format "S,W,N,E", contoh "-11,95,6,141"');
  }
  return parts as Bbox;
}

export async function getShips(bbox: Bbox, zoom = 6) {
  const [s, w, n, e] = bbox;
  return getJson(`/api/ships?bbox=${s},${w},${n},${e}&z=${zoom}`);
}

export async function getPlanes(bbox: Bbox) {
  const [s, w, n, e] = bbox;
  return getJson(`/api/planes?bbox=${s},${w},${n},${e}`);
}

export async function getPorts() {
  return getJson("/api/ports");
}

export async function getAirports() {
  return getJson("/api/airports");
}

export async function getHealth() {
  return getJson("/health");
}

// ---------- kereta (indeks lokal) ----------

export interface TrainIndexEntry {
  code: string;
  name: string;
  type: string;
  relation: string;
  from: string;
  from_code: string;
  to: string;
  to_code: string;
  depart: string | null;
  arrive: string | null;
  overnight: boolean;
  stops: number;
}

let trainsCache: TrainIndexEntry[] | null = null;

export function loadTrains(): TrainIndexEntry[] {
  if (trainsCache) return trainsCache;
  const here = path.dirname(fileURLToPath(import.meta.url));
  const candidates = [
    path.join(here, "..", "data", "trains-index.json"),
    path.join(here, "data", "trains-index.json"),
    path.join(process.cwd(), "data", "trains-index.json"),
  ];
  for (const p of candidates) {
    try {
      const raw = JSON.parse(readFileSync(p, "utf-8"));
      trainsCache = raw.trains as TrainIndexEntry[];
      return trainsCache;
    } catch {
      // coba lokasi berikutnya
    }
  }
  throw new Error("data/trains-index.json tidak ditemukan");
}

export function searchTrains(
  query: string,
  type?: string,
  limit = 20,
): TrainIndexEntry[] {
  const q = query.trim().toLowerCase();
  const all = loadTrains();
  const hits = all.filter((t) => {
    if (type && t.type !== type) return false;
    if (!q) return true;
    return [t.code, t.name, t.relation, t.from, t.to, t.from_code, t.to_code]
      .join(" ")
      .toLowerCase()
      .includes(q);
  });
  return hits.slice(0, Math.max(1, Math.min(limit, 50)));
}

export function getTrain(code: string): TrainIndexEntry | null {
  const c = code.trim().toLowerCase();
  const all = loadTrains();
  return (
    all.find((t) => t.code.toLowerCase() === c) ??
    all.find((t) => t.code.toLowerCase().startsWith(c)) ??
    null
  );
}

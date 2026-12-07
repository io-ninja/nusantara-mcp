/**
 * Data komoditas — titik, katalog dataset, dan poligon ArcGIS live.
 *
 * Sumber data (sama seperti aplikasi KOMODITAS / NUSANTARA):
 *   - Titik pasar + harga: WFP Food Prices via HDX (223 pasar; harga per
 *     komoditas + tanggal; terakhir 2026-11-15). Kunci komoditas: beras,
 *     telur, gula, minyak, baput (bawang putih), bamer (bawang merah),
 *     cabai, rawit. Harga SELALU dikembalikan bersama tanggalnya.
 *   - Titik mineral logam (2.509) + pelabuhan perikanan (538): BIG Satu Peta.
 *   - Katalog 79 dataset: hasil riset dataset komoditas (datasets.csv).
 *   - Poligon (sawit, PITTI, IUP, budidaya, sawah): query LIVE ke ArcGIS
 *     REST per bbox — pola yang sama dipakai frontend KOMODITAS.
 */
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const here = path.dirname(fileURLToPath(import.meta.url));

function loadJson(rel: string): any {
  const candidates = [
    path.join(here, "..", "data", rel),
    path.join(here, "data", rel),
    path.join(process.cwd(), "data", rel),
  ];
  for (const p of candidates) {
    try {
      return JSON.parse(readFileSync(p, "utf-8"));
    } catch {
      // coba lokasi berikutnya
    }
  }
  throw new Error(`data/${rel} tidak ditemukan`);
}

let pointsCache: any = null;
let datasetsCache: any = null;
let layersCache: any = null;

function points() {
  if (!pointsCache) pointsCache = loadJson("commodity-points.json");
  return pointsCache;
}
function datasets() {
  if (!datasetsCache) datasetsCache = loadJson("datasets.json");
  return datasetsCache.datasets as any[];
}
function layers() {
  if (!layersCache) layersCache = loadJson("poly-layers.json");
  return layersCache.layers as any[];
}

export function listPolyLayers() {
  return layers().map((l: any) => ({
    key: l.key,
    label: l.label,
    source: l.source,
    total_features: l.total,
  }));
}

// ---------- util ----------

function haversineKm(lat1: number, lon1: number, lat2: number, lon2: number) {
  const r = 6371;
  const dLat = ((lat2 - lat1) * Math.PI) / 180;
  const dLon = ((lon2 - lon1) * Math.PI) / 180;
  const a =
    Math.sin(dLat / 2) ** 2 +
    Math.cos((lat1 * Math.PI) / 180) *
      Math.cos((lat2 * Math.PI) / 180) *
      Math.sin(dLon / 2) ** 2;
  return 2 * r * Math.asin(Math.sqrt(a));
}

const COMMODITY_ALIASES: Record<string, string> = {
  "bawang putih": "baput",
  "bawang merah": "bamer",
  "cabai merah": "cabai",
  "cabai rawit": "rawit",
  "minyak goreng": "minyak",
  "gula pasir": "gula",
  "telur ayam": "telur",
  "beras": "beras",
  "baput": "baput",
  "bamer": "bamer",
  "cabai": "cabai",
  "rawit": "rawit",
  "telur": "telur",
  "gula": "gula",
  "minyak": "minyak",
};

export function normalizeCommodity(q?: string): string | null {
  if (!q) return null;
  const key = q.trim().toLowerCase();
  return COMMODITY_ALIASES[key] ?? key;
}

// ---------- pasar & harga ----------

export interface MarketResult {
  name: string;
  province: string;
  regency: string;
  lat: number;
  lon: number;
  distance_km?: number;
  prices: Record<string, { price_rp: number; date: string }>;
}

export function searchFoodPrices(opts: {
  query?: string;
  commodity?: string;
  lat?: number;
  lon?: number;
  radius_km?: number;
  limit?: number;
}): MarketResult[] {
  const comm = normalizeCommodity(opts.commodity);
  const q = (opts.query ?? "").trim().toLowerCase();
  const limit = Math.max(1, Math.min(opts.limit ?? 20, 50));
  const out: MarketResult[] = [];
  for (const m of points().pasar as any[]) {
    const [name, lat, lon, province, regency, prices] = m;
    if (q && ![name, province, regency].join(" ").toLowerCase().includes(q)) {
      continue;
    }
    if (comm && !(prices && comm in prices)) continue;
    const entry: MarketResult = {
      name,
      province,
      regency,
      lat,
      lon,
      prices: Object.fromEntries(
        Object.entries(prices ?? {}).map(([k, v]: [string, any]) => [
          k,
          { price_rp: v[0], date: v[1] },
        ]),
      ),
    };
    if (opts.lat !== undefined && opts.lon !== undefined) {
      entry.distance_km = Math.round(haversineKm(opts.lat, opts.lon, lat, lon) * 10) / 10;
      if (opts.radius_km !== undefined && entry.distance_km > opts.radius_km) {
        continue;
      }
    }
    out.push(entry);
  }
  if (opts.lat !== undefined && opts.lon !== undefined) {
    out.sort((a, b) => (a.distance_km ?? 0) - (b.distance_km ?? 0));
  }
  return out.slice(0, limit);
}

// ---------- mineral ----------

export function searchMinerals(opts: {
  query?: string;
  type?: string;
  limit?: number;
}) {
  const q = (opts.query ?? "").trim().toLowerCase();
  const t = (opts.type ?? "").trim().toLowerCase();
  const limit = Math.max(1, Math.min(opts.limit ?? 20, 50));
  const out = [];
  for (const m of points().mineral as any[]) {
    const [lat, lon, type, location, category] = m;
    if (t && type.toLowerCase() !== t) continue;
    if (q && ![type, location, category].join(" ").toLowerCase().includes(q)) {
      continue;
    }
    out.push({ type, location, category, lat, lon });
    if (out.length >= limit) break;
  }
  return out;
}

// ---------- pelabuhan perikanan ----------

export function searchFishingPorts(opts: {
  query?: string;
  status?: string;
  limit?: number;
}) {
  const q = (opts.query ?? "").trim().toLowerCase();
  const s = (opts.status ?? "").trim().toLowerCase();
  const limit = Math.max(1, Math.min(opts.limit ?? 20, 50));
  const out = [];
  for (const p of points().pelabuhan as any[]) {
    const [lat, lon, name, type, status, operator] = p;
    if (s && status.toLowerCase() !== s) continue;
    if (q && ![name, type, operator].join(" ").toLowerCase().includes(q)) {
      continue;
    }
    out.push({ name, type, status, operator, lat, lon });
    if (out.length >= limit) break;
  }
  return out;
}

// ---------- katalog dataset ----------

export function searchDatasets(opts: {
  query?: string;
  commodity?: string;
  hasCoordinates?: boolean;
  limit?: number;
}) {
  const q = (opts.query ?? "").trim().toLowerCase();
  const c = (opts.commodity ?? "").trim().toLowerCase();
  const limit = Math.max(1, Math.min(opts.limit ?? 20, 50));
  const out = [];
  for (const d of datasets()) {
    if (opts.hasCoordinates !== undefined) {
      const has = String(d.has_coordinates).toLowerCase().startsWith("y");
      if (has !== opts.hasCoordinates) continue;
    }
    if (c && !`${d.commodity} ${d.category}`.toLowerCase().includes(c)) continue;
    if (
      q &&
      ![d.name, d.commodity, d.category, d.source, d.coverage]
        .join(" ")
        .toLowerCase()
        .includes(q)
    ) {
      continue;
    }
    out.push(d);
    if (out.length >= limit) break;
  }
  return out;
}

// ---------- poligon ArcGIS live ----------

async function arcgisQuery(
  url: string,
  params: Record<string, string>,
  timeoutMs = 30000,
): Promise<any> {
  const ctrl = new AbortController();
  const t = setTimeout(() => ctrl.abort(), timeoutMs);
  try {
    const res = await fetch(`${url}?${new URLSearchParams(params)}`, {
      headers: { "User-Agent": "nusantara-mcp/1.2" },
      signal: ctrl.signal,
    });
    if (!res.ok) throw new Error(`ArcGIS HTTP ${res.status}`);
    const j = await res.json();
    if (j.error) throw new Error(j.error.message || "query ArcGIS gagal");
    return j;
  } finally {
    clearTimeout(t);
  }
}

export async function queryPolygons(opts: {
  layer: string;
  bbox: string; // "S,W,N,E"
  limit?: number;
}) {
  const layer = layers().find((l: any) => l.key === opts.layer);
  if (!layer) {
    throw new Error(
      `Layer tidak dikenal: "${opts.layer}". Pilihan: ${layers().map((l: any) => l.key).join(", ")}`,
    );
  }
  const parts = opts.bbox.split(",").map(Number);
  if (parts.length !== 4 || parts.some((n) => Number.isNaN(n))) {
    throw new Error('bbox harus format "S,W,N,E", contoh "-2,101,1,104"');
  }
  const [s, w, n, e] = parts;
  const geometry = `${w},${s},${e},${n}`;
  const limit = Math.max(1, Math.min(opts.limit ?? 10, 20));
  const base = {
    where: "1=1",
    geometry,
    geometryType: "esriGeometryEnvelope",
    inSR: "4326",
    spatialRel: "esriSpatialRelIntersects",
  };
  const [countRes, sampleRes] = await Promise.all([
    arcgisQuery(layer.url, { ...base, returnCountOnly: "true", f: "json" }),
    arcgisQuery(layer.url, {
      ...base,
      outFields: layer.fields,
      returnGeometry: "false",
      resultRecordCount: String(limit),
      f: "json",
    }),
  ]);
  return {
    layer: layer.key,
    label: layer.label,
    source: layer.source,
    source_url: layer.url.replace("/query", ""),
    total_in_bbox: countRes.count ?? null,
    total_national: layer.total,
    returned: (sampleRes.features ?? []).length,
    features: (sampleRes.features ?? []).map((f: any) => f.attributes ?? {}),
  };
}

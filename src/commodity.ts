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

// ---------- titik terdekat (berdasarkan jarak, bukan nama) ----------

export function searchMineralsNear(opts: {
  lat: number;
  lon: number;
  radius_km: number;
  limit?: number;
}) {
  const limit = Math.max(1, Math.min(opts.limit ?? 20, 50));
  const out = [];
  for (const m of points().mineral as any[]) {
    const [lat, lon, type, location, category] = m;
    const d = haversineKm(opts.lat, opts.lon, lat, lon);
    if (d > opts.radius_km) continue;
    out.push({ type, location, category, lat, lon, distance_km: Math.round(d * 10) / 10 });
  }
  out.sort((a, b) => a.distance_km - b.distance_km);
  return out.slice(0, limit);
}

export function searchFishingPortsNear(opts: {
  lat: number;
  lon: number;
  radius_km: number;
  limit?: number;
}) {
  const limit = Math.max(1, Math.min(opts.limit ?? 20, 50));
  const out = [];
  for (const p of points().pelabuhan as any[]) {
    const [lat, lon, name, type, status, operator] = p;
    const d = haversineKm(opts.lat, opts.lon, lat, lon);
    if (d > opts.radius_km) continue;
    out.push({ name, type, status, operator, lat, lon, distance_km: Math.round(d * 10) / 10 });
  }
  out.sort((a, b) => a.distance_km - b.distance_km);
  return out.slice(0, limit);
}

// ---------- ringkasan komoditas satu tempat ----------

export async function commoditySummary(opts: {
  place: string;
  radius_km?: number;
}) {
  const { resolvePlace } = await import("./motis.js");
  const radius = Math.max(1, Math.min(opts.radius_km ?? 25, 100));
  const p = await resolvePlace(opts.place);
  const dLat = radius / 111;
  const dLon = radius / (111 * Math.cos((p.lat * Math.PI) / 180));
  const bbox = `${(p.lat - dLat).toFixed(4)},${(p.lon - dLon).toFixed(4)},${(p.lat + dLat).toFixed(4)},${(p.lon + dLon).toFixed(4)}`;

  // Poligon: semua layer paralel; satu layer gagal tidak menggagalkan yang lain.
  const polyResults = await Promise.allSettled(
    layers().map((l: any) => queryPolygons({ layer: l.key, bbox, limit: 3 })),
  );
  const polygons = polyResults.map((r, i) => {
    const l = layers()[i];
    if (r.status === "fulfilled") {
      return {
        layer: l.key,
        label: l.label,
        count_in_area: r.value.total_in_bbox,
        sample: r.value.features,
        source: l.source,
      };
    }
    return {
      layer: l.key,
      label: l.label,
      count_in_area: null,
      sample: [],
      source: l.source,
      error: "tidak bisa diambil saat ini",
    };
  });

  const markets = searchFoodPrices({
    lat: p.lat,
    lon: p.lon,
    radius_km: radius,
    limit: 10,
  });
  const mineralsNear = searchMineralsNear({
    lat: p.lat,
    lon: p.lon,
    radius_km: radius,
    limit: 50,
  });
  const mineralsByType: Record<string, { count: number; locations: string[] }> = {};
  for (const m of mineralsNear) {
    const g = (mineralsByType[m.type] ??= { count: 0, locations: [] });
    g.count++;
    if (g.locations.length < 3 && !g.locations.includes(m.location)) {
      g.locations.push(m.location);
    }
  }
  const ports = searchFishingPortsNear({
    lat: p.lat,
    lon: p.lon,
    radius_km: radius,
    limit: 10,
  });

  const notes: string[] = [];
  if (markets.length === 0) {
    notes.push("Tidak ada pasar WFP dalam radius ini (bukan berarti tidak ada pasar sama sekali — dataset WFP hanya mencakup 223 pasar).");
  }
  if (mineralsNear.length === 0) {
    notes.push("Tidak ada titik mineral logam dalam radius ini.");
  }
  if (ports.length === 0) {
    notes.push("Tidak ada pelabuhan perikanan (dataset BIG) dalam radius ini.");
  }
  notes.push("Harga pasar (bila ada) selalu disertai tanggalnya; data terakhir 2026-11-15.");

  return {
    place: { name: p.name, lat: p.lat, lon: p.lon, type: p.type, source: p.source },
    radius_km: radius,
    bbox,
    polygons,
    markets,
    minerals_by_type: mineralsByType,
    fishing_ports: ports,
    notes,
  };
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

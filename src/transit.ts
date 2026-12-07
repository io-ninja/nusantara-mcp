/**
 * Moda & transit terdekat di satu tempat.
 *
 * Menggabungkan empat sumber:
 *   - Stasiun kereta: data/stations.json (995 stasiun 168Railway/GAPEKA).
 *   - Halte MOTIS: /api/v6/map/stops per bbox — bus, kereta regional,
 *     pesawat, dll. beserta modanya (data GTFS di instance MOTIS).
 *   - Pelabuhan (676) & bandara (82): backend NUSANTARA /api/ports,
 *     /api/airports (cache 24 jam di memori).
 *   - Kendaraan live di sekitar: kereta GPS (cache WebSocket 168Railway),
 *     kapal + pesawat (backend NUSANTARA per bbox).
 *
 * Semua jarak dihitung haversine dari titik tempat (hasil geocode).
 */
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";
import { getAirports, getPlanes, getPorts, getShips } from "./nusantara.js";
import { mapStops, resolvePlace } from "./motis.js";
import { getLiveTrains } from "./livetrains.js";

const here = path.dirname(fileURLToPath(import.meta.url));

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

function dist(lat: number, lon: number, item: { lat: number; lon: number }) {
  return Math.round(haversineKm(lat, lon, item.lat, item.lon) * 10) / 10;
}

// ---------- stasiun ----------

let stationsCache: any[] | null = null;
function stations(): any[] {
  if (stationsCache) return stationsCache;
  const candidates = [
    path.join(here, "..", "data", "stations.json"),
    path.join(here, "data", "stations.json"),
    path.join(process.cwd(), "data", "stations.json"),
  ];
  for (const p of candidates) {
    try {
      stationsCache = JSON.parse(readFileSync(p, "utf-8")).stations;
      return stationsCache as any[];
    } catch {
      // coba lokasi berikutnya
    }
  }
  throw new Error("data/stations.json tidak ditemukan");
}

// ---------- pelabuhan & bandara (cache 24 jam) ----------

let portsCache: { at: number; items: any[] } | null = null;
let airportsCache: { at: number; items: any[] } | null = null;
const CACHE_MS = 24 * 60 * 60 * 1000;

async function ports(): Promise<any[]> {
  if (!portsCache || Date.now() - portsCache.at > CACHE_MS) {
    const d = await getPorts();
    portsCache = { at: Date.now(), items: d.ports ?? [] };
  }
  return portsCache.items;
}

async function airports(): Promise<any[]> {
  if (!airportsCache || Date.now() - airportsCache.at > CACHE_MS) {
    const d = await getAirports();
    airportsCache = { at: Date.now(), items: d.airports ?? [] };
  }
  return airportsCache.items;
}

function nearest<T extends { lat: number; lon: number }>(
  lat: number,
  lon: number,
  items: T[],
  radiusKm: number,
  limit: number,
): Array<T & { distance_km: number }> {
  return items
    .map((it) => ({ ...it, distance_km: dist(lat, lon, it) }))
    .filter((it) => it.distance_km <= radiusKm)
    .sort((a, b) => a.distance_km - b.distance_km)
    .slice(0, limit);
}

function singleNearest<T extends { lat: number; lon: number }>(
  lat: number,
  lon: number,
  items: T[],
): (T & { distance_km: number }) | null {
  if (items.length === 0) return null;
  return items
    .map((it) => ({ ...it, distance_km: dist(lat, lon, it) }))
    .sort((a, b) => a.distance_km - b.distance_km)[0];
}

// ---------- tool utama ----------

export async function nearestTransit(opts: {
  place: string;
  radius_km?: number;
}) {
  const radius = Math.max(1, Math.min(opts.radius_km ?? 10, 100));
  const p = await resolvePlace(opts.place);
  const dLat = radius / 111;
  const dLon = radius / (111 * Math.cos((p.lat * Math.PI) / 180));
  const min = `${(p.lat - dLat).toFixed(4)},${(p.lon - dLon).toFixed(4)}`;
  const max = `${(p.lat + dLat).toFixed(4)},${(p.lon + dLon).toFixed(4)}`;
  const bbox: [number, number, number, number] = [
    p.lat - dLat,
    p.lon - dLon,
    p.lat + dLat,
    p.lon + dLon,
  ];

  const [stopsRes, portsRes, airportsRes, trainsRes, shipsRes, planesRes] =
    await Promise.allSettled([
      mapStops(min, max),
      ports(),
      airports(),
      Promise.resolve(getLiveTrains({ limit: 50 }).trains),
      getShips(bbox, 8),
      getPlanes(bbox),
    ]);

  // --- halte MOTIS per moda ---
  const motisByMode: Record<
    string,
    { total: number; nearest: any[] }
  > = {};
  if (stopsRes.status === "fulfilled") {
    const byMode = new Map<string, any[]>();
    for (const s of stopsRes.value) {
      for (const m of s.modes.length > 0 ? s.modes : ["UNKNOWN"]) {
        const arr = byMode.get(m) ?? [];
        arr.push({ ...s, distance_km: dist(p.lat, p.lon, s) });
        byMode.set(m, arr);
      }
    }
    for (const [mode, arr] of byMode) {
      arr.sort((a, b) => a.distance_km - b.distance_km);
      motisByMode[mode] = {
        total: arr.length,
        nearest: arr.slice(0, 5).map((s) => ({
          name: s.name,
          stop_id: s.stopId,
          distance_km: s.distance_km,
        })),
      };
    }
  }

  // --- stasiun / pelabuhan / bandara terdekat ---
  const railNear = nearest(p.lat, p.lon, stations(), radius, 5).map((s) => ({
    name: s.name,
    code: s.code,
    distance_km: s.distance_km,
  }));
  const railClosest = singleNearest(p.lat, p.lon, stations());

  let portsNear: any[] = [];
  let portClosest: any = null;
  if (portsRes.status === "fulfilled") {
    portsNear = nearest(p.lat, p.lon, portsRes.value, radius, 3).map((x) => ({
      name: x.name,
      distance_km: x.distance_km,
    }));
    const c = singleNearest(p.lat, p.lon, portsRes.value);
    if (c) portClosest = { name: c.name, distance_km: c.distance_km };
  }

  let airportsNear: any[] = [];
  let airportClosest: any = null;
  if (airportsRes.status === "fulfilled") {
    airportsNear = nearest(p.lat, p.lon, airportsRes.value, radius, 3).map(
      (x) => ({
        name: x.name,
        iata: x.iata ?? null,
        distance_km: x.distance_km,
      }),
    );
    const c = singleNearest(p.lat, p.lon, airportsRes.value);
    if (c) {
      airportClosest = {
        name: c.name,
        iata: c.iata ?? null,
        distance_km: c.distance_km,
      };
    }
  }

  // --- kendaraan live di sekitar ---
  const live: Record<string, any> = {};
  if (trainsRes.status === "fulfilled") {
    live.trains = trainsRes.value
      .map((t: any) => ({
        code: t.code,
        name: t.name,
        // LiveTrain memakai `lng` (konvensi SEPOOR), bukan `lon`.
        distance_km: dist(p.lat, p.lon, { lat: t.lat, lon: t.lng }),
      }))
      .filter((t: any) => t.distance_km <= radius)
      .sort((a: any, b: any) => a.distance_km - b.distance_km)
      .slice(0, 5);
  }
  if (shipsRes.status === "fulfilled") {
    const ships = (shipsRes.value.ships ?? []) as any[];
    live.ships = ships
      .map((s) => ({
        name: s.name,
        type: s.type ?? null,
        distance_km: dist(p.lat, p.lon, s),
      }))
      .filter((s) => s.distance_km <= radius)
      .sort((a, b) => a.distance_km - b.distance_km)
      .slice(0, 3);
    live.ships_total_in_area = shipsRes.value.total ?? ships.length;
  }
  if (planesRes.status === "fulfilled") {
    const planes = (planesRes.value.planes ?? []) as any[];
    live.planes = planes
      .map((x) => ({
        callsign: x.callsign,
        flight: x.flight,
        distance_km: dist(p.lat, p.lon, x),
      }))
      .filter((x) => x.distance_km <= radius)
      .sort((a, b) => a.distance_km - b.distance_km)
      .slice(0, 3);
    live.planes_total_in_area = planesRes.value.total ?? planes.length;
  }

  const modesAvailable: string[] = [];
  if (railNear.length > 0) modesAvailable.push("KERETA");
  if (motisByMode.BUS) modesAvailable.push("BUS");
  if (airportsNear.length > 0) modesAvailable.push("PESAWAT");
  if (portsNear.length > 0) modesAvailable.push("KAPAL");
  for (const m of Object.keys(motisByMode)) {
    if (m !== "BUS" && !modesAvailable.includes(m)) modesAvailable.push(m);
  }

  const notes: string[] = [];
  if (railNear.length === 0 && railClosest) {
    notes.push(
      `Stasiun kereta terdekat (${railClosest.name}) ${railClosest.distance_km} km — di luar radius ${radius} km.`,
    );
  }
  if (airportsNear.length === 0 && airportClosest) {
    notes.push(
      `Bandara terdekat (${airportClosest.name}) ${airportClosest.distance_km} km — di luar radius ${radius} km.`,
    );
  }
  if (portsNear.length === 0 && portClosest) {
    notes.push(
      `Pelabuhan terdekat (${portClosest.name}) ${portClosest.distance_km} km — di luar radius ${radius} km.`,
    );
  }
  if (stopsRes.status === "rejected") {
    notes.push("Halte MOTIS tidak bisa diambil saat ini (data bus/kereta MOTIS).");
  }

  return {
    place: { name: p.name, lat: p.lat, lon: p.lon, type: p.type, source: p.source },
    radius_km: radius,
    modes_available: modesAvailable,
    rail_stations: railNear,
    motis_stops_by_mode: motisByMode,
    ports: portsNear,
    airports: airportsNear,
    live_nearby: live,
    notes,
  };
}

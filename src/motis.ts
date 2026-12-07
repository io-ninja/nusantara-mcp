/**
 * Klien MOTIS — trip planner antar-moda.
 *
 * MOTIS adalah routing engine (OSM + GTFS) yang Asca jalankan sendiri di
 * https://gtmt.nginovasi.id (Basic auth). Server ini memakainya untuk:
 *   - geocode: nama tempat -> koordinat / stop ID (MOTIS punya geocoder
 *     sendiri yang kenal halte + moda; cadangan Photon lalu Nominatim)
 *   - plan: rute dari A ke B, antar-moda (jalan, bus, kereta, pesawat, ...)
 *
 * Kredensial MOTIS TIDAK ada di repo ini. Isi lewat env (lihat README):
 *   MOTIS_API_BASE (default https://gtmt.nginovasi.id)
 *   MOTIS_USER, MOTIS_PASS — dibaca dari file .env di server (mode 600).
 *
 * Catatan tarif: GTFS yang dipakai MOTIS saat ini tidak berisi data tarif,
 * jadi `withFares=true` mengembalikan fares null. Perjalanan tetap diurutkan
 * berdasarkan tercepat dan transit tersedikit; harga ditandai belum tersedia.
 */
const MOTIS_BASE =
  process.env.MOTIS_API_BASE ?? "https://gtmt.nginovasi.id";

function motisHeaders(): Record<string, string> {
  const h: Record<string, string> = { "User-Agent": "nusantara-mcp/1.1" };
  const user = process.env.MOTIS_USER;
  const pass = process.env.MOTIS_PASS;
  if (user && pass) {
    h.Authorization =
      "Basic " + Buffer.from(`${user}:${pass}`).toString("base64");
  }
  return h;
}

async function getJson(
  url: string,
  headers: Record<string, string> = {},
  timeoutMs = 30000,
): Promise<any> {
  const ctrl = new AbortController();
  const t = setTimeout(() => ctrl.abort(), timeoutMs);
  try {
    const res = await fetch(url, { headers, signal: ctrl.signal });
    if (!res.ok) throw new Error(`HTTP ${res.status} untuk ${url}`);
    return await res.json();
  } finally {
    clearTimeout(t);
  }
}

// ---------- geocoding ----------

export interface Place {
  name: string;
  lat: number;
  lon: number;
  type: string; // STOP | PLACE | ...
  stopId?: string;
  modes?: string[];
  source: "motis" | "photon" | "nominatim";
}

async function geocodeMotis(text: string, numResults = 5): Promise<Place[]> {
  const url =
    `${MOTIS_BASE}/api/v1/geocode?` +
    new URLSearchParams({ text, numResults: String(numResults) });
  const d = await getJson(url, motisHeaders());
  const arr = Array.isArray(d) ? d : (d.results ?? []);
  return arr
    .filter((r: any) => typeof r.lat === "number" && typeof r.lon === "number")
    .map((r: any) => ({
      name: r.name,
      lat: r.lat,
      lon: r.lon,
      type: r.type ?? "STOP",
      stopId: r.id,
      modes: r.modes,
      source: "motis" as const,
    }));
}

async function geocodePhoton(text: string, limit = 5): Promise<Place[]> {
  const url =
    `https://photon.komoot.io/api/?` +
    new URLSearchParams({ q: text, limit: String(limit) });
  const d = await getJson(url, { "User-Agent": "nusantara-mcp/1.1" });
  return (d.features ?? [])
    .map((f: any) => ({
      name:
        [f.properties?.name, f.properties?.city, f.properties?.state]
          .filter(Boolean)
          .join(", ") || text,
      lon: f.geometry?.coordinates?.[0],
      lat: f.geometry?.coordinates?.[1],
      type: (f.properties?.osm_value ?? "place").toUpperCase(),
      source: "photon" as const,
    }))
    .filter((p: any) => typeof p.lat === "number" && typeof p.lon === "number");
}

// Nominatim: kebijakan 1 request/detik + User-Agent yang jelas.
let lastNominatimAt = 0;
async function geocodeNominatim(text: string, limit = 5): Promise<Place[]> {
  const wait = 1100 - (Date.now() - lastNominatimAt);
  if (wait > 0) await new Promise((r) => setTimeout(r, wait));
  lastNominatimAt = Date.now();
  const url =
    `https://nominatim.openstreetmap.org/search?` +
    new URLSearchParams({ q: text, format: "json", limit: String(limit) });
  const d = await getJson(url, { "User-Agent": "nusantara-mcp/1.1" });
  return (Array.isArray(d) ? d : [])
    .map((r: any) => ({
      name: r.display_name,
      lat: Number(r.lat),
      lon: Number(r.lon),
      type: (r.type ?? "place").toUpperCase(),
      source: "nominatim" as const,
    }))
    .filter((p: any) => Number.isFinite(p.lat) && Number.isFinite(p.lon));
}

// Cache sederhana: nama tempat yang sering dicari tidak perlu di-geocode ulang.
const placeCache = new Map<string, Place>();

/**
 * Terjemahkan nama tempat menjadi titik yang bisa di-routing.
 * Urutan: MOTIS (kenal halte + moda) -> Photon -> Nominatim.
 * Terima juga "lat,lon" mentah dan stop ID MOTIS (indonesia..._...).
 */
export async function resolvePlace(text: string): Promise<Place> {
  const key = text.trim().toLowerCase();
  const cached = placeCache.get(key);
  if (cached) return cached;

  const latLon = text.trim().match(/^(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)$/);
  if (latLon) {
    const p: Place = {
      name: text.trim(),
      lat: Number(latLon[1]),
      lon: Number(latLon[2]),
      type: "COORDS",
      source: "motis",
    };
    placeCache.set(key, p);
    return p;
  }

  const attempts: Array<() => Promise<Place[]>> = [
    () => geocodeMotis(text),
    () => geocodePhoton(text),
    () => geocodeNominatim(text),
  ];
  for (const attempt of attempts) {
    try {
      const hits = await attempt();
      if (hits.length > 0) {
        placeCache.set(key, hits[0]);
        return hits[0];
      }
    } catch {
      // lanjut ke sumber berikutnya
    }
  }
  throw new Error(`Tempat tidak ditemukan: "${text}"`);
}

export async function geocodeCandidates(
  text: string,
  limit = 5,
): Promise<Place[]> {
  const seen = new Set<string>();
  const out: Place[] = [];
  for (const attempt of [
    () => geocodeMotis(text, limit),
    () => geocodePhoton(text, limit),
    () => geocodeNominatim(text, limit),
  ]) {
    try {
      for (const p of await attempt()) {
        const k = `${p.lat.toFixed(4)},${p.lon.toFixed(4)}`;
        if (seen.has(k)) continue;
        seen.add(k);
        out.push(p);
        if (out.length >= limit) return out;
      }
    } catch {
      // lanjut ke sumber berikutnya
    }
    if (out.length > 0) break; // sumber pertama yang kena sudah cukup
  }
  return out;
}

// ---------- halte di sekitar (peta MOTIS) ----------

export interface MapStop {
  name: string;
  stopId: string | null;
  lat: number;
  lon: number;
  modes: string[];
}

/**
 * Semua halte dalam kotak area (min "lat,lon" sudut bawah-kanan,
 * max "lat,lon" sudut atas-kiri). Sumber: /api/v6/map/stops.
 */
export async function mapStops(min: string, max: string): Promise<MapStop[]> {
  const url =
    `${MOTIS_BASE}/api/v6/map/stops?` +
    new URLSearchParams({ min, max });
  const d = await getJson(url, motisHeaders());
  const arr = Array.isArray(d) ? d : (d.stops ?? []);
  return arr
    .filter((s: any) => typeof s.lat === "number" && typeof s.lon === "number")
    .map((s: any) => ({
      name: s.name,
      stopId: s.stopId ?? null,
      lat: s.lat,
      lon: s.lon,
      modes: s.modes ?? [],
    }));
}

// ---------- routing ----------

export interface TripLeg {
  mode: string;
  route: string | null;
  agency: string | null;
  headsign: string | null;
  from: string;
  from_time: string | null;
  to: string;
  to_time: string | null;
  duration_min: number;
}

export interface TripItinerary {
  duration_min: number;
  transfers: number;
  start: string;
  end: string;
  legs: TripLeg[];
}

function fmtWib(iso: string): string {
  try {
    return new Intl.DateTimeFormat("id-ID", {
      timeZone: "Asia/Jakarta",
      hour: "2-digit",
      minute: "2-digit",
      day: "2-digit",
      month: "short",
    }).format(new Date(iso));
  } catch {
    return iso;
  }
}

function summarizeItinerary(it: any): TripItinerary {
  return {
    duration_min: Math.round((it.duration ?? 0) / 60),
    transfers: it.transfers ?? 0,
    start: fmtWib(it.startTime),
    end: fmtWib(it.endTime),
    legs: (it.legs ?? []).map((leg: any) => ({
      mode: leg.mode,
      route:
        leg.displayName || leg.routeShortName || leg.routeLongName || null,
      agency: leg.agencyName || null,
      headsign: leg.headsign || null,
      from: leg.from?.name ?? "",
      from_time: leg.from?.departure ? fmtWib(leg.from.departure) : null,
      to: leg.to?.name ?? "",
      to_time: leg.to?.arrival ? fmtWib(leg.to.arrival) : null,
      duration_min: Math.round((leg.duration ?? 0) / 60),
    })),
  };
}

export async function planTrip(opts: {
  from: string;
  to: string;
  time?: string;
  numItineraries?: number;
  maxTransfers?: number;
}): Promise<{
  from: Place;
  to: Place;
  itineraries: TripItinerary[];
  fastest: number;
  fewest_transfers: number;
  fares_note: string;
}> {
  const [from, to] = await Promise.all([
    resolvePlace(opts.from),
    resolvePlace(opts.to),
  ]);
  const params = new URLSearchParams({
    fromPlace: from.stopId ?? `${from.lat},${from.lon}`,
    toPlace: to.stopId ?? `${to.lat},${to.lon}`,
    numItineraries: String(opts.numItineraries ?? 5),
    withFares: "true",
  });
  if (opts.time) params.set("time", opts.time);
  if (opts.maxTransfers !== undefined) {
    params.set("maxTransfers", String(opts.maxTransfers));
  }
  const d = await getJson(
    `${MOTIS_BASE}/api/v6/plan?${params}`,
    motisHeaders(),
    60000,
  );
  const itineraries = (d.itineraries ?? []).map(summarizeItinerary);
  let fastest = -1;
  let fewest = -1;
  itineraries.forEach((it: TripItinerary, i: number) => {
    if (fastest < 0 || it.duration_min < itineraries[fastest].duration_min) {
      fastest = i;
    }
    if (
      fewest < 0 ||
      it.transfers < itineraries[fewest].transfers ||
      (it.transfers === itineraries[fewest].transfers &&
        it.duration_min < itineraries[fewest].duration_min)
    ) {
      fewest = i;
    }
  });
  return {
    from,
    to,
    itineraries,
    fastest,
    fewest_transfers: fewest,
    fares_note:
      "Harga belum tersedia: data GTFS di MOTIS belum berisi tarif (fares null). Urutan yang diberikan: tercepat dan transit tersedikit.",
  };
}

/**
 * Data module Nusantara Command Center (djitm-platform) yang belum ada di
 * backend NUSANTARA: berita, cuaca, Geoportal, status sumber data, On Call
 * versi tamu, dan panduan fitur/metrik. Hanya GET ke endpoint publik
 * `${NUSANTARA_CC_BASE}/api/*`; tanpa kredensial, jadi On Call yang diterima
 * adalah snapshot tamu yang sudah disaring server (tanpa nomor HP).
 *
 * Env: NUSANTARA_CC_BASE (default https://djitm-platform.nginovasi.id/nusantara).
 */
export const CC_BASE = (
  process.env.NUSANTARA_CC_BASE ?? "https://djitm-platform.nginovasi.id/nusantara"
).replace(/\/+$/, "");

const cache = new Map<string, { at: number; data: any }>();

async function ccGet(pathname: string, ttlMs: number, timeoutMs = 30000): Promise<any> {
  const hit = cache.get(pathname);
  if (hit && Date.now() - hit.at < ttlMs) return hit.data;
  const ctrl = new AbortController();
  const t = setTimeout(() => ctrl.abort(), timeoutMs);
  try {
    const res = await fetch(`${CC_BASE}${pathname}`, {
      headers: { "User-Agent": "nusantara-mcp/1.7", "X-Requested-With": "XMLHttpRequest" },
      signal: ctrl.signal,
    });
    if (!res.ok) throw new Error(`command center ${res.status} untuk ${pathname}`);
    const data = await res.json();
    delete data.csrf; // token sesi tamu milik nmcp, tidak berguna bagi agent
    if (cache.size > 300) cache.clear();
    cache.set(pathname, { at: Date.now(), data });
    return data;
  } finally {
    clearTimeout(t);
  }
}

const MIN = 60_000;

export async function ccNews(opts: { kategori?: string; q?: string; limit?: number }) {
  const d = await ccGet("/api/berita", 5 * MIN);
  const q = opts.q?.toLowerCase().trim();
  const items = (d.items ?? []).filter(
    (it: any) =>
      (!opts.kategori || (it.kategori ?? []).includes(opts.kategori)) &&
      (!q || `${it.judul} ${it.ringkas}`.toLowerCase().includes(q)),
  );
  return {
    generated_at: d.generated_at,
    kategori_tersedia: opts.kategori || q ? undefined : d.kategori,
    total_cocok: items.length,
    berita: items.slice(0, opts.limit ?? 10).map((it: any) => ({
      judul: it.judul,
      sumber: it.sumberLabel,
      terbit: it.terbit,
      kategori: it.kategori,
      ringkas: it.ringkas,
      link: it.link,
    })),
    feed_gagal: d.gagal,
  };
}

// WMO weather code → label (Open-Meteo)
const WMO: Record<number, string> = {
  0: "cerah", 1: "cerah berawan", 2: "berawan sebagian", 3: "mendung",
  45: "kabut", 48: "kabut beku", 51: "gerimis ringan", 53: "gerimis", 55: "gerimis lebat",
  61: "hujan ringan", 63: "hujan sedang", 65: "hujan lebat",
  80: "hujan lokal ringan", 81: "hujan lokal sedang", 82: "hujan lokal lebat",
  95: "badai petir", 96: "badai petir + es", 99: "badai petir + es lebat",
};

export async function ccWeather(lat: number, lon: number) {
  const r = (n: number) => Math.round(n * 100) / 100; // 0,01° ≈ 1 km: berbagi cache
  const d = await ccGet(`/api/weather?lat=${r(lat)}&lon=${r(lon)}`, 10 * MIN);
  const c = d.current ?? {};
  return {
    lat: d.lat,
    lon: d.lon,
    waktu: d.time,
    zona: d.timezone,
    kondisi: WMO[c.weather_code] ?? `kode ${c.weather_code}`,
    suhu_c: c.temperature_2m,
    kelembapan_persen: c.relative_humidity_2m,
    hujan_mm: c.precipitation,
    angin_kmh: c.wind_speed_10m,
    sumber: `${d.source ?? "Open-Meteo"} (model cuaca, bukan peringatan resmi BMKG)`,
  };
}

export async function ccGeoportalLayers() {
  const d = await ccGet("/api/geoportal", 10 * MIN);
  return {
    layers: (d.layers ?? []).map((l: any) => ({
      id: l.id, nama: l.name, geometri: l.geometry, jumlah_fitur: l.count,
    })),
  };
}

export async function ccGeoportalFeatures(layer: string, bbox: [number, number, number, number], limit: number) {
  const cat = (await ccGeoportalLayers()).layers;
  const want = layer.toLowerCase();
  const l = cat.find((x: any) => x.id === layer) ?? cat.find((x: any) => x.nama.toLowerCase().includes(want));
  if (!l) return { error: `Layer "${layer}" tidak ada`, layers: cat.map((x: any) => x.nama) };
  const d = await ccGet(`/api/geoportal/${l.id}?bbox=${bbox.join(",")}&z=10`, 10 * MIN);
  const feats = d.features ?? [];
  return {
    layer: l.nama,
    geometri: l.geometri,
    jumlah_dalam_bbox: feats.length,
    terpotong: !!d.truncated,
    fitur: feats.slice(0, limit).map((f: any) => {
      const g = f.geometry;
      const p = g?.type === "Point" ? g.coordinates : undefined;
      const props = Object.fromEntries(
        Object.entries(f.properties ?? {}).filter(([, v]) => v !== "-" && v !== "" && v != null),
      );
      return { ...props, ...(p ? { lat: p[1], lon: p[0] } : {}) };
    }),
  };
}

export async function ccDataSources(q?: string) {
  const d = await ccGet("/api/sources", 10 * MIN);
  const want = q?.toLowerCase().trim();
  const src = (d.sources ?? []).filter((s: any) => !want || `${s.id} ${s.label}`.toLowerCase().includes(want));
  return {
    sumber: src.map((s: any) => ({
      id: s.id, label: s.label, poll_detik: s.poll, cache_detik: s.ttl, url: s.url, sukses_terakhir: s.last_success,
    })),
    referensi: want ? undefined : d.references,
  };
}

export async function ccOncall() {
  const d = await ccGet("/api/oncall", 2 * MIN);
  const n = (k: string) => (Array.isArray(d[k]) ? d[k].length : 0);
  return {
    catatan: "Snapshot publik (tamu). Detail kontak dan data per akun hanya untuk pengguna yang login di Command Center.",
    jumlah: {
      titik: n("points"), entri: n("entries"), permintaan: n("requests"), armada: n("carriers"), minat: n("interests"),
    },
    titik: (d.points ?? []).slice(0, 30),
    permintaan: (d.requests ?? []).slice(0, 30),
    armada: (d.carriers ?? []).slice(0, 30),
    pilihan: d.lists,
  };
}

export async function ccGuide(topik?: string) {
  const d = await ccGet("/api/panduan", 10 * MIN);
  if (!topik) return d;
  const key = Object.keys(d).find((k) => k === topik) ?? Object.keys(d.fitur ?? {}).find((k) => k === topik);
  if (!key) return { error: `Topik "${topik}" tidak ada`, topik: [...Object.keys(d), ...Object.keys(d.fitur ?? {})] };
  return { [key]: key in d ? d[key] : d.fitur[key] };
}

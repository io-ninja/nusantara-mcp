/**
 * Data Koperasi Desa/Kelurahan Merah Putih (Kopdes) — 83.308 titik nasional.
 *
 * Sumber: SIMKOPDES snapshot 13 Agustus 2026 via mirror publik danylaksono
 * kopdes-report (CC-BY-4.0), diperkaya titik gerai asli agy + data RMS Hermes.
 * Dataset yang sama dipakai layer Kopdes di aplikasi KOMODITAS / NUSANTARA.
 *
 * CATATAN KEJUJURAN (wajib dipertahankan di semua keluaran): sebagian besar
 * titik (82.268) bersumber "portal", artinya POSISI DESA dari SIMKOPDES —
 * BUKAN lokasi gerai. Hanya 1.039 titik yang merupakan lokasi gerai asli
 * (sumber_koordinat "titik_gerai"). 427 baris bertanda koordinat_meragukan=1
 * (koordinat portal >25 km dari centroid desa Kemendagri-nya) — tampilkan
 * peringatan bila menemukannya.
 *
 * Format data (urut pencarian loader — yang pertama ditemukan dipakai):
 *   1. data/kopdes-points.json.gz — gzip langsung (artefak deploy, di-SFTP ke
 *      VPS; TIDAK masuk git karena push-files hanya menerima file UTF-8).
 *   2. data/kopdes-points.json.b64 — base64 dari file gzip di atas (ADA di
 *      git, supaya repo tetap mandiri tanpa artefak deploy).
 *   3. data/kopdes-points.json — JSON mentah bila ada.
 *   {"meta": {...}, "kopdes": [[lat, lon, nama, desa, kecamatan, kabupaten,
 *     provinsi, sumber_koordinat, status_operasional, omzet,
 *     jumlah_transaksi, land_status, koordinat_meragukan], ...]}
 */
import { readFileSync, existsSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { fileURLToPath } from "node:url";
import path from "node:path";

const here = path.dirname(fileURLToPath(import.meta.url));

export const KOPDES_SNAPSHOT = "SIMKOPDES snapshot 13 Agustus 2026";
export const KOPDES_HONEST_NOTE =
  "Sebagian besar titik menunjukkan posisi desa dari SIMKOPDES (snapshot 13 Agustus 2026), bukan lokasi gerai — hanya 1.039 titik yang merupakan lokasi gerai asli.";

function loadKopdes(): any {
  const bases = [
    path.join(here, "..", "data"),
    path.join(here, "data"),
    path.join(process.cwd(), "data"),
  ];
  const names = [
    "kopdes-points.json.gz",
    "kopdes-points.json.b64",
    "kopdes-points.json",
  ];
  for (const dir of bases) {
    for (const name of names) {
      const p = path.join(dir, name);
      try {
        if (!existsSync(p)) continue;
        const buf = readFileSync(p);
        const text = name.endsWith(".gz")
          ? gunzipSync(buf).toString("utf-8")
          : name.endsWith(".b64")
            ? gunzipSync(Buffer.from(buf.toString("utf-8").trim(), "base64")).toString("utf-8")
            : buf.toString("utf-8");
        return JSON.parse(text);
      } catch {
        // coba lokasi berikutnya
      }
    }
  }
  throw new Error("data Kopdes tidak ditemukan (cari kopdes-points.json.gz/.b64/.json di data/)");
}

let kopdesCache: any = null;

function data() {
  if (!kopdesCache) kopdesCache = loadKopdes();
  return kopdesCache;
}

function rows(): any[][] {
  return data().kopdes as any[][];
}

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

export interface KopdesResult {
  nama: string;
  desa: string;
  kecamatan: string;
  kabupaten: string;
  provinsi: string;
  lat: number;
  lon: number;
  sumber_koordinat: string;
  jenis_titik: string;
  status_operasional: string;
  status_lahan: string;
  omzet: number;
  jumlah_transaksi: number;
  koordinat_meragukan: number;
  peringatan?: string;
  distance_km?: number;
}

function toResult(p: any[]): KopdesResult {
  const isGerai = p[7] === "titik_gerai";
  const r: KopdesResult = {
    nama: p[2],
    desa: p[3],
    kecamatan: p[4],
    kabupaten: p[5],
    provinsi: p[6],
    lat: p[0],
    lon: p[1],
    sumber_koordinat: p[7],
    jenis_titik: isGerai ? "Titik gerai asli" : "Posisi desa (SIMKOPDES)",
    status_operasional: p[8] || "",
    status_lahan: p[11] || "",
    omzet: p[9] || 0,
    jumlah_transaksi: p[10] || 0,
    koordinat_meragukan: p[12] === 1 ? 1 : 0,
  };
  if (p[12] === 1) {
    r.peringatan =
      "Koordinat dari sumber kemungkinan tidak akurat untuk desa ini (lebih dari 25 km dari centroid desanya).";
  }
  return r;
}

export function searchKopdes(opts: {
  query: string;
  provinsi?: string;
  gerai_only?: boolean;
  min_omzet?: number;
  limit?: number;
}) {
  const q = (opts.query ?? "").trim().toLowerCase();
  const prov = (opts.provinsi ?? "").trim().toLowerCase();
  const limit = Math.max(1, Math.min(opts.limit ?? 10, 30));
  const out: KopdesResult[] = [];
  let total = 0;
  for (const p of rows()) {
    if (prov && p[6].toLowerCase() !== prov) continue;
    if (opts.gerai_only && p[7] !== "titik_gerai") continue;
    if (opts.min_omzet !== undefined && (p[9] || 0) < opts.min_omzet) continue;
    if (q && ![p[2], p[3], p[4], p[5], p[6]].join(" ").toLowerCase().includes(q)) {
      continue;
    }
    total++;
    if (out.length < limit) out.push(toResult(p));
  }
  return {
    total_cocok: total,
    dikembalikan: out.length,
    snapshot: KOPDES_SNAPSHOT,
    catatan:
      KOPDES_HONEST_NOTE +
      " 427 titik bertanda koordinat_meragukan=1 (koordinat kemungkinan salah tempat).",
    kopdes: out,
  };
}

let summaryCache: any = null;

export function kopdesSummary(opts?: {
  provinsi?: string;
  kabupaten?: string;
  kecamatan?: string;
}) {
  const prov = (opts?.provinsi ?? "").trim().toLowerCase();
  const kab = (opts?.kabupaten ?? "").trim().toLowerCase();
  const kec = (opts?.kecamatan ?? "").trim().toLowerCase();
  const filtered = prov || kab || kec;
  // Tanpa filter: pakai cache nasional. Dengan filter: hitung fresh (scan 83 ribu
  // baris itu murah) supaya pertanyaan lanjutan per wilayah bisa dijawab.
  if (!filtered && summaryCache) return summaryCache;
  const all = rows().filter((p: any) => {
    if (prov && p[6].toLowerCase() !== prov) return false;
    if (kab && p[5].toLowerCase() !== kab) return false;
    if (kec && p[4].toLowerCase() !== kec) return false;
    return true;
  });
  let gerai = 0;
  let omzetRows = 0;
  let totalOmzet = 0;
  let totalTrx = 0;
  let meragukan = 0;
  let beroperasi = 0;
  let statusKosong = 0;
  const byProv = new Map<string, number>();
  const byKec = new Map<string, number>();
  for (const p of all) {
    if (p[7] === "titik_gerai") gerai++;
    if ((p[9] || 0) > 0) {
      omzetRows++;
      totalOmzet += p[9];
    }
    totalTrx += p[10] || 0;
    if (p[12] === 1) meragukan++;
    if (String(p[8] ?? "").toLowerCase() === "beroperasi") beroperasi++;
    else if (!String(p[8] ?? "").trim()) statusKosong++;
    byProv.set(p[6], (byProv.get(p[6]) ?? 0) + 1);
    byKec.set(p[4], (byKec.get(p[4]) ?? 0) + 1);
  }
  const topProvinsi = [...byProv.entries()]
    .sort((a, b) => b[1] - a[1])
    .slice(0, 10)
    .map(([provinsi, jumlah]) => ({ provinsi, jumlah }));
  const topKecamatan = [...byKec.entries()]
    .sort((a, b) => b[1] - a[1])
    .slice(0, 10)
    .map(([kecamatan, jumlah]) => ({ kecamatan, jumlah }));
  const cakupan = filtered
    ? [opts?.kecamatan, opts?.kabupaten, opts?.provinsi]
        .filter(Boolean)
        .join(", ")
    : "Nasional";
  const out: any = {
    cakupan,
    total: all.length,
    jumlah_provinsi: byProv.size,
    titik_gerai_asli: gerai,
    titik_posisi_desa: all.length - gerai,
    beroperasi,
    status_tidak_tercatat: statusKosong,
    baris_dengan_omzet: omzetRows,
    total_omzet_rp: totalOmzet,
    total_transaksi: totalTrx,
    koordinat_meragukan: meragukan,
    provinsi_terbanyak: topProvinsi,
    snapshot: KOPDES_SNAPSHOT,
    sumber:
      "SIMKOPDES via mirror danylaksono kopdes-report (CC-BY-4.0), diperkaya agy (titik gerai) + Hermes RMS",
    catatan:
      KOPDES_HONEST_NOTE +
      " Status operasional kosong berarti tidak tercatat di data, bukan berarti tidak beroperasi.",
  };
  if (filtered) out.kecamatan_terbanyak = topKecamatan;
  if (!filtered) summaryCache = out;
  return out;
}

export function kopdesNear(opts: {
  lat: number;
  lon: number;
  radius_km?: number;
  limit?: number;
}) {
  const radius = Math.max(1, Math.min(opts.radius_km ?? 25, 200));
  const limit = Math.max(1, Math.min(opts.limit ?? 10, 30));
  const out: KopdesResult[] = [];
  for (const p of rows()) {
    const d = haversineKm(opts.lat, opts.lon, p[0], p[1]);
    if (d > radius) continue;
    const r = toResult(p);
    r.distance_km = Math.round(d * 10) / 10;
    out.push(r);
  }
  out.sort((a, b) => (a.distance_km ?? 0) - (b.distance_km ?? 0));
  return {
    pusat: { lat: opts.lat, lon: opts.lon },
    radius_km: radius,
    total_dalam_radius: out.length,
    dikembalikan: Math.min(out.length, limit),
    snapshot: KOPDES_SNAPSHOT,
    catatan: KOPDES_HONEST_NOTE,
    kopdes: out.slice(0, limit),
  };
}

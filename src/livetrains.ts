/**
 * Posisi LIVE kereta (GPS SEPOOR).
 *
 * Sumber: WebSocket publik 168Railway (wss://realtime.168railway.com/ws/trains?v=2),
 * sama seperti yang dipakai halaman SEPOOR. Feed mengirim:
 *   - initial_data: data.trains (daftar kereta, TANPA posisi)
 *   - train_updates: data = array berisi averagePosition {lat, lng} per kereta
 * Pesan ping dikirim tiap 30 detik; koneksi yang putus disambung ulang.
 *
 * Privasi (sesuai SEPOOR): feed juga membawa `usernames` per kereta — field
 * itu TIDAK PERNAH dibaca/disimpan; hanya averagePosition agregat yang dipakai.
 *
 * Klien WebSocket hidup di level modul (satu koneksi per proses MCP),
 * terhubung malas saat tool pertama kali dipanggil, lalu tetap menyala dan
 * mengisi cache posisi. Entri yang lebih tua dari 10 menit dianggap basi
 * dan tidak ditampilkan.
 */
import { loadTrains } from "./nusantara.js";

const WS_URL = "wss://realtime.168railway.com/ws/trains?v=2";
const STALE_MS = 10 * 60 * 1000;

export interface LiveTrain {
  code: string;
  name: string | null;
  relation: string | null;
  lat: number;
  lng: number;
  speed_kmh: number | null;
  updated_at: string;
  updated_seconds_ago: number;
}

interface CacheEntry {
  code: string;
  lat: number;
  lng: number;
  speed: number | null;
  ts: number;
}

const cache = new Map<string, CacheEntry>(); // normCode -> entry
let ws: WebSocket | null = null;
let wsConnected = false;
let wsTries = 0;
let lastMessageAt = 0;
let started = false;

function normCode(s: string): string {
  return (s || "").toUpperCase().replace(/[^A-Z0-9]/g, "");
}

function connectWS() {
  try {
    ws = new WebSocket(WS_URL);
    ws.onopen = () => {
      wsConnected = true;
      wsTries = 0;
      setInterval(() => {
        try {
          ws?.send(JSON.stringify({ type: "ping", data: {} }));
        } catch {
          // abaikan
        }
      }, 30000);
    };
    ws.onmessage = (ev) => {
      try {
        const msg = JSON.parse(String(ev.data));
        lastMessageAt = Date.now();
        const list = Array.isArray(msg.data)
          ? msg.data
          : (msg.data?.trains ?? []);
        for (const t of list) {
          const num = t.trainNumber || t.trainId || t.train_number;
          const pos = t.averagePosition || t.position;
          if (!num || !pos || pos.lat == null || pos.lng == null) continue;
          cache.set(normCode(String(num)), {
            code: String(num),
            lat: pos.lat,
            lng: pos.lng,
            speed: t.averageSpeed ?? null,
            ts: Date.now(),
          });
        }
      } catch {
        // pesan rusak: abaikan
      }
    };
    ws.onerror = () => {
      try {
        ws?.close();
      } catch {
        // abaikan
      }
    };
    ws.onclose = () => {
      wsConnected = false;
      wsTries++;
      const delay = Math.min(4000 * wsTries, 60000);
      setTimeout(connectWS, delay);
    };
  } catch {
    wsConnected = false;
    wsTries++;
    setTimeout(connectWS, Math.min(4000 * wsTries, 60000));
  }
}

export function ensureLiveFeed() {
  if (!started) {
    started = true;
    connectWS();
  }
}

export function liveStatus() {
  return {
    connected: wsConnected,
    trains_cached: cache.size,
    last_message_seconds_ago:
      lastMessageAt > 0 ? Math.round((Date.now() - lastMessageAt) / 1000) : null,
  };
}

function joinSchedule(entry: CacheEntry): LiveTrain {
  const norm = normCode(entry.code);
  let name: string | null = null;
  let relation: string | null = null;
  try {
    const hit = loadTrains().find((t) => normCode(t.code) === norm);
    if (hit) {
      name = hit.name;
      relation = hit.relation;
    }
  } catch {
    // indeks kereta tidak tersedia: tetap kembalikan posisi
  }
  return {
    code: entry.code,
    name,
    relation,
    lat: entry.lat,
    lng: entry.lng,
    speed_kmh: entry.speed,
    updated_at: new Date(entry.ts).toISOString(),
    updated_seconds_ago: Math.round((Date.now() - entry.ts) / 1000),
  };
}

function freshEntries(): CacheEntry[] {
  const now = Date.now();
  const out: CacheEntry[] = [];
  for (const [key, e] of cache) {
    if (now - e.ts > STALE_MS) {
      cache.delete(key);
      continue;
    }
    out.push(e);
  }
  return out.sort((a, b) => b.ts - a.ts);
}

export function getLiveTrains(opts: { query?: string; limit?: number }) {
  ensureLiveFeed();
  const q = (opts.query ?? "").trim().toLowerCase();
  const limit = Math.max(1, Math.min(opts.limit ?? 20, 50));
  const all = freshEntries().map(joinSchedule);
  const filtered = q
    ? all.filter((t) =>
        [t.code, t.name ?? "", t.relation ?? ""]
          .join(" ")
          .toLowerCase()
          .includes(q),
      )
    : all;
  return {
    live: wsConnected || filtered.length > 0,
    status: liveStatus(),
    total: filtered.length,
    trains: filtered.slice(0, limit),
    note: "Posisi GPS live dari 168Railway (rata-rata posisi per kereta). Jadwal lengkap ada di search_trains/get_train.",
  };
}

export function getLiveTrain(code: string) {
  ensureLiveFeed();
  const norm = normCode(code);
  const entry = freshEntries().find((e) => normCode(e.code) === norm);
  if (!entry) {
    return {
      found: false,
      code,
      status: liveStatus(),
      note: "Kereta tidak sedang melaporkan GPS (atau kode salah). Cek jadwalnya di get_train.",
    };
  }
  return { found: true, train: joinSchedule(entry), status: liveStatus() };
}

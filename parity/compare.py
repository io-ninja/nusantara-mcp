"""Bandingkan keluaran tool TS (8196) vs Rust (8197) di belakang proxy cache (8190)."""
import json, sys, urllib.request
from mcp import rpc

TS, RS, PX = 8196, 8197, 8190
LONG = "a" * 81

CASES = [
    ("get_ships", {"bbox": "-11,95,6,141"}),
    ("get_ships", {"bbox": "-7.5,110,-6,111.5", "zoom": 9}),
    ("get_ships", {"bbox": " -8 , 112, -7 ,113 ", "zoom": 3.0}),
    ("get_ships", {"bbox": "1,,2,3"}),
    ("get_ships", {"bbox": "x"}),
    ("get_planes", {"bbox": "-11,95,6,141"}),
    ("get_ports", {}),
    ("get_ports", {"query": "Tanjung"}),
    ("get_airports", {"query": "cgk"}),
    ("get_airports", {}),
    ("search_trains", {"query": "Argo"}),
    ("search_trains", {"query": "", "limit": 50}),
    ("search_trains", {"query": "gambir", "type": "intercity", "limit": 5}),
    ("search_trains", {"query": "  KA 1 "}),
    ("get_train", {"code": "KA 10"}),
    ("get_train", {"code": "bk"}),
    ("get_train", {"code": "zzz"}),
    ("plan_trip", {"from": "Gambir", "to": "Bandung"}),
    ("plan_trip", {"from": "-6.9667,110.4167", "to": "Semarang Poncol", "numItineraries": 3, "maxTransfers": 1}),
    ("plan_trip", {"from": "Semarang Tawang", "to": "Surabaya Gubeng", "time": "2026-12-12T07:00:00+07:00"}),
    ("geocode_place", {"query": "Semarang Poncol"}),
    ("geocode_place", {"query": "Monas", "limit": 3}),
    ("search_food_prices", {"commodity": "bawang merah", "limit": 5}),
    ("search_food_prices", {"query": "jawa tengah"}),
    ("search_food_prices", {"lat": -6.9, "lon": 110.4, "radius_km": 100, "limit": 5}),
    ("search_food_prices", {"commodity": "  ", "limit": 2}),
    ("search_minerals", {"query": "emas", "limit": 5}),
    ("search_minerals", {"type": "Nikel"}),
    ("search_minerals", {}),
    ("search_fishing_ports", {"status": "operasional", "limit": 3}),
    ("search_fishing_ports", {"query": "PPN"}),
    ("search_commodity_datasets", {"hasCoordinates": True, "limit": 3}),
    ("search_commodity_datasets", {"commodity": "sawit"}),
    ("search_commodity_datasets", {"query": "big", "hasCoordinates": False}),
    ("commodity_polygons", {"layer": "sawit", "bbox": "-2,101,1,104", "limit": 2}),
    ("commodity_polygons", {"layer": "x", "bbox": "1,2,3,4"}),
    ("commodity_polygons", {"layer": "sawah", "bbox": "bad"}),
    ("commodity_summary", {"place": "Indramayu", "radius_km": 10}),
    ("search_kopdes", {"query": "Sukajaya"}),
    ("search_kopdes", {"query": "", "provinsi": "jawa barat", "gerai_only": True, "limit": 30}),
    ("search_kopdes", {"query": "x", "min_omzet": 1000000}),
    ("kopdes_summary", {}),
    ("kopdes_summary", {"kabupaten": "Kabupaten Indramayu"}),
    ("kopdes_summary", {"provinsi": "Jawa Barat", "kecamatan": "Kalijati"}),
    ("kopdes_summary", {"provinsi": "   "}),
    ("kopdes_near", {"lat": -6.55, "lon": 107.75}),
    ("kopdes_near", {"lat": -6.55, "lon": 107.75, "radius_km": 200, "limit": 30}),
    ("nearest_transit", {"place": "Semarang"}),
    ("nearest_transit", {"place": "-6.1754,106.8272", "radius_km": 3}),
    ("list_bus_services", {}),
    ("list_bus_koridor", {"service": "brt", "code": "TSMG"}),
    ("list_bus_koridor", {"service": "tbs"}),
    ("bus_routes", {"service": "kspn"}),
    ("get_live_buses", {"service": "brt"}),
    ("get_live_buses", {"service": "brt", "code": "TSMG", "koridor": "1"}),
    ("get_live_buses", {"service": "tbs", "code": "TBBS"}),
    ("get_live_akap", {"limit": 5}),
    ("get_live_akap", {"bbox": "-8,106,-6,112", "q": "akap", "limit": 3}),
    ("nusantara_status", {}),
    ("cc_news", {}),
    ("cc_news", {"kategori": "laut", "limit": 3}),
    ("cc_news", {"q": "KERETA "}),
    ("cc_weather", {"lat": -6.2, "lon": 106.8}),
    ("cc_weather", {"lat": -6.2049, "lon": 106.8451}),
    ("cc_geoportal_layers", {}),
    ("cc_geoportal_features", {"layer": "pelabuhan laut", "bbox": "-7,110,-6,111", "limit": 5}),
    ("cc_geoportal_features", {"layer": "zz", "bbox": "1,2,3,4"}),
    ("cc_geoportal_features", {"layer": "terminal bus", "bbox": "-8,106,-6,112"}),
    ("cc_geoportal_features", {"layer": "Jalur kereta api", "bbox": "-7,110,-6.8,110.5", "limit": 2}),
    ("cc_data_sources", {}),
    ("cc_data_sources", {"q": "bus"}),
    ("cc_oncall_network", {}),
    ("cc_guide", {}),
    ("cc_guide", {"topik": "metrik"}),
    ("cc_guide", {"topik": "playback"}),
    ("cc_guide", {"topik": "zzz"}),
    ("get_live_trains", {"limit": 3}),
    ("get_live_train", {"code": "KA 10"}),
    # validasi
    ("get_ships", {"zoom": 99}),
    ("get_ships", {"bbox": 5, "zoom": 1}),
    ("cc_geoportal_features", {"layer": "a", "bbox": None}),
    ("cc_news", {"kategori": "x", "q": LONG, "limit": "3"}),
    ("search_commodity_datasets", {"hasCoordinates": "yes", "limit": [1]}),
    ("get_train", {}),
    ("search_kopdes", {"query": "x", "limit": 2.5}),
    ("search_kopdes", {"query": "x", "limit": "3", "min_omzet": -1}),
    ("kopdes_near", {"lat": -11.5, "lon": 150}),
    ("search_trains", {"query": "x", "limit": 1e300}),
    ("search_trains", {"query": None, "type": True}),
    ("plan_trip", {"from": "a", "to": "b", "maxTransfers": -0.5}),
    ("get_live_buses", {}),
    ("get_train", {"code": "KA 10", "extra": 1}),
    ("nope", {}),
]

# Bagian yang bergantung pada koneksi WebSocket masing-masing proses.
def strip_live(name, v):
    if name in ("get_live_trains", "get_live_train"):
        return "<live>"
    if name == "nearest_transit" and isinstance(v, dict):
        v.get("live_nearby", {}).pop("trains", None)
    return v

def outcome(port, name, args):
    r = rpc(port, "tools/call", {"name": name, "arguments": args})
    if "error" in r:
        return ("rpc-error", r["error"].get("code"), r["error"].get("message"))
    res = r["result"]
    text = res["content"][0]["text"]
    return ("error" if res.get("isError") else "ok", text)

def phase(p):
    urllib.request.urlopen(f"http://127.0.0.1:{PX}/__phase/{p}").read()

only = sys.argv[1:]
fails = 0
for name, args in CASES:
    if only and name not in only:
        continue
    phase("ts")
    a = outcome(TS, name, args)
    phase("rust")
    b = outcome(RS, name, args)
    same = a == b
    if not same and a[0] == b[0] == "ok":
        ja, jb = json.loads(a[1]), json.loads(b[1])
        same = strip_live(name, ja) == strip_live(name, jb) and name not in ("get_live_trains", "get_live_train", "nearest_transit")
        if not same and strip_live(name, ja) == strip_live(name, jb):
            same = "live-only"
    status = "SAMA" if same is True else ("SAMA (kecuali data live)" if same == "live-only" else "BEDA")
    if status == "BEDA":
        fails += 1
        import difflib
        da = a[-1].splitlines() if isinstance(a[-1], str) else [str(a)]
        db = b[-1].splitlines() if isinstance(b[-1], str) else [str(b)]
        diff = list(difflib.unified_diff(da, db, "ts", "rust", n=1, lineterm=""))
        print(f"BEDA  {name} {json.dumps(args)[:80]}  [{a[0]} vs {b[0]}]")
        print("\n".join(diff[:30]))
    else:
        print(f"{status:5} {name} {json.dumps(args)[:80]}  [{a[0]}]")
misses = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{PX}/__misses").read())
print(f"\n{fails} beda; URL upstream yang hanya diminta Rust: {len(misses)}")
for m in misses[:20]:
    print("  MISS", m)

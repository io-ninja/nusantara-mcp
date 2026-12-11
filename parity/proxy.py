"""Proxy cache untuk uji kesetaraan TS vs Rust.

/nus/*   -> NUSANTARA backend publik
/cc/*    -> Command Center
/motis/* -> MOTIS (header Authorization diteruskan)

Respons di-cache per path+query; fase 'rust' mencatat MISS (= URL upstream
yang dibuat versi Rust berbeda dari TS).
"""
import json, os, subprocess, sys, threading
from http.server import ThreadingHTTPServer, BaseHTTPRequestHandler

UP = {
    "/nus": "https://nusantara.i-o.my.id",
    "/cc": "https://djitm-platform.nginovasi.id/nusantara",
    "/motis": os.environ["MOTIS_API_BASE"].rstrip("/"),
}
cache, locks, glock = {}, {}, threading.Lock()
state = {"phase": "ts", "misses": []}

class H(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        if self.path.startswith("/__phase/"):
            state["phase"] = self.path.split("/")[-1]
            return self.reply(200, b"ok")
        if self.path == "/__misses":
            return self.reply(200, json.dumps(state["misses"]).encode())
        prefix = "/" + self.path.split("/")[1]
        if prefix not in UP:
            return self.reply(404, b"no route")
        key = self.path
        with glock:
            lk = locks.setdefault(key, threading.Lock())
        with lk:
            if key not in cache:
                if state["phase"] == "rust":
                    state["misses"].append(key)
                url = UP[prefix] + self.path[len(prefix):]
                hdr = {"User-Agent": self.headers.get("User-Agent", "x"), "Accept": "*/*"}
                for h in ("Authorization", "X-Requested-With"):
                    if self.headers.get(h):
                        hdr[h] = self.headers[h]
                cmd = ["curl", "-s", "--compressed", "-m", "60", "-o", "-", "-w", "\n%{http_code}"]
                for k, v in hdr.items():
                    cmd += ["-H", f"{k}: {v}"]
                out = subprocess.run(cmd + [url], capture_output=True).stdout
                body, _, code = out.rpartition(b"\n")
                cache[key] = (int(code or 502) or 502, body)
            st, body = cache[key]
        self.reply(st, body)

    def reply(self, st, body):
        self.send_response(st)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), H).serve_forever()

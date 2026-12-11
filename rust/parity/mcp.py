import json, sys, urllib.request
def rpc(port, method, params=None, id_=1, raw=False):
    body = {"jsonrpc":"2.0","id":id_,"method":method}
    if params is not None: body["params"]=params
    req = urllib.request.Request(f"http://127.0.0.1:{port}/mcp", data=json.dumps(body).encode(),
        headers={"content-type":"application/json","accept":"application/json, text/event-stream",
                 "mcp-protocol-version":"2025-11-25"})
    try:
        r = urllib.request.urlopen(req, timeout=120); txt = r.read().decode()
    except urllib.error.HTTPError as e:
        txt = e.read().decode()
    if txt.startswith("event:") or txt.startswith("data:") or "\ndata:" in txt:
        txt = [l[5:].strip() for l in txt.splitlines() if l.startswith("data:")][-1]
    return txt if raw else json.loads(txt)
def call(port, name, args):
    return rpc(port, "tools/call", {"name":name, "arguments":args})
if __name__ == "__main__":
    port=int(sys.argv[1]); m=sys.argv[2]; p=json.loads(sys.argv[3]) if len(sys.argv)>3 else None
    print(json.dumps(rpc(port,m,p), ensure_ascii=False, indent=1))

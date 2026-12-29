"""race.py PROGRAM MODEL.gguf [LEVEL] [SEED] [PARTS]: how fast and how right is Basira with this model on this computer?

Opens race.html in Chrome, starts the app for this test only and has it do the whole page by itself. PROGRAM is the finished
app, on macOS Basira.app/Contents/MacOS/basira. Needs Python and Chrome. Do not touch the mouse while it runs.
"""
import base64, http.server, json, os, pathlib, shutil, socketserver, subprocess, sys, tempfile, threading, time

exe, model = (os.path.abspath(p) for p in sys.argv[1:3])
level, seed, parts = (sys.argv[3:6] + ["1", "11", ""][len(sys.argv) - 3:])[:3]                       # parts as in race.html: drag,join
here, tmp, came = pathlib.Path(__file__).parent, tempfile.mkdtemp(), []
sys.stdout.reconfigure(encoding="utf8")


class Page(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a):
        super().__init__(*a, directory=here)

    def do_POST(self):
        came.append(json.loads(self.rfile.read(int(self.headers["Content-Length"]))))
        self.send_response(204)
        self.end_headers()

    def log_message(self, *_):
        pass


class Web(http.server.ThreadingHTTPServer):
    def server_bind(self):                                      # the usual one asks the network for a name, and macOS asks the person about it
        socketserver.TCPServer.server_bind(self)
        self.server_name, self.server_port = self.server_address[:2]


web = Web(("127.0.0.1", 0), Page)
threading.Thread(target=web.serve_forever, daemon=True).start()

home = os.path.join(tmp, "home")
os.mkdir(home)
json.dump({"model": model, "lang": "en"}, open(os.path.join(home, "settings.json"), "w"))
os.environ["BASIRA_HOME"] = home
app = subprocess.Popen([exe], stdout=open(os.path.join(tmp, "app.txt"), "wb"), stderr=subprocess.STDOUT)
time.sleep(4)
if app.poll() is not None:
    sys.exit("The app ended at once. Is Basira open already? Then quit it first.")
p = subprocess.Popen([exe, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf8")
n = 0


def call(method, **params):
    global n
    n += 1
    p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": n, "method": method, "params": params}) + "\n")
    p.stdin.flush()
    return json.loads(p.stdout.readline())["result"]


def goal(words, seconds):
    t = call("tools/call", name="goal", arguments={"goal": words, "live": True, "seconds": seconds})["content"][0]["text"]
    for l in t.splitlines():
        if l.startswith("{"):
            return json.loads(l), t
    return {}, t


chrome = next((c for c in (os.environ.get("CHROME"), "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", shutil.which("google-chrome"), shutil.which("chromium"), r"C:\Program Files\Google\Chrome\Application\chrome.exe") if c and os.path.exists(c)), None)
if not chrome:
    sys.exit("Chrome is not here; set CHROME to its program")
call("initialize", protocolVersion="2025-06-18", capabilities={}, clientInfo={"name": "race"})
flags = ["--no-first-run", "--no-default-browser-check", "--password-store=basic", "--use-mock-keychain", "--force-renderer-accessibility", "--disable-features=Translate", "--window-size=1200,860", f"--user-data-dir={os.path.join(tmp, 'chrome')}"]
os.makedirs(os.path.join(tmp, "chrome", "Default"))
json.dump({"translate": {"enabled": False}}, open(os.path.join(tmp, "chrome", "Default", "Preferences"), "w"))
browser = subprocess.Popen([chrome, *flags, *os.environ.get("CHROME_FLAGS", "").split(), f"http://127.0.0.1:{web.server_port}/race.html?once&level={level}&seed={seed}{parts and "&parts=" + parts}"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(8)
t, began, looks, words, turns = time.time(), None, 0, "", []
while not came and time.time() - (began or t) < 480:           # the first look waits for the model; a slow computer goes on where the time ran out
    r, words = goal("Start, then do each time what the screen asks", 170)
    looks += r.get("looks") or 0
    turns += r.get("turns") or []
    if looks and not began:
        began = time.time() - 170
    print(f"{time.time() - t:.0f} s, {looks} looks", "" if r.get("looks") else words[:300].replace("\n", " | "), flush=True)
    if not came and not r.get("looks"):
        time.sleep(5)
time.sleep(1)
seen = call("tools/call", name="look", arguments={"image": True})["content"]
for c in seen:
    if c["type"] == "image":
        open(f"race-{level}-{seed}.png", "wb").write(base64.b64decode(c["data"]))
card = json.load(open(os.path.join(home, "card.json"))) if os.path.exists(os.path.join(home, "card.json")) else {}
end = came[-1] if came else {}
d, kinds = end.get("done", []), {}
for k in dict.fromkeys(x["part"] for x in d):
    of = [x for x in d if x["part"] == k]
    kinds[k] = sum(x["ok"] for x in of), len(of), round(sorted(x["ms"] for x in of)[len(of) // 2])
print(json.dumps({"card (true: it carries the model)": card, "looks": looks, "one turn in ms (reading the screen, thinking, all)": [sorted(x[k] for x in turns)[len(turns) // 2] for k in range(3)] if turns else None, "seconds": end.get("seconds"), "right": sum(x["ok"] for x in d), "of": len(d), "each kind (right, of, middle time in ms)": kinds, "noughts and crosses": end.get("results")}, ensure_ascii=False))
print(words[:1500] + "\n" + "\n".join(c["text"] for c in seen if c["type"] == "text")[:3000] if not end else "")
for x in (p, browser, app):
    x.terminate()
print("What the app said:\n" + open(os.path.join(tmp, "app.txt"), encoding="utf8", errors="replace").read()[-1500:])
sys.exit(not end)

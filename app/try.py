"""try.py PROGRAM EDITOR: does the finished app work? Speaks to it as an AI program does and checks what stands in the editor."""
import base64, json, os, subprocess, sys, tempfile, time

exe, editor = sys.argv[1:3]
sys.stdout.reconfigure(encoding="utf8")                                                             # Windows would write in its own old way
os.environ["BASIRA_HOME"] = tempfile.mkdtemp()                                                          # its settings and its last words
os.environ["RUST_BACKTRACE"] = "1"
heard = open("app.txt", "w+b")
app = subprocess.Popen([exe], stdout=heard, stderr=heard)
time.sleep(4)
p = subprocess.Popen([exe, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf8")
n = 0


def call(method, **params):
    global n
    n += 1
    p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": n, "method": method, "params": params}) + "\n")
    p.stdin.flush()
    r = json.loads(p.stdout.readline())
    assert r["id"] == n, r
    return r["result"]


def tool(name, **a):
    t = time.time()
    r = call("tools/call", name=name, arguments=a)
    text = r["content"][0]["text"]
    print(f"== {name} {time.time() - t:.2f} s\n{text}\n", flush=True)
    return text, r


def picture(r, to):
    for c in r["content"]:
        if c["type"] == "image":
            open(to, "wb").write(base64.b64decode(c["data"]))


print(call("initialize", protocolVersion="2025-06-18", capabilities={}, clientInfo={"name": "try"})["serverInfo"])
assert [t["name"] for t in call("tools/list")["tools"]] == ["do", "look"]                             # no model yet: a goal is not offered
_, r = tool("look", image=True)
picture(r, "seen-1.png")
if editor == "TextEdit":
    open("/tmp/note.txt", "w").write("a text")
    first = [{"do": "open", "app": editor, "file": "/tmp/note.txt"}, {"do": "key", "keys": "cmd+a"}]
else:
    first = [{"do": "open", "app": editor}]
said = "Hello from Basira 123"
typing = [{"do": "type", "text": said}, {"do": "wait", "seconds": 0.5}]
text, r = tool("do", steps=first + typing, image=True)
if '"no_field"' in text and "[No]" in text:                                                         # "Restore the last session?": nothing was typed into the question
    text, r = tool("do", steps=[{"do": "click", "target": "No"}, {"do": "wait", "seconds": 1}] + typing, image=True)
picture(r, "seen-2.png")
ok = said in text
if editor == "TextEdit":                                                                           # its menus stand at the top of the screen, not in the window
    text, _ = tool("do", steps=[{"do": "click", "target": "File"}, {"do": "wait", "seconds": 0.5}])
    ok = ok and '"done":"2/2"' in text and "Duplicate" in text
    tool("do", steps=[{"do": "key", "keys": "escape"}])
text, _ = tool("do", steps=[{"do": "key", "keys": "shift+delete"}])                                # deleting is forbidden as the app comes
ok = ok and "refused" in text
text, _ = tool("goal", goal="write a letter")                                                       # and without a model a goal says so
ok = ok and "model" in text
p.stdin.close()
if app.poll() is not None:
    print("THE APP ENDED BY ITSELF", hex(app.poll() & 0xFFFFFFFF))
    ok = False
app.terminate()
app.wait()
heard.seek(0)
said = heard.read().decode("utf8", "replace")
print("What the app said:\n" + "\n".join(l for l in said.splitlines() if "/rustc/" not in l)[:9000])
print("IT WORKS" if ok else "IT DOES NOT WORK")
sys.exit(not ok)

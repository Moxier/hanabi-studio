#!/usr/bin/env python3
"""Moves every slider of every effect in a real Hanabi window and looks for light that goes wrong.

    python3 check-lights.py <app binary> <model.pmx> <repo folder> <output folder> [effect names...]

FAIL (exit code 1): the sun still shows with its strength at 0, or an effect that only adds light
makes a pixel darker (black dashes from a not-a-number do).
LOOK: a picture jumps between two neighbouring steps. Often right (a threshold, a zoom): open the
sheet and decide. One contact sheet per effect is saved; read all of them before a PR.
Needs numpy and Pillow, and a free port 7999. Starts and stops only its own window; its settings
go to a throwaway HOME."""
import json, os, re, subprocess, sys, tempfile, time, urllib.request
import numpy as np
from PIL import Image, ImageDraw

BIN, MODEL, REPO, OUT = [os.path.abspath(a) for a in sys.argv[1:5]]
ONLY = sys.argv[5:]
PORT = 7999
os.makedirs(OUT, exist_ok=True)
fails, looks = [], []
ADDS = ("Light Beams", "Light Shafts", "Bloom", "Particles")  # they add light, and nothing else


def call(tool, **args):
    body = json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}}).encode()
    req = urllib.request.Request(f"http://127.0.0.1:{PORT}/mcp", body, {"Content-Type": "application/json"})
    r = json.load(urllib.request.urlopen(req, timeout=120))
    if r.get("error") or r.get("result", {}).get("isError"):
        raise RuntimeError(f"{tool}: {str(r)[:300]}")
    text = r["result"]["content"][0].get("text", "")
    try:
        return json.loads(text)
    except ValueError:
        return text


class App:
    def __enter__(self):
        self.home = tempfile.TemporaryDirectory()
        env = dict(os.environ, HOME=self.home.name, XDG_CONFIG_HOME=self.home.name + "/.config")
        self.p = subprocess.Popen([BIN, "--mcp-port", str(PORT), "--window", "1200x760", "--empty", MODEL], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for _ in range(120):
            time.sleep(0.5)
            if self.p.poll() is not None:
                raise RuntimeError("the app closed at once")
            try:
                call("get_status")
                break
            except OSError:
                pass
        time.sleep(2)
        call("set_physics", settings={"mode": "off"})
        call("set_render_settings", view_quality="low", picture_quality="Medium")
        call("set_light", color=[0.6] * 3, direction=[0.35, -0.75, 0.6])
        call("set_camera", target=[0, 9.5, 0], distance=-44, rotation=[4, 20, 0], fov=30)
        return self

    def __exit__(self, *_):
        self.p.terminate()
        self.p.wait()
        self.home.cleanup()


def pic():
    f = os.path.join(OUT, "_now.png")
    if os.path.exists(f):
        os.remove(f)
    call("render_image", path=f, width=480, height=480)
    end = time.time() + 60
    while time.time() < end:
        time.sleep(0.12)
        if os.path.exists(f) and not call("get_scene").get("still_job"):
            return np.asarray(Image.open(f).convert("RGB")).astype(int)
    raise RuntimeError("no picture after 60 s")


def setp(node, name, value):
    call("set_effect_param", node=node, param=name, value=value)


def effects():
    src = open(os.path.join(REPO, "src/effects.rs"), encoding="utf-8").read()
    heads = list(re.finditer(r'\n            \w+ => \(\s*"([^"]+)",\s*"[^"]+"', src))
    for i, h in enumerate(heads):
        block = src[h.start() : heads[i + 1].start() if i + 1 < len(heads) else h.start() + 6000]
        nums = re.findall(r'fl\("\w+",\s*"([^"]+)",\s*(-?[\d.]+),\s*(-?[\d.]+),\s*(-?[\d.]+)', block)
        if nums:
            yield h[1], [(n, float(lo), float(hi), float(d)) for n, lo, hi, d in nums]


def no_sun_no_trace():
    """With the sun at 0, turning it may not change a single pixel: floor, water, model."""
    suns = [[0.35, -0.75, 0.6], [0.342, -0.35, -0.94], [-0.8, -0.3, 0.1]]
    for what in ("floor", "water"):
        with App():
            call("add_effect_node", node="Ray Lighting")
            if what == "water":
                call("add_effect_node", node="Water Surface")
            call("set_camera", target=[0, 4, 0], distance=-44, rotation=[-14, 20, 0], fov=30)
            setp("Ray Lighting", "Sun strength", 0.0)
            shots = []
            for d in suns:
                call("set_light", direction=d)
                shots.append(pic())
            n = max(int((np.abs(s - shots[0]).max(2) > 2).sum()) for s in shots[1:])
            print(f"{'FAIL' if n else 'ok  '} no sun, {what}: {n} pixels still follow the sun", flush=True)
            if n:
                fails.append(f"no sun, {what}")


def sweep(title, sliders):
    with App():
        if title != "Ray Lighting":
            call("add_effect_node", node="Ray Lighting")
        ref = pic()
        call("add_effect_node", node=title)
        sheet = Image.new("RGB", (120 + 7 * 200, 200 * len(sliders)), (20, 20, 26))
        text = ImageDraw.Draw(sheet)
        for y, (name, lo, hi, default) in enumerate(sliders):
            shots = []
            for k in range(7):
                setp(title, name, lo + (hi - lo) * k / 6)
                shots.append(pic())
                sheet.paste(Image.fromarray(shots[-1].astype("uint8")).resize((200, 200)), (120 + 200 * k, 200 * y))
            setp(title, name, default)
            text.text((4, 200 * y + 92), f"{name}\n{lo:g} to {hi:g}", fill=(255, 255, 255))
            bad = max(int(((s - ref).min(2) < -6).sum()) for s in shots) if title in ADDS else 0
            step = [float(np.abs(b - a).mean()) for a, b in zip(shots, shots[1:])]
            if bad:
                fails.append(f"{title} / {name}: {bad} pixels got darker")
            elif max(step) > 2 and max(step) > 3 * sorted(step)[-2]:
                looks.append(f"{title} / {name}: jumps at step {step.index(max(step)) + 1}")
        sheet.save(os.path.join(OUT, title.replace(" ", "_") + ".png"))
    print("swept", title, flush=True)


if not ONLY:
    no_sun_no_trace()
for t, s in effects():
    if not ONLY or t in ONLY:
        sweep(t, s)
if os.path.exists(os.path.join(OUT, "_now.png")):
    os.remove(os.path.join(OUT, "_now.png"))
print("\n".join(["LOOK " + x for x in looks] + ["FAIL " + x for x in fails]) or "nothing to look at")
sys.exit(bool(fails))

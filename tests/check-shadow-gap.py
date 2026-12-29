#!/usr/bin/env python3
"""Do things close to a surface throw a shadow on it? Starts Hanabi Studio, opens a wall with small plates
in front of it, renders it and reads the picture. Needs a screen, ffmpeg and Python, nothing else.

    python3 check-shadow-gap.py path/to/hanabi-studio

Checks the sun at Low, High and Ultra: plates 0.3 and 1 unit in front of the wall must darken it, and a wall
lit at a low angle must not shadow itself."""
import json, math, os, struct, subprocess, sys, tempfile, time, urllib.request

APP, PORT, W, H = sys.argv[1], 7997, 1200, 900
DIST, FOV, PLATE = 45.0, 30.0, 4.0  # camera distance, its angle, side of a plate
PLATES = [(-6.0, 0.1), (0.0, 0.3), (6.0, 1.0)]  # x of its centre, gap to the wall in units


def model(path):
    f = lambda *a: struct.pack("<%df" % len(a), *a)
    i = lambda x: struct.pack("<i", x)
    t = lambda s: i(len(s)) + s.encode()
    quads = [(0.0, 10.0, 20.0, 0.0)] + [(x, 10.0, PLATE, -gap) for x, gap in PLATES]
    o = b"PMX " + f(2.0) + bytes([8, 1, 0, 4, 4, 4, 4, 4, 4]) + t("wall") * 4 + i(4 * len(quads))
    for x, y, s, z in quads:
        for dx, dy in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
            o += f(x + dx * s / 2, y + dy * s / 2, z, 0, 0, -1, 0, 0) + bytes([0]) + i(0) + f(1.0)
    faces = [4 * q + k for q in range(len(quads)) for k in (0, 2, 1, 0, 3, 2)]
    o += i(len(faces)) + b"".join(map(i, faces)) + i(0) + i(1) + t("wall") * 2
    # double-sided, throws and takes shadows, no outline
    o += f(0.8, 0.8, 0.8, 1, 0, 0, 0, 5, 0.4, 0.4, 0.4) + bytes([1 | 4 | 8]) + f(0, 0, 0, 1, 0)
    o += i(-1) + i(-1) + bytes([0, 1, 0]) + t("") + i(len(faces))
    o += i(1) + t("root") * 2 + f(0, 0, 0) + i(-1) + i(0) + struct.pack("<H", 0x1E) + f(0, 1, 0) + i(0) * 4
    open(path, "wb").write(o)


def call(tool, **a):
    body = json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": a}})
    req = urllib.request.Request(f"http://127.0.0.1:{PORT}/mcp", body.encode(), {"Content-Type": "application/json"})
    r = json.load(urllib.request.urlopen(req, timeout=120))
    if r.get("error") or r["result"].get("isError"):
        sys.exit(f"{tool}: {r}")
    text = r["result"]["content"][0].get("text", "")
    try:
        return json.loads(text)
    except ValueError:
        return text


def picture(tmp, quality, angle):
    """Renders the wall with the sun coming from above, `angle` degrees off the wall's normal."""
    a, path = math.radians(angle), os.path.join(tmp, f"{quality}-{angle}.png")
    call("set_light", color=[0.6, 0.6, 0.6], direction=[0, -math.sin(a), math.cos(a)])
    call("set_render_settings", picture_quality=quality)
    call("render_image", path=path, width=W, height=H)
    for _ in range(240):
        time.sleep(0.5)
        if os.path.exists(path) and not call("get_scene").get("still_job"):
            break
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", path, "-f", "rawvideo", "-pix_fmt", "gray", "-"], stdout=subprocess.PIPE, check=True).stdout
    assert len(raw) == W * H, "unexpected picture size"
    per_unit = H / (2 * DIST * math.tan(math.radians(FOV / 2)))

    def at(x, y):  # average of 3 x 3 pixels at a point on the wall
        px, py = round(W / 2 + x * per_unit), round(H / 2 - (y - 10) * per_unit)
        return sum(raw[(py + b) * W + px + c] for b in (-1, 0, 1) for c in (-1, 0, 1)) / 9

    return at


def main():
    bad = 0
    with tempfile.TemporaryDirectory() as tmp:
        model(os.path.join(tmp, "wall.pmx"))
        env = dict(os.environ, HOME=tmp, XDG_CONFIG_HOME=tmp)  # leaves the owner's settings alone
        app = subprocess.Popen([APP, "--mcp-port", str(PORT), "--window", "1000x640", "--empty", os.path.join(tmp, "wall.pmx")], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            for _ in range(60):
                time.sleep(1)
                try:
                    call("get_scene")
                    break
                except OSError:
                    pass
            call("set_camera", target=[0, 10, 0], distance=-DIST, rotation=[0, 0, 0], fov=FOV)
            for quality in ("Low", "High", "Ultra"):
                at = picture(tmp, quality, 55)
                lit = at(3, 3)
                for x, gap in PLATES:
                    # the middle of the strip of shadow that shows below the plate
                    v = at(x, 10 - PLATE / 2 - gap * math.tan(math.radians(55)) / 2) / lit
                    need = gap >= 0.3
                    ok = v < 0.95 or not need
                    bad += not ok
                    print(f"{'ok  ' if ok else 'FAIL'}  {quality:5}  plate {gap} units away: brightness {v:.2f} of the lit wall" + ("" if need else " (for information)"))
                at = picture(tmp, quality, 78)
                spots = [at(x / 4, y / 4) for x in range(-36, 37) for y in range(53, 77)]  # above the plates: no real shadow there
                v = min(spots) / max(spots)
                ok = v > 0.97
                bad += not ok
                print(f"{'ok  ' if ok else 'FAIL'}  {quality:5}  bare wall, low sun: darkest spot {v:.2f} of the brightest")
        finally:
            app.terminate()
            app.wait()
    sys.exit(1 if bad else 0)


main()

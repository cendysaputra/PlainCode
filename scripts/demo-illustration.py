"""Draws docs/demo.gif as an illustration of PlainCode.

It copies the web UI's layout, colours and the preview sample answer, but it is
drawn with Pillow, not recorded. Use it where no browser is available; the
real recording comes from scripts/demo-gif.mjs (the "Demo GIF" CI workflow).

    python3 scripts/demo-illustration.py . docs/demo.gif

Needs Pillow, ffmpeg, the Inter font and DejaVu Sans Mono.
"""
import os, re, subprocess, sys
from PIL import Image, ImageDraw, ImageFont

ROOT = sys.argv[1]
OUT = sys.argv[2]
FR = os.path.join(__import__("tempfile").gettempdir(), "plaincode-demo-frames")
os.makedirs(FR, exist_ok=True)
for f in os.listdir(FR):
    os.remove(os.path.join(FR, f))

S = 2  # supersample
W, H = 960, 600
INTER = "/usr/share/fonts/opentype/inter/Inter-%s.otf"
MONO = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"
MONOB = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf"

def font(kind, size):
    path = MONO if kind == "mono" else MONOB if kind == "monob" else INTER % kind
    return ImageFont.truetype(path, size * S)

F = {
    "hint": font("SemiBold", 17), "tab": font("Regular", 12), "code": font("mono", 13),
    "key": font("SemiBold", 19), "plus": font("SemiBold", 22),
    "title": font("SemiBold", 13), "small": font("Regular", 11.5), "smallb": font("Medium", 11.5),
    "body": font("Regular", 12.5), "bold": font("SemiBold", 12.5), "head": font("SemiBold", 12.5),
    "icode": font("mono", 11.5), "pre": font("mono", 11.5),
}

def hexc(h, a=255):
    h = h.lstrip("#")
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4)) + (a,)

def s(v):
    return int(round(v * S))

# ---------------------------------------------------------------- background
bg = Image.new("RGBA", (s(W), s(H)))
g1, g2, g3 = hexc("#1e3a8a"), hexc("#2563eb"), hexc("#38bdf8")
grad = Image.new("RGBA", (256, 1))
for x in range(256):
    t = x / 255
    a, b, u = (g1, g2, t / 0.45) if t < 0.45 else (g2, g3, (t - 0.45) / 0.55)
    grad.putpixel((x, 0), tuple(int(a[i] + (b[i] - a[i]) * u) for i in range(3)) + (255,))
big = grad.resize((s(W + H), s(W + H)))
big = big.rotate(-32, resample=Image.BICUBIC)
bg.paste(big.crop(((big.width - s(W)) // 2, (big.height - s(H)) // 2, (big.width - s(W)) // 2 + s(W), (big.height - s(H)) // 2 + s(H))))

def shadow(img, box, radius, blur=18, alpha=90, dy=14):
    from PIL import ImageFilter
    sh = Image.new("RGBA", img.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(sh)
    x0, y0, x1, y1 = box
    d.rounded_rectangle((s(x0), s(y0 + dy), s(x1), s(y1 + dy)), s(radius), fill=(0, 0, 0, alpha))
    sh = sh.filter(ImageFilter.GaussianBlur(s(blur)))
    img.alpha_composite(sh)

# ---------------------------------------------------------------- editor
CODE = [
    [("const", "k"), (" harga = [", ""), ("12000", "n"), (", ", ""), ("8500", "n"), (", ", ""), ("4000", "n"), ("];", "")],
    [("const", "k"), (" total = harga.", ""), ("reduce", "f"), ("((jumlah, h) => jumlah + h, ", ""), ("0", "n"), (");", "")],
    [("const", "k"), (" diskon = total > ", ""), ("20000", "n"), (" ? total * ", ""), ("0.1", "n"), (" : ", ""), ("0", "n"), (";", "")],
    [("console.", ""), ("log", "f"), ("(", ""), ("`Bayar: ${", "s"), ("total - diskon", ""), ("}`", "s"), (");", "")],
]
COL = {"": "#cdd6f4", "k": "#cba6f7", "n": "#fab387", "s": "#a6e3a1", "f": "#89b4fa"}
EX, EY, EW, EH = 28, 70, 496, 300

def draw_editor(img, selected):
    shadow(img, (EX, EY, EX + EW, EY + EH), 10)
    d = ImageDraw.Draw(img)
    d.rounded_rectangle((s(EX), s(EY), s(EX + EW), s(EY + EH)), s(10), fill=hexc("#1e1e2e"))
    d.rounded_rectangle((s(EX), s(EY), s(EX + EW), s(EY + 34)), s(10), fill=hexc("#181825"))
    d.rectangle((s(EX), s(EY + 24), s(EX + EW), s(EY + 34)), fill=hexc("#181825"))
    for i, c in enumerate(["#f38ba8", "#f9e2af", "#a6e3a1"]):
        cx = EX + 18 + i * 19
        d.ellipse((s(cx - 5.5), s(EY + 17 - 5.5), s(cx + 5.5), s(EY + 17 + 5.5)), fill=hexc(c))
    d.rounded_rectangle((s(EX + 84), s(EY + 8), s(EX + 170), s(EY + 40)), s(6), fill=hexc("#1e1e2e"))
    d.text((s(EX + 98), s(EY + 14)), "belanja.js", font=F["tab"], fill=hexc("#cdd6f4"))
    for i, line in enumerate(CODE):
        y = EY + 34 + 18 + i * 26
        d.text((s(EX + 44 - 16), s(y + 4)), str(i + 1), font=F["code"], fill=hexc("#585b70"), anchor="ra")
        x = EX + 44
        if i < selected:
            wtot = sum(F["code"].getlength(t) for t, _ in line) / S
            d.rounded_rectangle((s(x - 2), s(y + 1), s(x + wtot + 2), s(y + 25)), s(3), fill=hexc("#2f5fb3"))
        for t, k in line:
            d.text((s(x), s(y + 4)), t, font=F["code"], fill=hexc(COL[k]))
            x += F["code"].getlength(t) / S

def draw_cursor(img, x, y):
    d = ImageDraw.Draw(img)
    pts = [(4, 2), (19, 13), (12.5, 14.2), (9.4, 21)]
    d.polygon([(s(x + px), s(y + py)) for px, py in pts], fill=hexc("#ffffff"), outline=hexc("#111111"), width=s(1.4))

def draw_keys(img, alpha, down):
    if alpha <= 0:
        return
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    x, y = 150, 410 + (1 - alpha) * 10
    for i, k in enumerate(["Ctrl", "Alt", "E"]):
        w = max(60, F["key"].getlength(k) / S + 32)
        off = 4 if down else 0
        d.rounded_rectangle((s(x), s(y + 5), s(x + w), s(y + 47)), s(8), fill=hexc("#94a3b8"))
        d.rounded_rectangle((s(x), s(y + off), s(x + w), s(y + 42 + off)), s(8), fill=hexc("#ffffff"))
        d.text((s(x + w / 2), s(y + 21 + off)), k, font=F["key"], fill=hexc("#1e293b"), anchor="mm")
        x += w
        if i < 2:
            d.text((s(x + 14), s(y + 21)), "+", font=F["plus"], fill=hexc("#ffffff"), anchor="mm")
            x += 28
    if alpha < 1:
        a = layer.getchannel("A").point(lambda v: int(v * alpha))
        layer.putalpha(a)
    img.alpha_composite(layer)

# ---------------------------------------------------------------- explanation layout
ANSWER = open(os.path.join(ROOT, "src/preview.ts"), encoding="utf-8").read()
ANSWER = re.search(r"const SAMPLE_ANSWER = `(.*?)`;\n", ANSWER, re.S).group(1)
ANSWER = ANSWER.replace("\\`", "`").replace("\\${", "${")

def inline(text):
    """Split into (text, style) with **bold** and `code`."""
    out = []
    for part in re.split(r"(\*\*.+?\*\*|`[^`]+`)", text):
        if not part:
            continue
        if part.startswith("**"):
            out.append((part[2:-2], "bold"))
        elif part.startswith("`"):
            out.append((part[1:-1], "icode"))
        else:
            out.append((part, "body"))
    return out

def blocks(md):
    lines = md.split("\n")
    out, i = [], 0
    while i < len(lines):
        l = lines[i]
        if l.startswith("```"):
            j = i + 1
            body = []
            while j < len(lines) and not lines[j].startswith("```"):
                body.append(lines[j]); j += 1
            out.append(("pre", body)); i = j + 1; continue
        if l.startswith("### "):
            out.append(("head", l[4:]))
        elif l.startswith("> "):
            out.append(("quote", l[2:]))
        elif l.strip():
            out.append(("p", l))
        i += 1
    return out

TEXT_W = 396 - 32

def wrap(segs, width):
    """Return lines of [(x, text, style)]."""
    words = []
    for t, st in segs:
        for w in re.findall(r"\s*\S+\s*", t) if st != "icode" else [t]:
            words.append((w, st))
    lines, cur, x = [], [], 0
    for w, st in words:
        f = F[st]
        pad = 8 if st == "icode" else 0
        wl = f.getlength(w) / S + pad
        if x + wl - (f.getlength(" ") / S if w.endswith(" ") else 0) > width and cur:
            lines.append(cur); cur, x = [], 0
        cur.append((x, w, st)); x += wl + (2 if st == "icode" else 0)
    if cur:
        lines.append(cur)
    return lines

def layout(md):
    """Turn (partial) Markdown into draw ops with y positions, plus total height."""
    ops, y = [], 0
    bl = blocks(md)
    for n, (kind, val) in enumerate(bl):
        gap = 8
        if kind == "head":
            y += 14 if n else 0
            ops.append(("text", 0, y, val, "head", "#1b4fab")); y += 18
        elif kind == "p":
            for ln in wrap(inline(val), TEXT_W):
                ops.append(("line", 0, y, ln)); y += 20
        elif kind == "quote":
            lns = wrap(inline(val), TEXT_W - 22)
            h = len(lns) * 20 + 10
            ops.append(("quote", 0, y, h))
            for k, ln in enumerate(lns):
                ops.append(("line", 12, y + 5 + k * 20, ln))
            y += h
        elif kind == "pre":
            h = max(1, len(val)) * 18 + 14
            ops.append(("pre", 0, y, h))
            for k, l in enumerate(val):
                ops.append(("code", 10, y + 7 + k * 18, l))
            y += h
        y += gap
    return ops, y

TOK = re.compile(r"(const|let)|(\d+(?:\.\d+)?)|(`[^`]*`?)|(\w+)(?=\()|([^\d`]+?)", re.S)

def draw_code(d, x, y, text):
    for m in re.finditer(r"\b(const|let)\b|\b\d+(?:\.\d+)?\b|`[^`]*`?|\w+(?=\()|.", text):
        t = m.group(0)
        col = "#334155"
        if m.group(1):
            col = "#7e22ce"
        elif re.fullmatch(r"\d+(?:\.\d+)?", t):
            col = "#b45309"
        elif t.startswith("`"):
            col = "#047857"
        elif re.fullmatch(r"\w+", t) and text[m.end():m.end() + 1] == "(":
            col = "#0369a1"
        if x + F["pre"].getlength(t) / S > TEXT_W + 6:
            break
        d.text((s(x), s(y)), t, font=F["pre"], fill=hexc(col))
        x += F["pre"].getlength(t) / S

def draw_line(d, ox, oy, ln):
    for x, w, st in ln:
        X, Y = ox + x, oy
        if st == "icode":
            tw = F["icode"].getlength(w) / S
            d.rounded_rectangle((s(X), s(Y + 1), s(X + tw + 8), s(Y + 18)), s(3), fill=hexc("#f1f5f9"))
            d.text((s(X + 4), s(Y + 3)), w, font=F["icode"], fill=hexc("#1e293b"))
        else:
            d.text((s(X), s(Y + 2)), w, font=F[st], fill=hexc("#0f172a" if st == "bold" else "#1e293b"))

# ---------------------------------------------------------------- PlainCode window
PX, PY, PW, PH = 540, 24, 396, 552
LOGO = Image.open(os.path.join(ROOT, "src-tauri/icons/128x128.png")).convert("RGBA")

def draw_icon_gear(d, cx, cy, col):
    d.ellipse((s(cx - 6), s(cy - 6), s(cx + 6), s(cy + 6)), outline=hexc(col), width=s(1.6))
    d.ellipse((s(cx - 2.3), s(cy - 2.3), s(cx + 2.3), s(cy + 2.3)), outline=hexc(col), width=s(1.6))

def draw_window(md, status, state, done, scroll_to_top=0.0):
    win = Image.new("RGBA", (s(PW), s(PH)), (0, 0, 0, 0))
    d = ImageDraw.Draw(win)
    d.rounded_rectangle((0, 0, s(PW) - 1, s(PH) - 1), s(10), fill=hexc("#ffffff"))
    border = hexc("#e2e8f0")
    # header
    win.alpha_composite(LOGO.resize((s(20), s(20)), Image.LANCZOS), (s(12), s(10)))
    d.text((s(40), s(20)), "PlainCode", font=F["title"], fill=hexc("#1e293b"), anchor="lm")
    tx = PW - 76 - 112
    d.rounded_rectangle((s(tx), s(9), s(tx + 112), s(31)), s(6), fill=hexc("#f1f5f9"))
    d.rounded_rectangle((s(tx + 2), s(11), s(tx + 56), s(29)), s(4), fill=hexc("#ffffff"), outline=hexc("#e2e8f0"))
    d.text((s(tx + 29), s(20)), "Pemula", font=F["smallb"], fill=hexc("#0f172a"), anchor="mm")
    d.text((s(tx + 84), s(20)), "Ringkas", font=F["small"], fill=hexc("#64748b"), anchor="mm")
    draw_icon_gear(d, PW - 56, 20, "#64748b")
    for a, b in (((PW - 26, 14), (PW - 14, 26)), ((PW - 14, 14), (PW - 26, 26))):
        d.line((s(a[0]), s(a[1]), s(b[0]), s(b[1])), fill=hexc("#64748b"), width=s(1.8))
    d.line((0, s(40), s(PW), s(40)), fill=border, width=S)
    # collapsed code row
    d.text((s(14), s(54)), "›", font=F["smallb"], fill=hexc("#64748b"), anchor="lm")
    d.text((s(26), s(54)), "Kode", font=F["smallb"], fill=hexc("#334155"), anchor="lm")
    d.text((s(26 + F["smallb"].getlength("Kode") / S + 5), s(54)), "· JavaScript · 4 baris", font=F["small"], fill=hexc("#64748b"), anchor="lm")
    d.line((0, s(68), s(PW), s(68)), fill=border, width=S)
    # output
    top, bottom = 68, PH - 36
    view = bottom - top - 24
    ops, total = layout(re.sub(r"`{1,2}$", "", md) if not done else md)
    off = max(0, total - view) if not done else max(0, total - view)
    off = off * (1 - scroll_to_top)
    out = Image.new("RGBA", (s(PW), s(bottom - top)), hexc("#ffffff"))
    od = ImageDraw.Draw(out)
    ox, oy = 16, 12 - off
    for op in ops:
        kind, x, y = op[0], op[1] + ox, op[2] + oy
        if y > bottom - top + 30 or y + 80 < 0:
            continue
        if kind == "text":
            od.text((s(x), s(y)), op[3], font=F[op[4]], fill=hexc(op[5]))
        elif kind == "line":
            draw_line(od, x, y, op[3])
        elif kind == "quote":
            od.rectangle((s(x), s(y), s(x + TEXT_W), s(y + op[3])), fill=hexc("#ecfdf5"))
            od.rectangle((s(x), s(y), s(x + 2), s(y + op[3])), fill=hexc("#34d399"))
        elif kind == "pre":
            od.rounded_rectangle((s(x), s(y), s(x + TEXT_W), s(y + op[3])), s(6), fill=hexc("#f8fafc"), outline=hexc("#e2e8f0"), width=S)
        elif kind == "code":
            draw_code(od, x, y, op[3])
    if not done and md:
        # caret after the last op
        last = [o for o in ops if o[0] in ("line", "code", "text")]
        if last:
            o = last[-1]
            if o[0] == "line":
                lx, lw, lst = o[3][-1]
                cx = ox + o[1] + lx + F[lst].getlength(lw.rstrip()) / S + 3
            else:
                txt = o[3]
                f = F["pre"] if o[0] == "code" else F[o[4]]
                cx = ox + o[1] + f.getlength(txt) / S + 3
            cy = o[2] + oy + 4
            od.rounded_rectangle((s(cx), s(cy), s(cx + 6), s(cy + 13)), s(1.5), fill=hexc("#2f7df6"))
    win.paste(out, (0, s(top)))
    # footer
    d.line((0, s(bottom), s(PW), s(bottom)), fill=border, width=S)
    dot = {"idle": "#cbd5e1", "busy": "#2f7df6", "ok": "#10b981"}[state]
    d.ellipse((s(14), s(bottom + 14), s(22), s(bottom + 22)), fill=hexc(dot))
    d.text((s(30), s(bottom + 18)), status, font=F["small"], fill=hexc("#64748b"), anchor="lm")
    if done:
        x = PW - 12
        for label in ("Ulangi", "Salin"):
            x -= F["small"].getlength(label) / S
            d.text((s(x), s(bottom + 18)), label, font=F["small"], fill=hexc("#64748b"), anchor="lm")
            x -= 30
    # round the bottom corners after pasting the output
    mask = Image.new("L", win.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, s(PW) - 1, s(PH) - 1), s(10), fill=255)
    win.putalpha(mask)
    return win

# ---------------------------------------------------------------- timeline
frames = []

def frame(sel=0, cursor=(300, 520), hint="1. Blok kodenya di aplikasi apa saja", keys=0.0, down=False,
          win=None, win_alpha=0.0, repeat=1):
    img = bg.copy()
    d = ImageDraw.Draw(img)
    d.text((s(28), s(30)), hint, font=F["hint"], fill=hexc("#ffffff"))
    draw_editor(img, sel)
    draw_keys(img, keys, down)
    if win is not None and win_alpha > 0:
        shadow(img, (PX, PY, PX + PW, PY + PH), 10, blur=22, alpha=int(110 * win_alpha), dy=18)
        layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
        sc = 0.96 + 0.04 * win_alpha
        w = win.resize((int(win.width * sc), int(win.height * sc)), Image.LANCZOS) if sc < 1 else win
        layer.alpha_composite(w, (s(PX) + (win.width - w.width) // 2, s(PY + (1 - win_alpha) * 8) + (win.height - w.height) // 2))
        if win_alpha < 1:
            layer.putalpha(layer.getchannel("A").point(lambda v: int(v * win_alpha)))
        img.alpha_composite(layer)
    if cursor:
        draw_cursor(img, *cursor)
    out = img.resize((W, H), Image.LANCZOS).convert("RGB")
    for _ in range(repeat):
        frames.append(out)

def lerp(a, b, t):
    return (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)

FPS = 10
frame(repeat=5)
for k in range(1, 6):
    frame(cursor=lerp((300, 520), (78, 128), k / 5))
frame(cursor=(78, 128), repeat=2)
c = (78, 128)
for i in range(4):
    target = (380 if i == 3 else 470, 128 + i * 26)
    for k in range(1, 4):
        frame(sel=i + (1 if k == 3 else 0), cursor=lerp(c, target, k / 3))
    c = target
frame(sel=4, cursor=c, repeat=4)
h2 = "2. Tekan hotkey PlainCode"
for k in range(1, 4):
    frame(sel=4, cursor=c, hint=h2, keys=k / 3)
frame(sel=4, cursor=c, hint=h2, keys=1, repeat=3)
frame(sel=4, cursor=c, hint=h2, keys=1, down=True, repeat=3)
h3 = "3. Langsung dijelaskan baris per baris"
status_busy = "Menjelaskan · Claude · claude-opus-5-5"
w0 = draw_window("", "Menyiapkan…", "busy", False)
for k in range(1, 4):
    frame(sel=4, cursor=lerp(c, (700, 640), k / 3), hint=h3, keys=1, win=w0, win_alpha=k / 3)
STEP = 34
n = 0
while n < len(ANSWER):
    n = min(len(ANSWER), n + STEP)
    frame(sel=4, cursor=None, hint=h3, keys=1, win=draw_window(ANSWER[:n], status_busy, "busy", False), win_alpha=1)
done_w = lambda t: draw_window(ANSWER, "Selesai · claude-opus-5-5", "ok", True, t)
frame(sel=4, cursor=None, hint=h3, keys=1, win=done_w(0), win_alpha=1, repeat=10)
for k in range(1, 9):
    t = k / 8
    frame(sel=4, cursor=None, hint=h3, keys=1, win=done_w(t * t * (3 - 2 * t)), win_alpha=1)
frame(sel=4, cursor=None, hint=h3, keys=1, win=done_w(1), win_alpha=1, repeat=28)

for i, f in enumerate(frames):
    f.save(f"{FR}/{i:04d}.png")
print(len(frames), "frames")
filters = "scale=760:-1:flags=lanczos"
pal = f"{FR}/palette.png"
subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-framerate", str(FPS), "-i", f"{FR}/%04d.png",
                "-vf", f"{filters},palettegen=max_colors=96:stats_mode=diff", pal], check=True)
subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-framerate", str(FPS), "-i", f"{FR}/%04d.png", "-i", pal,
                "-lavfi", f"{filters}[x];[x][1:v]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle",
                "-loop", "0", OUT], check=True)
print(OUT, os.path.getsize(OUT) // 1024, "KB")

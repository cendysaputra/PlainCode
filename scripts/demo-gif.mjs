// Records docs/demo.gif: code selected in an editor, the hotkey pressed, and
// the PlainCode window explaining it. The PlainCode part is the real web UI
// (`npm run build`) in its browser preview mode, which streams a fixed sample
// answer instead of calling a model. The editor and the desktop are a mock.
//
//   npm run build && node scripts/demo-gif.mjs [out.gif]
//
// Needs Playwright's Chromium (`npx playwright install chromium`) and ffmpeg.

import { spawn, spawnSync } from "node:child_process";
import { mkdtempSync, readdirSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { chromium } from "playwright";

const OUT = resolve(process.argv[2] ?? "docs/demo.gif");
const PORT = 4173;
const W = 960;
const H = 600;

const CODE = [
  `<span class="k">const</span> harga = [<span class="n">12000</span>, <span class="n">8500</span>, <span class="n">4000</span>];`,
  `<span class="k">const</span> total = harga.<span class="f">reduce</span>((jumlah, h) =&gt; jumlah + h, <span class="n">0</span>);`,
  `<span class="k">const</span> diskon = total &gt; <span class="n">20000</span> ? total * <span class="n">0.1</span> : <span class="n">0</span>;`,
  `console.<span class="f">log</span>(<span class="s">\`Bayar: \${</span>total - diskon<span class="s">}\`</span>);`,
];

const STAGE = `<!doctype html>
<html><head><meta charset="utf-8"><style>
  * { box-sizing: border-box; }
  body { margin: 0; width: ${W}px; height: ${H}px; overflow: hidden;
    font-family: "Segoe UI", "Inter", "Noto Sans", "DejaVu Sans", sans-serif;
    background: linear-gradient(135deg, #1e3a8a 0%, #2563eb 45%, #38bdf8 100%); }
  .editor { position: absolute; left: 28px; top: 70px; width: 560px; height: 300px;
    background: #1e1e2e; border-radius: 10px; box-shadow: 0 20px 50px rgba(0,0,0,.35); overflow: hidden; }
  .bar { height: 34px; background: #181825; display: flex; align-items: center; gap: 8px; padding: 0 12px;
    color: #a6adc8; font-size: 12px; }
  .dot { width: 11px; height: 11px; border-radius: 50%; }
  .tab { margin-left: 14px; background: #1e1e2e; color: #cdd6f4; padding: 8px 14px; border-radius: 6px 6px 0 0; align-self: flex-end; }
  pre { margin: 0; padding: 18px 0; font: 14px/26px "Cascadia Code", "DejaVu Sans Mono", monospace; color: #cdd6f4; }
  .line { display: flex; padding-right: 16px; }
  .ln { width: 44px; text-align: right; padding-right: 16px; color: #585b70; flex: none; }
  .txt { white-space: pre; border-radius: 3px; transition: background .12s; }
  .sel .txt { background: #2f5fb3; }
  .k { color: #cba6f7; } .n { color: #fab387; } .s { color: #a6e3a1; } .f { color: #89b4fa; }
  .hint { position: absolute; left: 28px; top: 28px; color: #fff; font-size: 16px; font-weight: 600;
    text-shadow: 0 1px 3px rgba(0,0,0,.3); transition: opacity .3s; }
  .keys { position: absolute; left: 150px; top: 410px; display: flex; gap: 10px; align-items: center;
    opacity: 0; transform: translateY(10px); transition: all .25s; color: #fff; font-size: 22px; font-weight: 600; }
  .keys.on { opacity: 1; transform: none; }
  .key { background: #fff; color: #1e293b; border-radius: 8px; padding: 10px 16px; min-width: 54px; text-align: center;
    box-shadow: 0 5px 0 #94a3b8, 0 10px 20px rgba(0,0,0,.25); font-size: 20px; transition: all .1s; }
  .keys.down .key { transform: translateY(4px); box-shadow: 0 1px 0 #94a3b8, 0 4px 10px rgba(0,0,0,.25); }
  .win { position: absolute; left: 540px; top: 24px; width: 396px; height: 552px; border-radius: 10px; overflow: hidden;
    box-shadow: 0 25px 60px rgba(0,0,0,.4); opacity: 0; transform: scale(.96) translateY(8px); transition: all .3s; background: #fff; }
  .win.on { opacity: 1; transform: none; }
  .win iframe { width: 100%; height: 100%; border: 0; }
  .cursor { position: absolute; left: 0; top: 0; width: 22px; height: 22px; transition: transform .5s ease-in-out; z-index: 5; }
</style></head><body>
  <div class="hint" id="hint">1. Blok kodenya di aplikasi apa saja</div>
  <div class="editor">
    <div class="bar"><span class="dot" style="background:#f38ba8"></span><span class="dot" style="background:#f9e2af"></span>
      <span class="dot" style="background:#a6e3a1"></span><span class="tab">belanja.js</span></div>
    <pre>${CODE.map((l, i) => `<div class="line" id="l${i}"><span class="ln">${i + 1}</span><span class="txt">${l}</span></div>`).join("")}</pre>
  </div>
  <div class="keys" id="keys"><span class="key">Ctrl</span>+<span class="key">Alt</span>+<span class="key">E</span></div>
  <div class="win" id="win"><iframe id="pc" name="pc" src="http://localhost:${PORT}/?speed=34"></iframe></div>
  <svg class="cursor" id="cursor" viewBox="0 0 24 24"><path d="M4 2l15 11-6.5 1.2L9.4 21z" fill="#fff" stroke="#111" stroke-width="1.5" stroke-linejoin="round"/></svg>
</body></html>`;

function sh(cmd, args) {
  const r = spawnSync(cmd, args, { stdio: "inherit" });
  if (r.status !== 0) throw new Error(`${cmd} failed`);
}

async function waitForServer(url, ms = 15000) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    try {
      if ((await fetch(url)).ok) return;
    } catch {
      // not up yet
    }
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(`no server at ${url}`);
}

const server = spawn("npx", ["vite", "preview", "--port", String(PORT), "--strictPort"], { stdio: "ignore" });
const videoDir = mkdtempSync(join(tmpdir(), "plaincode-demo-"));

try {
  await waitForServer(`http://localhost:${PORT}/`);
  const browser = await chromium.launch();
  const context = await browser.newContext({
    viewport: { width: W, height: H },
    recordVideo: { dir: videoDir, size: { width: W, height: H } },
    colorScheme: "light",
  });
  const page = await context.newPage();
  await page.goto(`http://localhost:${PORT}/__blank`).catch(() => {});
  await page.setContent(STAGE, { waitUntil: "load" });
  const frame = page.frame("pc");
  if (!frame) throw new Error("PlainCode frame missing");
  await frame.waitForFunction(() => "plaincodeCapture" in window);

  const wait = (ms) => page.waitForTimeout(ms);
  const moveCursor = (x, y) =>
    page.evaluate(([x, y]) => (document.getElementById("cursor").style.transform = `translate(${x}px, ${y}px)`), [x, y]);
  const select = (i) => page.evaluate((i) => document.getElementById(`l${i}`).classList.add("sel"), i);
  const text = (id, t) => page.evaluate(([id, t]) => (document.getElementById(id).textContent = t), [id, t]);

  await moveCursor(300, 520);
  await wait(500);
  await moveCursor(78, 128);
  await wait(700);
  for (let i = 0; i < CODE.length; i++) {
    await moveCursor(i === CODE.length - 1 ? 380 : 470, 128 + i * 26);
    await select(i);
    await wait(260);
  }
  await wait(400);
  await text("hint", "2. Tekan hotkey PlainCode");
  await page.evaluate(() => document.getElementById("keys").classList.add("on"));
  await wait(450);
  await page.evaluate(() => document.getElementById("keys").classList.add("down"));
  await wait(250);
  await page.evaluate(() => document.getElementById("keys").classList.remove("down"));
  await text("hint", "3. Langsung dijelaskan baris per baris");
  await page.evaluate(() => document.getElementById("win").classList.add("on"));
  await frame.evaluate(() => window.plaincodeCapture());
  await moveCursor(700, 640);
  await frame.waitForFunction(() => document.getElementById("copy")?.classList.contains("hidden") === false, null, {
    timeout: 30000,
  });
  await wait(900);
  await frame.evaluate(() => document.getElementById("output").scrollTo({ top: 0, behavior: "smooth" }));
  await wait(2600);

  await context.close();
  await browser.close();

  const video = readdirSync(videoDir).find((f) => f.endsWith(".webm"));
  if (!video) throw new Error("no video recorded");
  const input = join(videoDir, video);
  const filters = "fps=10,scale=760:-1:flags=lanczos";
  const palette = join(videoDir, "palette.png");
  sh("ffmpeg", ["-y", "-loglevel", "error", "-ss", "0.4", "-i", input, "-vf", `${filters},palettegen=max_colors=128:stats_mode=diff`, palette]);
  sh("ffmpeg", [
    "-y", "-loglevel", "error", "-ss", "0.4", "-i", input, "-i", palette,
    "-lavfi", `${filters}[x];[x][1:v]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle`,
    "-loop", "0", OUT,
  ]);
  console.log(`${OUT}: ${(statSync(OUT).size / 1024).toFixed(0)} KB`);
} catch (err) {
  // Shows up as an annotation on the CI run.
  if (process.env.GITHUB_ACTIONS) console.log(`::error title=demo-gif::${String(err?.message ?? err).split("\n")[0]}`);
  throw err;
} finally {
  server.kill();
  rmSync(videoDir, { recursive: true, force: true });
}

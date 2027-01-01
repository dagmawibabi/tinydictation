// Renders slides.html to PNGs, 2160 x 2700. Usage: node marketing/carousel/render.mjs  (CHROME=path to use another browser)
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = fileURLToPath(new URL(".", import.meta.url)), root = join(here, "../..");
const names = ["intro", "hold-space", "any-app", "languages", "any-key", "offline", "themes", "links"];
const chrome = process.env.CHROME ?? "C:/Program Files/Google/Chrome/Application/chrome.exe";
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".json": "application/json", ".woff2": "font/woff2" };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// /app/ is ui/ itself, with mock.js loaded ahead of its script
const server = createServer((req, res) => {
  const path = new URL(req.url, "http://x").pathname;
  try {
    let body = readFileSync(join(root, path.replace(/^\/app\//, "/ui/")));
    if (path === "/app/index.html") body = String(body).replace('<script src="app.js">', '<script src="/marketing/carousel/mock.js"></script>$&');
    res.writeHead(200, { "content-type": types[extname(path)] ?? "application/octet-stream" }).end(body);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));

const profile = mkdtempSync(join(tmpdir(), "carousel-"));
const browser = spawn(chrome, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--hide-scrollbars", "about:blank"]);
const port = await new Promise((r) => browser.stderr.on("data", (d) => { const m = /127\.0\.0\.1:(\d+)/.exec(d); if (m) r(m[1]); }));
const page = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page");
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
const pending = new Map();
let id = 0;
ws.onmessage = ({ data }) => {
  const m = JSON.parse(data);
  if (m.error) console.error(m.error);
  pending.get(m.id)?.(m.result);
};
const cdp = (method, params = {}) => new Promise((r) => { pending.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
const run = async (expression) => (await cdp("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true })).result.value;

await cdp("Emulation.setDeviceMetricsOverride", { width: 1080, height: 1350, deviceScaleFactor: 2, mobile: false });
await cdp("Emulation.setFocusEmulationEnabled", { enabled: true });
for (const [i, name] of names.entries()) {
  await cdp("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/marketing/carousel/slides.html?n=${i + 1}` });
  const ready = `document.readyState === "complete" && document.fonts.status === "loaded" && [...document.querySelectorAll(".on iframe")].every((f) => f.contentDocument.documentElement.dataset.ready)`;
  for (let k = 0; !(await run(ready)); k++) { if (k > 50) throw new Error(`${name}: not ready`); await sleep(100); }
  const at = await run(`(() => { const w = document.querySelector(".on [data-open]"); if (!w) return null;
    const f = w.querySelector("iframe"), b = f.getBoundingClientRect(), s = b.width / 400, r = f.contentDocument.getElementById("language").getBoundingClientRect();
    return { x: b.x + (r.x + r.width / 2) * s, y: b.y + (r.y + r.height / 2) * s }; })()`);
  if (at) for (const type of ["mousePressed", "mouseReleased"]) await cdp("Input.dispatchMouseEvent", { type, ...at, button: "left", clickCount: 1 });
  await sleep(400);
  const { data } = await cdp("Page.captureScreenshot", { format: "png" });
  const file = `${String(i + 1).padStart(2, "0")}-${name}.png`;
  writeFileSync(join(here, file), Buffer.from(data, "base64"));
  console.log(file);
}
await cdp("Browser.close");
server.close();
await sleep(500);
try { rmSync(profile, { recursive: true, force: true }); } catch {}
process.exit();

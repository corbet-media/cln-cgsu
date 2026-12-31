// Drives the headless browser through the steps and keeps what a film is drawn from. It runs
// caged, with no network but its own loopback, on which it serves the brief's files.
//
// node web.mjs <job.json>: writes {"steps": […]} to `job.out`.

import { createServer } from "node:http";
import { readFile, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { extname, join, normalize } from "node:path";

const job = JSON.parse(await readFile(process.argv[2], "utf8"));
const puppeteer = createRequire(job.engine + "/engine/package.json")("puppeteer-core");

const TYPES = {
  ".html": "text/html; charset=utf-8", ".css": "text/css", ".js": "text/javascript",
  ".json": "application/json", ".svg": "image/svg+xml", ".png": "image/png",
  ".jpg": "image/jpeg", ".woff2": "font/woff2", ".txt": "text/plain; charset=utf-8",
};

const server = createServer(async (request, response) => {
  const path = normalize(decodeURIComponent(new URL(request.url, "http://x").pathname));
  // Nothing hidden: the recorder's own files start with a dot.
  if (path.includes("/.")) return response.writeHead(404).end();
  try {
    const body = await readFile(join(job.home, path));
    response.writeHead(200, { "content-type": TYPES[extname(path)] ?? "application/octet-stream" });
    response.end(body);
  } catch {
    response.writeHead(404).end();
  }
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
const origin = "http://127.0.0.1:" + server.address().port + "/";

const browser = await puppeteer.launch({
  executablePath: job.chrome,
  // The cage is the sandbox; a second one does not start inside it.
  args: [
    "--no-sandbox",
    "--disable-gpu",
    "--disable-dev-shm-usage",
    "--force-color-profile=srgb",
    "--font-render-hinting=none",
  ],
});

const page = await browser.newPage();
await page.setViewport({ width: job.width, height: job.height, deviceScaleFactor: 2 });
await page.emulateTimezone("UTC");
await page.emulateMediaFeatures([{ name: "prefers-reduced-motion", value: "reduce" }]);
await page.evaluateOnNewDocument(() => {
  // A fixed clock that still runs, and no movement between two pictures.
  const Real = Date;
  const start = Real.UTC(2027, 0, 4, 9, 0, 0);
  const now = () => start + Math.floor(performance.now());
  window.Date = class extends Real {
    constructor(...a) { super(...(a.length ? a : [now()])); }
    static now() { return now(); }
  };
  addEventListener("DOMContentLoaded", () => {
    const style = document.createElement("style");
    style.textContent = "*,*::before,*::after{transition:none!important;animation:none!important;caret-color:transparent!important}";
    document.head.appendChild(style);
  });
});

const settle = async () => {
  await page.waitForNetworkIdle({ idleTime: 200, timeout: 10000 }).catch(() => {});
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
};
const shot = (clip) => page.screenshot({ encoding: "base64", type: "png", captureBeyondViewport: false, ...(clip ? { clip } : {}) });

const said = () => page.evaluate(() =>
  [document.body.innerText, ...[...document.querySelectorAll("input,textarea,select")]
    .filter((e) => e.type !== "password").map((e) => e.value)].join("\n"));

const thing = (text) => {
  const m = /^([a-z]+) "([^"\\]+)"$/.exec(text);
  return m ? "::-p-aria([name=\"" + m[2] + "\"][role=\"" + m[1] + "\"])" : null;
};
const find = (selector) => page.waitForSelector(selector, { visible: true, timeout: 5000 }).catch(() => null);

const box = async (element) => {
  const b = await element.boundingBox();
  return b && { x: b.x, y: b.y, w: b.width, h: b.height };
};
const inView = (r) => {
  const x = Math.max(0, r.x), y = Math.max(0, r.y);
  const w = Math.min(job.width, r.x + r.w) - x, h = Math.min(job.height, r.y + r.h) - y;
  return w > 0 && h > 0 ? { x, y, w, h } : null;
};

/* The smallest type of the text inside a box. */
const textSize = (r) => page.evaluate((r) => {
  let least = Infinity;
  for (const e of document.querySelectorAll("body *")) {
    const own = [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim()) ||
      e.matches("input,textarea,select,button");
    if (!own) continue;
    const b = e.getBoundingClientRect();
    if (b.width && b.height && b.left < r.x + r.w && b.right > r.x && b.top < r.y + r.h && b.bottom > r.y) {
      least = Math.min(least, parseFloat(getComputedStyle(e).fontSize));
    }
  }
  return Number.isFinite(least) ? least : 16;
}, r);

/* The box around what differs between two pictures, in CSS pixels. Compared in a page of its
   own, so that nothing of the recorded page is touched. */
const other = await browser.newPage();
const changed = (before, after) => other.evaluate(async (a, b) => {
  const load = async (data) => {
    const img = new Image();
    img.src = "data:image/png;base64," + data;
    await img.decode();
    const canvas = document.createElement("canvas");
    canvas.width = img.width;
    canvas.height = img.height;
    const c = canvas.getContext("2d", { willReadFrequently: true });
    c.drawImage(img, 0, 0);
    return c.getImageData(0, 0, img.width, img.height);
  };
  const [p, q] = [await load(a), await load(b)];
  let x0 = Infinity, y0 = Infinity, x1 = -1, y1 = -1;
  for (let y = 0; y < p.height; y++) {
    for (let x = 0; x < p.width; x++) {
      const i = 4 * (y * p.width + x);
      if (p.data[i] !== q.data[i] || p.data[i + 1] !== q.data[i + 1] || p.data[i + 2] !== q.data[i + 2]) {
        x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x); y1 = Math.max(y1, y);
      }
    }
  }
  return x1 < 0 ? null : { x: x0 / 2, y: y0 / 2, w: (x1 - x0 + 1) / 2, h: (y1 - y0 + 1) / 2 };
}, before, after);

const press = async (key) => {
  const names = { Up: "ArrowUp", Down: "ArrowDown", Left: "ArrowLeft", Right: "ArrowRight" };
  if (key.startsWith("Ctrl+")) {
    await page.keyboard.down("Control");
    await page.keyboard.press(key.slice(5).toLowerCase());
    await page.keyboard.up("Control");
  } else {
    await page.keyboard.press(names[key] ?? key);
  }
};

const has = (text, timeout) =>
  page.waitForFunction((t) => document.body.innerText.includes(t), { timeout }, text)
    .then(() => true, () => false);

await page.goto(origin + job.address, { waitUntil: "load" });
await settle();

const steps = [];
let lost = false;
for (const step of job.steps) {
  const record = { id: step.id, before: "", after: "", page: "", waited: 0 };
  steps.push(record);
  // After a step that found nothing, the rest has no ground to stand on.
  if (lost) continue;
  if (step.do === "open") {
    await page.goto(origin + step.address, { waitUntil: "load" });
    await settle();
  }
  let target = null;
  if (step.on) {
    target = await find(thing(step.on));
    if (!target) {
      lost = true;
      record.missing = "no " + step.on;
      record.page = await said();
      record.before = record.after = await shot();
      continue;
    }
    await target.evaluate((e) => e.scrollIntoView({ block: "nearest", inline: "nearest" }));
    record.target = await box(target);
  }
  record.before = await shot();
  const started = Date.now();
  if (step.do === "click") {
    await target.click();
  } else if (step.do === "type") {
    await target.click({ count: 3 });
    for (const c of [...step.text]) {
      await page.keyboard.type(c);
      const clip = inView(record.target);
      if (clip) {
        (record.typed ??= []).push(await shot({ x: clip.x, y: clip.y, width: clip.w, height: clip.h }));
      }
    }
  } else if (step.do === "press") {
    for (const key of step.keys) await press(key);
  }
  const typed = Date.now();
  await settle();
  if (step.do === "wait" && !(await has(step.text, 30000))) {
    record.missing = "waited for " + JSON.stringify(step.text);
    lost = true;
  }
  if (typeof step.expect === "string") await has(step.expect, 15000);
  record.waited = Math.max(0, Date.now() - (step.do === "type" ? typed : started) - 250);
  record.page = await said();
  record.after = await shot();

  let rect = null;
  if (step.look) {
    const element = await find(thing(step.look) ?? "::-p-text(" + step.look + ")");
    rect = element && (await box(element));
    if (!rect) record.missing = "nothing to look at: " + step.look;
  } else {
    rect = await changed(record.before, record.after);
  }
  rect = rect && inView(rect);
  if (rect) record.look = { rect, text: await textSize(rect) };
}

await writeFile(job.out, JSON.stringify({ steps }));
await browser.close();
server.close();

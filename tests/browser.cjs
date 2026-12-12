// Exercise the finished bundle, including the real service worker, on loopback.
const { test, before, after, beforeEach, afterEach } = require("node:test");
const assert = require("node:assert/strict");
const { chromium } = require("playwright-core");
const http = require("node:http");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(process.argv[2] || "dist/public");
const types = { ".wasm": "application/wasm", ".js": "application/javascript",
  ".css": "text/css", ".html": "text/html", ".json": "application/json", ".png": "image/png" };
const puzzle = "530070000600195000098000060800060003400803001700020006060000280000419005000080079";
const fresh = `2;M;0;0;${puzzle};;`;
const key = "sudoku.game";
let browser, context, url, errors;
const server = http.createServer((req, res) => {
  const name = new URL(req.url, "http://localhost").pathname.slice(1) || "index.html";
  const file = path.join(root, name);
  if (!file.startsWith(root + path.sep) || !fs.statSync(file, { throwIfNoEntry: false })?.isFile()) {
    res.writeHead(404).end();
    return;
  }
  res.setHeader("Content-Type", types[path.extname(file)] || "application/octet-stream");
  res.setHeader("Cache-Control", "no-store");
  res.end(fs.readFileSync(file));
});

before(async () => {
  await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
  url = `http://127.0.0.1:${server.address().port}/`;
  browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
});
after(async () => { await browser?.close(); server.close(); });
beforeEach(async () => {
  context = await browser.newContext();
  context.setDefaultTimeout(5000);
  errors = [];
  context.on("weberror", event => errors.push(event.error().message));
});
afterEach(async () => {
  await context.close();
  assert.deepEqual(errors, []);
});

async function open(save) {
  const page = await context.newPage();
  if (save !== undefined) {
    await page.goto(url + "manifest.json");
    await page.evaluate(([k, v]) => localStorage.setItem(k, v), [key, save]);
  }
  await page.goto(url);
  await page.waitForSelector(".board > div");
  return page;
}
const stored = page => page.evaluate(k => localStorage.getItem(k), key);
const cell = (page, id) => page.locator(`[id="${id}"]`);

test("a stale tab cannot overwrite another tab on navigation", async () => {
  const a = await open(fresh);
  const b = await open();
  await cell(a, 2).click();
  await a.keyboard.press("4");
  await b.waitForSelector(".save-warning");
  await b.goto(url + "manifest.json");
  assert.match(await stored(a), /;2;2\.4$/);
  const c = await open();
  assert.equal(await cell(c, 2).textContent(), "4");
});

test("unknown and damaged saves survive play until explicit replacement", async () => {
  for (const raw of ["99;future", "2;truncated"]) {
    const page = await open(raw);
    await page.waitForSelector(".save-warning");
    await page.keyboard.press("h");
    await page.waitForSelector(".selected");
    await page.keyboard.press("n");
    await page.waitForSelector(".dialog .keep:focus");
    assert.equal(await stored(page), raw);
    await page.locator(".levels button").first().click();
    await page.waitForFunction(k => localStorage.getItem(k).startsWith("2;E;"), key);
    await page.close();
  }
});

test("blocked writes warn without preventing play", async () => {
  await context.addInitScript(() => {
    Storage.prototype.setItem = () => { throw new DOMException("Full", "QuotaExceededError"); };
  });
  const page = await open();
  await page.waitForSelector(".save-warning");
  await page.keyboard.press("h");
  await page.waitForSelector(".selected");
  assert.equal(await stored(page), null);
});

test("simultaneous moves prompt the losing tab to reload", async () => {
  const a = await open(fresh);
  const b = await open();
  await Promise.all([a, b].map((page, i) => page.evaluate(i => {
    document.getElementById(i ? "3" : "2").click();
    document.querySelectorAll(".number")[i ? 5 : 3].click();
  }, i)));
  await Promise.any([a, b].map(p => p.waitForSelector(".save-warning")));
  assert.match(await stored(a), /;(2;2\.4|3;3\.6)$/);
});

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
const failures = new Map();
let upgrade = false;
const server = http.createServer((req, res) => {
  const name = new URL(req.url, "http://localhost").pathname.slice(1) || "index.html";
  if (failures.has(name)) {
    res.writeHead(failures.get(name)).end("Server unavailable");
    return;
  }
  const file = path.join(root, name);
  if (!file.startsWith(root + path.sep) || !fs.statSync(file, { throwIfNoEntry: false })?.isFile()) {
    res.writeHead(404).end();
    return;
  }
  res.setHeader("Content-Type", types[path.extname(file)] || "application/octet-stream");
  res.setHeader("Cache-Control", "no-store");
  if (upgrade && name === "sw.js") {
    res.end(fs.readFileSync(file, "utf8").replace(/"[0-9a-f]{16}"/, '"next"'));
  } else {
    res.end(fs.readFileSync(file));
  }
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
  upgrade = false;
  failures.clear();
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
  const a = await open(fresh.slice(0, -1) + "2;");
  const b = await open();
  await Promise.all([a, b].map((page, i) => page.evaluate(i => {
    document.querySelectorAll(".number")[i ? 5 : 3].click();
  }, i)));
  await Promise.any([a, b].map(p => p.waitForSelector(".save-warning")));
  assert.match(await stored(a), /;2;2\.[46]$/);
});

test("switching from the keypad to a cell never repeats a digit", async () => {
  const page = await open(fresh);
  assert.equal(await page.locator(".number:disabled").count(), 9);
  assert.ok(await page.locator(".undo").isDisabled());
  await cell(page, 2).click();
  assert.ok(await page.locator(".delete").isDisabled());
  await page.locator(".number").nth(3).click();
  await cell(page, 3).click();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Space");
  assert.equal(await cell(page, 3).textContent(), "");
  assert.equal(await page.locator(".mistakes").textContent(), "Mistakes: 0/3");
  await page.keyboard.press("1");
  await page.waitForSelector(".wrong");
  await page.keyboard.press("Control+z");
  await page.waitForSelector(".wrong", { state: "detached" });
  assert.equal(await page.locator(".mistakes").textContent(), "Mistakes: 1/3");
});

test("Tab selects the first cell, arrows move and dialog focus wraps and returns", async () => {
  const page = await open(fresh);
  await page.keyboard.press("Tab");
  await page.keyboard.press("ArrowRight");
  await page.waitForSelector('[id="1"].selected:focus');
  await page.keyboard.press("h");
  const selected = await page.waitForSelector(".input.selected:focus");
  await page.keyboard.press("n");
  await page.waitForSelector(".keep:focus");
  await page.keyboard.press("Tab");
  await page.waitForSelector(".levels button:first-child:focus");
  await page.keyboard.press("Shift+Tab");
  await page.waitForSelector(".keep:focus");
  await page.keyboard.press("Escape");
  await page.waitForSelector(".input.selected:focus");
  assert.ok(await selected.evaluate(el => el === document.activeElement));
});

test("offline and server errors use this version of the cached app", async () => {
  const page = await context.newPage();
  await page.goto(url + "manifest.json");
  await page.evaluate(async () => {
    await caches.open("other-app");
    await caches.open("sudoku-obsolete");
  });
  await page.goto(url);
  await page.waitForFunction(() => !!navigator.serviceWorker.controller);
  const names = await page.evaluate(() => caches.keys());
  assert.ok(names.includes("other-app"));
  assert.ok(!names.includes("sudoku-obsolete"));
  failures.set("index.html", 503);
  failures.set("style.css", 502);
  failures.set("keys.js", 500);
  for (const offline of [false, true]) {
    await context.setOffline(offline);
    await page.reload();
    await page.waitForSelector(".board");
    assert.equal(await page.locator(".board").evaluate(el => getComputedStyle(el).display), "grid");
    await page.keyboard.press("n");
    await page.waitForSelector(".dialog");
  }
});

test("a failed bootstrap exposes a working retry", async () => {
  const page = await context.newPage();
  await page.clock.install();
  await page.route("**/*.wasm", route => route.abort());
  // The generated loader reports a failed module load in this scenario.
  await page.goto(url);
  await page.clock.fastForward(11000);
  await page.waitForSelector("#startup button:visible");
  assert.ok(errors.every(message => /fetch|WebAssembly|network/i.test(message)));
  errors.length = 0;
  await page.unroute("**/*.wasm");
  await page.locator("#startup button").click();
  await page.waitForSelector(".board");
  assert.equal(await page.locator("#startup").count(), 0);
});

test("an upgrade waits for old clients and replaces its predecessor", async () => {
  const page = await open(fresh);
  await page.waitForFunction(() => !!navigator.serviceWorker.controller);
  upgrade = true;
  await page.evaluate(async () => { await (await navigator.serviceWorker.ready).update(); });
  await page.waitForFunction(async () => !!(await navigator.serviceWorker.ready).waiting);
  await page.close();
  const next = await open();
  await next.waitForFunction(async () => {
    const names = (await caches.keys()).filter(name => name.startsWith("sudoku-"));
    return names.length === 1 && names[0] === "sudoku-next";
  });
  assert.match(await stored(next), /530070000/);
});

test("selection, idle time and rejected input do not write to storage", async () => {
  await context.addInitScript(() => {
    window.saves = 0;
    const set = Storage.prototype.setItem;
    Storage.prototype.setItem = function (k, v) {
      if (k === "sudoku.game") window.saves++;
      return set.call(this, k, v);
    };
  });
  const page = await open(fresh);
  await cell(page, 0).click();
  for (let i = 0; i < 10; i++) await page.keyboard.press("1");
  await page.evaluate(() => { Date.now = () => 1; });
  await page.waitForFunction(() => document.querySelector(".timer").textContent !== "Time 0:00");
  await page.evaluate(() => navigator.locks.request("sudoku.game", () => {}));
  assert.equal(await page.evaluate(() => window.saves), 0);
  await cell(page, 2).click();
  await page.keyboard.press("4");
  await page.waitForFunction(() => window.saves === 1);
  await page.keyboard.press("4");
  await page.evaluate(() => navigator.locks.request("sudoku.game", () => {}));
  assert.equal(await page.evaluate(() => window.saves), 1);
});

test("finished games stop the timer and new games restart it", async () => {
  const page = await open("2;M;0;19;034678912672195348198342567859761423426853791713924856961537284287419635345286179;0;");
  await page.keyboard.press("5");
  await page.waitForSelector(".solved");
  const frozen = await page.locator(".timer").textContent();
  await page.waitForTimeout(1200);
  assert.equal(await page.locator(".timer").textContent(), frozen);
  await page.keyboard.press("n");
  await page.locator(".levels button").first().click();
  await page.waitForFunction(() => document.querySelector(".timer").textContent === "Time 0:01");
});

test("release WASM fits the compressed download budget", () => {
  const assets = path.join(root, "assets");
  const wasm = fs.readdirSync(assets).filter(name => name.endsWith(".wasm"));
  assert.equal(wasm.length, 1, "build into a clean bundle directory");
  const bytes = require("node:zlib").gzipSync(fs.readFileSync(path.join(assets, wasm[0]))).length;
  console.log(`WASM gzip size: ${bytes} bytes`);
  assert.ok(bytes <= 230 * 1024);
});

test("notes survive reload, erase and undo without spending a mistake", async () => {
  const page = await open(fresh);
  await cell(page, 2).click();
  await page.keyboard.press("p");
  await page.waitForSelector('.pencil[aria-pressed="true"]');
  await page.keyboard.press("1");
  await page.keyboard.press("4");
  await page.waitForFunction(k => localStorage.getItem(k).endsWith("2.p1,2.p4"), key);
  await page.reload();
  await page.waitForSelector(".marks");
  assert.match(await cell(page, 2).getAttribute("aria-label"), /notes 1 4/);
  await page.keyboard.press("Delete");
  await page.waitForSelector(".marks", { state: "detached" });
  await page.keyboard.press("Control+z");
  await page.waitForSelector(".marks");
  await page.keyboard.press("4");
  await page.waitForSelector(".marks", { state: "detached" });
  assert.equal(await cell(page, 2).textContent(), "4");
  assert.equal(await page.locator(".mistakes").textContent(), "Mistakes: 0/3");
  await page.keyboard.press("Control+z");
  await page.waitForSelector(".marks");
  assert.match(await cell(page, 2).getAttribute("aria-label"), /notes 1 4/);
});

test("matching and completion indicators follow correct placements and undo", async () => {
  const page = await open("2;M;0;0;004678912672195348198342567859761423426853791713924856961537284287419635345286179;0;");
  const five = page.locator(".number").nth(4);
  assert.ok(!(await five.getAttribute("class")).includes("complete"));
  await page.keyboard.press("5");
  await page.waitForSelector(".number.complete[aria-label^='5']");
  assert.equal(await page.locator(".matching").count(), 8);
  await page.keyboard.press("Control+z");
  await page.waitForSelector(".number.complete[aria-label^='5']", { state: "detached" });
  assert.equal(await page.locator(".matching").count(), 0);
});

test("small screens keep actions visible and allow touch notes", async () => {
  const mobile = await browser.newContext({ isMobile: true, hasTouch: true });
  try {
    const page = await mobile.newPage();
    await page.goto(url);
    await page.waitForSelector(".board");
    for (const [width, height] of [[320,568], [360,640], [375,667], [390,844], [412,732],
      [568,320], [667,375], [844,390], [768,1024], [1280,720]]) {
      await page.setViewportSize({ width, height });
      const { bottom, overflow, smallest } = await page.evaluate(() => ({
        bottom: document.querySelector(".actions").getBoundingClientRect().bottom,
        overflow: document.documentElement.scrollWidth > innerWidth,
        smallest: Math.min(...[...document.querySelectorAll(".actions button,.pad button")]
          .flatMap(b => [b.offsetHeight, b.offsetWidth])),
      }));
      assert.ok(!overflow && bottom <= height && smallest >= 44, JSON.stringify({ width, height, bottom, overflow, smallest }));
    }
    await page.setViewportSize({ width: 320, height: 568 });
    await page.locator(".input").first().tap();
    await page.locator(".pencil").tap();
    await page.locator(".number").first().tap();
    await page.waitForSelector(".marks");
    await page.locator(".new").tap();
    await page.locator(".levels button").first().tap();
    await page.waitForSelector('.pencil[aria-pressed="false"]');
    assert.equal(await page.locator(".marks").count(), 0);
  } finally { await mobile.close(); }
});

test("automated accessibility checks in light, dark and dialog states", async () => {
  const page = await open(fresh);
  await page.addScriptTag({ path: require.resolve("axe-core/axe.min.js") });
  for (const state of ["light", "dark", "dialog"]) {
    if (state === "dark") {
      await page.emulateMedia({ colorScheme: "dark" });
      await cell(page, 2).click();
      await page.keyboard.press("1");
      await page.waitForSelector(".wrong");
    }
    if (state === "dialog") {
      await page.keyboard.press("n");
      await page.waitForSelector(".dialog");
    }
    const violations = await page.evaluate(async () =>
      (await axe.run()).violations.map(v => [v.id, v.nodes[0].target, v.nodes[0].failureSummary]));
    assert.deepEqual(violations, [], state + " accessibility");
  }
});

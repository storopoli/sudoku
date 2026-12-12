"use strict";

// Offline support for the Sudoku PWA.
//
// `dx bundle` content-hashes everything under /assets/, so a deploy is fully
// described by index.html, that set of files and the few unhashed files
// copied from public/. scripts/finish-bundle.sh
// fills in the two tokens below after each build: the version changes with
// every deploy (so the browser sees a new worker and old caches get dropped)
// and the list names every file of the bundle. dx minifies this file, so the
// tokens are string literals. Unprocessed (e.g. `dx serve`) only "/" is cached.
const VERSION = "__SW_VERSION__";
const BUILD_FILES = ["__SW_PRECACHE__"];
const PRECACHE = BUILD_FILES[0] === "__SW_PRECACHE__" ? ["/"] : BUILD_FILES;

const CACHE = `sudoku-${VERSION}`;

self.addEventListener("install", (event) => {
  event.waitUntil(caches.open(CACHE).then((cache) => cache.addAll(PRECACHE)));
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((k) => k.startsWith("sudoku-") && k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim()),
  );
});

// Keep public files and navigation fresh. A server error still resolves
// fetch(), so check the status before deciding whether to use the cache.
async function networkFirst(request, fallback) {
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 4000);
  try {
    const response = await fetch(request, { signal: controller.signal });
    if (response.status < 500 && response.status !== 408) return response;
    return (await caches.match(fallback, { cacheName: CACHE })) || response;
  } catch (error) {
    const cached = await caches.match(fallback, { cacheName: CACHE });
    if (cached) return cached;
    throw error;
  } finally {
    clearTimeout(timeout);
  }
}

self.addEventListener("fetch", (event) => {
  const { request } = event;
  const url = new URL(request.url);
  if (request.method !== "GET" || url.origin !== self.location.origin) return;

  if (request.mode === "navigate") {
    event.respondWith(networkFirst(request, "/"));
  } else if (url.pathname.startsWith("/assets/")) {
    // Hashed assets are immutable.
    event.respondWith(caches.match(request, { cacheName: CACHE }).then(hit => hit || fetch(request)));
  } else if (PRECACHE.includes(url.pathname)) {
    event.respondWith(networkFirst(request, url.pathname));
  }
});

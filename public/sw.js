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
      .then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim()),
  );
});

self.addEventListener("fetch", (event) => {
  const { request } = event;
  if (request.method !== "GET" || new URL(request.url).origin !== self.location.origin) {
    return;
  }

  if (request.mode === "navigate") {
    // Network first so an online visit always gets the current index.html
    // (and therefore the current hashed assets); cached copy when offline.
    event.respondWith(fetch(request).catch(() => caches.match("/")));
    return;
  }

  if (!new URL(request.url).pathname.startsWith("/assets/")) {
    // Files from public/ (style.css, the manifest, icons) keep their names
    // across deploys: network first, so a new index.html never meets a
    // stale stylesheet from the previous deploy's cache.
    event.respondWith(fetch(request).catch(() => caches.match(request)));
    return;
  }

  // Hashed assets never change under the same name: cache first.
  event.respondWith(caches.match(request).then((hit) => hit || fetch(request)));
});

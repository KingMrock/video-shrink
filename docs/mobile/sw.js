// Scope the cache to this installation, including the GitHub Pages repo prefix.
const prefix = 'video-shrink:' + self.registration.scope + ':';
const cacheName = prefix + '2';
const shell = ['./', 'index.html', 'style.css', 'app.js', 'engine.js', 'mp4.js',
  'manifest.webmanifest', 'icon.svg', 'icon-192.png', 'icon-512.png', 'maskable.png', 'lake.svg'];
const urls = new Set(shell.map(name => new URL(name, self.registration.scope).href));

self.addEventListener('install', event => {
  event.waitUntil(caches.open(cacheName).then(cache =>
    cache.addAll([...urls].map(url => new Request(url, { cache: 'reload' })))));
});
self.addEventListener('activate', event => {
  event.waitUntil((async () => {
    for (const key of await caches.keys()) {
      if (key.startsWith(prefix) && key !== cacheName) await caches.delete(key);
    }
    await self.clients.claim();
  })());
});
self.addEventListener('fetch', event => {
  const request = event.request;
  if (request.method !== 'GET') return;
  const url = new URL(request.url);
  url.search = '';
  if (!urls.has(url.href)) return;
  event.respondWith(caches.open(cacheName).then(async cache =>
    (await cache.match(url.href)) || fetch(request)));
});

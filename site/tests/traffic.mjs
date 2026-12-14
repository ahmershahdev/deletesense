import assert from 'node:assert/strict';
import { performance } from 'node:perf_hooks';

const origin = new URL(process.env.DELETESENSE_TEST_URL);
assert.ok(['worker-stress', '127.0.0.1'].includes(origin.hostname), 'Load tests require an isolated Worker');

const request = (path, options = {}) => fetch(new URL(path, origin), {
  ...options, signal: AbortSignal.timeout(10000),
});

const home = await request('/');
const html = await home.text();
assert.equal(home.status, 200);
assert.match(html, /rel="canonical" href="https:\/\/deletesense\.ahmershah\.dev\/"/);
assert.match(html, /application\/ld\+json/);
const stylesheet = html.match(/href="(\/assets\/site\.[a-f0-9]{20}\.css)"/)[1];
for (const path of ['/guide/', '/robots.txt', '/sitemap.xml', '/llms.txt', '/llms-full.txt', stylesheet]) {
  const response = await request(path);
  assert.equal(response.status, 200, path);
  await response.arrayBuffer();
}
const redirect = await request('/guide', { redirect: 'manual' });
assert.equal(redirect.status, 308);
assert.equal(redirect.headers.get('location'), '/guide/');
assert.equal((await request('/')).headers.get('cache-control'), 'no-store');
assert.equal((await request('/', { method: 'HEAD' })).body, null);
assert.equal((await request('/', { method: 'POST' })).status, 405);
assert.equal((await request('/missing')).status, 404);

const nonces = new Set();
const durations = [];
let shown = 0;
let limited = 0;
for (let batch = 0; batch < 12; batch++) {
  await Promise.all(Array.from({ length: 30 }, async () => {
    const start = performance.now();
    const res = await request(batch % 2 ? '/guide/' : '/');
    const body = await res.text();
    durations.push(performance.now() - start);
    if (res.status === 429) {
      assert.equal(res.headers.get('retry-after'), '60');
      limited += 1;
      return;
    }
    assert.equal(res.status, 200, body);
    const nonce = res.headers.get('content-security-policy').match(/'nonce-([^']+)'/)[1];
    const embedded = [...body.matchAll(/nonce="([^"]+)"/g)].map((match) => match[1]);
    assert.ok(embedded.length && embedded.every((value) => value === nonce));
    assert.ok(!nonces.has(nonce), 'Page responses must never share a CSP nonce');
    nonces.add(nonce);
    shown += 1;
  }));
}
assert.ok(shown >= 100 && limited >= 200, `Expected the 120-request limit, got ${shown} page renders and ${limited} throttles`);
const asset = await request(stylesheet);
assert.equal(asset.status, 200);
assert.match(asset.headers.get('cache-control'), /immutable/);
await asset.arrayBuffer();
const sorted = durations.sort((left, right) => left - right);
const p95 = sorted[Math.ceil(sorted.length * .95) - 1];
assert.ok(p95 < 2000, `Local Worker p95 exceeded the 2 s budget: ${p95.toFixed(1)} ms`);
console.log(`Worker smoke passed. ${durations.length} requests at concurrency 30, ${shown} rendered, ${limited} rate-limited, p95 ${p95.toFixed(1)} ms.`);

import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import worker from '../worker.mjs';
import { origin } from '../routes.mjs';

const mime = { html: 'text/html', css: 'text/css', txt: 'text/plain', xml: 'application/xml' };

function fixture(limit = true) {
  return {
    PAGE_LIMIT: { limit: async () => ({ success: limit }) },
    ASSETS: {
      async fetch(request) {
        const path = new URL(request.url).pathname;
        const etag = '"test-version"';
        if (request.headers.get('If-None-Match') === etag) return new Response(null, { status: 304 });
        const file = await readFile(new URL(`../dist${path}`, import.meta.url));
        const headers = { 'Content-Type': mime[path.split('.').at(-1)] ?? 'application/octet-stream', ETag: etag };
        return new Response(request.method === 'HEAD' ? null : file, { headers });
      },
    },
  };
}

const route = (path, options, env = fixture()) => worker.fetch(new Request(origin + path, options), env);

test('parallel page requests use fresh matching nonces and ignore stale validators', async () => {
  const requests = Array.from({ length: 12 }, () => route('/', { headers: { 'If-None-Match': '"test-version"' } }));
  const nonces = await Promise.all((await Promise.all(requests)).map(async (response) => {
    assert.equal(response.status, 200);
    assert.equal(response.headers.get('Cache-Control'), 'no-store');
    const nonce = response.headers.get('Content-Security-Policy').match(/'nonce-([^']+)'/)[1];
    const html = await response.text();
    assert.deepEqual([...html.matchAll(/nonce="([^"]+)"/g)].map((match) => match[1]), [nonce, nonce]);
    return nonce;
  }));
  assert.equal(new Set(nonces).size, requests.length);
});

test('allows read methods and throttles page renders', async () => {
  const rejected = await route('/', { method: 'POST' });
  assert.equal(rejected.status, 405);
  assert.equal(rejected.headers.get('Allow'), 'GET, HEAD');
  const limited = await route('/', {}, fixture(false));
  assert.equal(limited.status, 429);
  assert.equal(limited.headers.get('Retry-After'), '60');
  assert.equal((await route('/', { method: 'HEAD' })).body, null);
  assert.equal((await route('/missing')).status, 404);
  assert.equal((await route('/guide')).headers.get('Location'), '/guide/');
});

test('serves fingerprinted assets and revalidates crawl metadata', async () => {
  const page = await (await route('/')).text();
  const path = page.match(/href="(\/assets\/site\.[a-f0-9]{20}\.css)"/)[1];
  assert.match((await route(path)).headers.get('Cache-Control'), /immutable/);
  const robots = await route('/robots.txt');
  assert.equal(robots.headers.get('Cache-Control'), 'public, no-cache');
  assert.match(await robots.text(), /Sitemap: https:\/\/deletesense\.ahmershah\.dev\/sitemap\.xml/);
  const unchanged = await route('/robots.txt', { headers: { 'If-None-Match': robots.headers.get('ETag') } });
  assert.equal(unchanged.status, 304);
  const sitemap = await (await route('/sitemap.xml')).text();
  assert.match(sitemap, /<loc>https:\/\/deletesense\.ahmershah\.dev\/guide\/<\/loc>/);
  const guide = await (await route('/guide/')).text();
  assert.match(guide, /BreadcrumbList/);
  for (const name of ['llms.txt', 'llms-full.txt']) assert.equal((await route(`/${name}`)).status, 200);
});

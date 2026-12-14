import { origin, pages } from './routes.mjs';

const crawlerPaths = new Set(['/robots.txt', '/sitemap.xml', '/llms.txt', '/llms-full.txt']);
const asset = /^\/assets\/[\w-]+\.[a-f0-9]{20}\.(css|js|svg|png|woff2)$/;
const aliases = new Map([['/index.html', '/'], ['/guide', '/guide/'], ['/guide/index.html', '/guide/']]);

function headersFor(url, nonce) {
  const scripts = nonce ? `'nonce-${nonce}' 'strict-dynamic'` : "'none'";
  const headers = new Headers({
    'Content-Security-Policy': `default-src 'none'; script-src ${scripts}; style-src 'self'; img-src 'self'; font-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`,
    'Strict-Transport-Security': 'max-age=31536000',
    'X-Content-Type-Options': 'nosniff',
    'Referrer-Policy': 'strict-origin-when-cross-origin',
    'Permissions-Policy': 'camera=(), microphone=(), geolocation=(), payment=()',
    'Cross-Origin-Opener-Policy': 'same-origin',
    'Cache-Control': 'no-store',
  });
  if (url.origin !== origin) headers.set('X-Robots-Tag', 'noindex');
  return headers;
}

function message(request, status, body, extras = {}) {
  const headers = headersFor(new URL(request.url));
  headers.set('Content-Type', 'text/plain; charset=utf-8');
  for (const [name, value] of Object.entries(extras)) headers.set(name, value);
  return new Response(request.method === 'HEAD' ? null : body, { status, headers });
}

async function page(request, env, url, filename) {
  const key = request.headers.get('CF-Connecting-IP') ?? 'local';
  const { success } = await env.PAGE_LIMIT.limit({ key });
  if (!success) return message(request, 429, 'Too many requests. Try again in a minute.', { 'Retry-After': '60' });

  const bytes = crypto.getRandomValues(new Uint8Array(18));
  const nonce = btoa(String.fromCharCode(...bytes));
  const response = await env.ASSETS.fetch(new Request(new URL(filename, origin), { method: request.method }));
  if (!response.ok) return message(request, 503, 'Page temporarily unavailable.');

  const headers = headersFor(url, nonce);
  headers.set('Content-Type', 'text/html; charset=utf-8');
  const html = request.method === 'HEAD' ? null : (await response.text()).replaceAll('__CSP_NONCE__', nonce);
  return new Response(html, { headers });
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (request.method !== 'GET' && request.method !== 'HEAD') {
      return message(request, 405, 'Method not allowed.', { Allow: 'GET, HEAD' });
    }

    const canonical = aliases.get(url.pathname);
    if (canonical) return message(request, 308, '', { Location: canonical });

    const filename = pages.get(url.pathname);
    try {
      if (filename) return await page(request, env, url, filename);

      const immutable = asset.test(url.pathname);
      if (!immutable && !crawlerPaths.has(url.pathname)) return message(request, 404, 'Page not found.');
      const match = request.headers.get('If-None-Match');
      const headersIn = match === null ? undefined : { 'If-None-Match': match };
      const response = await env.ASSETS.fetch(new Request(new URL(url.pathname, origin), {
        method: request.method, headers: headersIn,
      }));
      if (response.status !== 200 && response.status !== 304) return message(request, 404, 'File not found.');

      const headers = headersFor(url);
      for (const name of ['Content-Type', 'ETag', 'Content-Encoding', 'Vary']) {
        if (response.headers.has(name)) headers.set(name, response.headers.get(name));
      }
      headers.set('Cache-Control', immutable ? 'public, max-age=31536000, immutable' : 'public, no-cache');
      return new Response(response.body, { status: response.status, headers });
    } catch {
      return message(request, 503, 'Site temporarily unavailable.');
    }
  },
};

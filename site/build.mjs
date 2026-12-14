import { createHash } from 'node:crypto';
import { mkdir, readdir, readFile, writeFile } from 'node:fs/promises';
import { extname } from 'node:path';
import { origin, pages } from './routes.mjs';

const source = new URL('./public/', import.meta.url);
const output = new URL('./dist/', import.meta.url);
const assets = new Map();
await mkdir(new URL('assets/', output), { recursive: true });
await mkdir(new URL('guide/', output), { recursive: true });

for (const name of await readdir(new URL('assets/', source))) {
  const bytes = await readFile(new URL(`assets/${name}`, source));
  const hash = createHash('sha256').update(bytes).digest('hex').slice(0, 20);
  const extension = extname(name);
  const filename = `${name.slice(0, -extension.length)}.${hash}${extension}`;
  assets.set(name, filename);
  await writeFile(new URL(`assets/${filename}`, output), bytes);
}

for (const filepath of pages.values()) {
  const name = filepath.slice(1);
  const html = await readFile(new URL(name, source), 'utf8');
  const page = html.replace(/\/assets\/([\w.-]+)/g, (_, asset) => {
    const filename = assets.get(asset);
    if (!filename) throw new Error(`Unknown asset ${asset} in ${name}`);
    return `/assets/${filename}`;
  });
  await writeFile(new URL(name, output), page);
}

for (const name of ['llms.txt', 'llms-full.txt']) {
  await writeFile(new URL(name, output), await readFile(new URL(name, source)));
}

const urls = [...pages.keys()].map((path) => `  <url><loc>${origin}${path}</loc></url>`).join('\n');
await writeFile(new URL('sitemap.xml', output),
  `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls}\n</urlset>\n`);
await writeFile(new URL('robots.txt', output), `User-agent: *\nAllow: /\nSitemap: ${origin}/sitemap.xml\n`);

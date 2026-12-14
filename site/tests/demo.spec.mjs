import { readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { expect, test } from '@playwright/test';

const pages = new Map([
  ['/', ['index.html', 'text/html']],
  ['/assets/site.css', ['assets/site.css', 'text/css']],
  ['/assets/demo.js', ['assets/demo.js', 'application/javascript']],
  ['/assets/mark.svg', ['assets/mark.svg', 'image/svg+xml']],
]);

let server;
let origin;

test.beforeAll(async () => {
  server = createServer(async (request, response) => {
    const entry = pages.get(request.url);
    if (!entry) return response.writeHead(404).end();
    const [name, type] = entry;
    const body = await readFile(new URL(`../public/${name}`, import.meta.url));
    response.writeHead(200, { 'Content-Type': type }).end(body);
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  origin = `http://127.0.0.1:${server.address().port}`;
});

test.afterAll(async () => {
  await new Promise((resolve) => server.close(resolve));
});

test('switches predictions by keyboard and shows reference paths', async ({ page }) => {
  await page.goto(origin);
  const secret = page.getByRole('radio', { name: 'Secret' });
  await expect(secret).toBeChecked();
  await expect(page.getByText('3 references')).toBeVisible();
  await secret.focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('radio', { name: 'ConfigMap' })).toBeChecked();
  await expect(page.locator('#effect')).toHaveText('Degraded');
  await page.keyboard.press('ArrowRight');
  await expect(page.locator('#effect')).toHaveText('Now');
  await page.getByText('View reference fields').click();
  await expect(page.locator('#fields code')).toHaveText('spec.rules[0].http.paths[0].backend.service.name');
});

test('fits a narrow viewport and keeps the sample readable without scripts', async ({ browser }) => {
  const page = await browser.newPage({ viewport: { width: 320, height: 780 }, javaScriptEnabled: false });
  await page.goto(origin);
  await expect(page.getByRole('heading', { name: 'Impact preview' })).toBeVisible();
  await expect(page.getByText('3 references')).toBeVisible();
  await expect(page.getByRole('radio')).toHaveCount(0);
  expect(await page.locator('body').evaluate((body) => body.scrollWidth)).toBe(320);
  await page.close();
});

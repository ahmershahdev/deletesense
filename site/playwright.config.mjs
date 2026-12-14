import { defineConfig } from '@playwright/test';

const local = 'http://127.0.0.1:8789';
const external = process.env.DELETESENSE_TEST_URL;

export default defineConfig({
  testDir: './tests',
  testMatch: '**/*.spec.mjs',
  use: {
    baseURL: external ?? local,
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  webServer: external ? undefined : {
    command: 'node node_modules/wrangler/bin/wrangler.js dev --local --ip 127.0.0.1 --port 8789',
    url: `${local}/robots.txt`,
    env: { WRANGLER_SEND_METRICS: 'false' },
  },
  projects: [
    { name: 'desktop', use: { viewport: { width: 1440, height: 900 } } },
    { name: 'keyboard', use: { viewport: { width: 1024, height: 768 }, reducedMotion: 'reduce' } },
    { name: 'mobile', use: { viewport: { width: 375, height: 812 }, hasTouch: true, isMobile: true } },
  ],
});

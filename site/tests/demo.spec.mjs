import { expect, test } from '@playwright/test';

const examples = [
  ['Secret', 'checkout-token', 'On restart', 3, 'secretKeyRef.name'],
  ['ConfigMap', 'display-options', 'Degraded', 1, 'configMapRef.name'],
  ['Service', 'checkout', 'Now', 1, 'backend.service.name'],
];

test('inspects all example resources through the Worker', async ({ page }, testInfo) => {
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  const response = await page.goto('/');
  expect(response.headers()['content-security-policy']).toContain("'strict-dynamic'");
  const keyboard = testInfo.project.name === 'keyboard';
  const mobile = testInfo.project.name === 'mobile';
  if (keyboard) await page.getByRole('radio', { name: 'Secret' }).focus();
  for (const [index, [kind, resource, impact, count, suffix]] of examples.entries()) {
    const option = page.locator('#scenarios label').filter({ hasText: kind });
    if (keyboard && index) await page.keyboard.press('ArrowRight');
    if (mobile) await option.tap();
    if (!mobile && !keyboard) await option.click();
    await expect(page.getByRole('radio', { name: kind })).toBeChecked();
    await expect(page.locator('#target-name')).toHaveText(resource);
    await expect(page.locator('#effect')).toHaveText(impact);
    await expect(page.locator('#nodes li')).toHaveCount(count);
    const fields = page.getByText('View reference fields');
    if (keyboard) {
      await page.keyboard.press('Tab');
      await expect(fields).toBeFocused();
      await page.keyboard.press('Enter');
    } else if (mobile) {
      await fields.tap();
    } else {
      await fields.click();
    }
    await expect(page.locator('#fields code')).toHaveCount(count);
    await expect(page.locator('#fields code').first()).toContainText(suffix);
    await expect(page.locator('#fields code').first()).toBeVisible();
    if (keyboard) {
      await page.keyboard.press('Enter');
      await page.keyboard.press('Shift+Tab');
    } else {
      await fields.click();
    }
  }
  expect(errors).toEqual([]);
});

test('keeps headings out of text selection and leaves reference fields copyable', async ({ page }) => {
  await page.goto('/');
  for (const heading of await page.getByRole('heading', { level: 1 }).or(page.getByRole('heading', { level: 2 })).all()) {
    await expect(heading).toHaveCSS('user-select', 'none');
  }
  await page.getByText('View reference fields').click();
  await expect(page.locator('#fields code').first()).toHaveCSS('user-select', 'text');
});

test('goes from the preview to real installation commands and back', async ({ page }, testInfo) => {
  await page.goto('/');
  if (process.env.DELETESENSE_TEST_URL) {
    await page.screenshot({ path: testInfo.outputPath('impact-preview.png'), fullPage: true, animations: 'disabled' });
  }
  await expect(page.getByRole('link', { name: 'Explore a sample cluster' })).toHaveCount(0);
  await page.getByRole('link', { name: 'Install the kubectl plugin' }).click();
  await expect(page).toHaveURL(/\/guide\/#install$/);
  await expect(page.getByRole('navigation', { name: 'Breadcrumb' })).toBeVisible();
  await expect(page.locator('pre')).toContainText('kubectl krew install deletesense/deletesense');
  await page.getByRole('link', { name: 'Try the impact preview' }).click();
  await expect(page).toHaveURL(/\/#impact$/);
  await expect(page.getByRole('heading', { name: 'Impact preview' })).toBeVisible();
});

test('fits a narrow viewport and keeps the sample readable without scripts', async ({ browser, baseURL }) => {
  const page = await browser.newPage({ viewport: { width: 320, height: 780 }, javaScriptEnabled: false });
  await page.goto(baseURL);
  await expect(page.getByRole('heading', { name: 'Impact preview' })).toBeVisible();
  await expect(page.getByText('3 references')).toBeVisible();
  await expect(page.getByRole('radio')).toHaveCount(0);
  expect(await page.locator('body').evaluate((body) => body.scrollWidth)).toBe(320);
  await page.close();
});

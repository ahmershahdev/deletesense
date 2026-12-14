# DeleteSense website

The sample cluster runs in the browser from fixed fixtures. Cloudflare Workers serves the site and never connects to
Kubernetes. There are no logins, write endpoints, cookies, or database queries.

## Develop

From this directory, run `npm ci --ignore-scripts` and `node node_modules/playwright/cli.js install chromium`.
Run `npm test` for the security and browser tests or `npm run dev` to preview the Worker locally.

## Deploy

`npm run deploy` builds the site and uses the Cloudflare account authorized in Wrangler. The account must own the
`ahmershah.dev` zone and permit Workers deployments. Wrangler binds `deletesense.ahmershah.dev` as a custom domain.

HTML uses a unique CSP nonce per response and is never cached. Built assets are content-addressed and immutable.
Crawler documents revalidate on each visit. Deploy through Workers so a release switches the Worker and assets
together. The platform throttles page renders to 120 requests per minute per IP at each edge location. The rate limit
is approximate and serves as abuse protection.

# DeleteSense website

The sample cluster runs in the browser from fixed fixtures. Cloudflare Workers serves the site and never connects to
Kubernetes. There are no logins, write endpoints, cookies, or database queries.

## Develop

From this directory, run `npm ci --ignore-scripts` and `node node_modules/playwright/cli.js install chromium`.
Run `npm test` for the security and browser tests or `npm run dev` to preview the Worker locally.

Run `bash site/tests/docker-journeys.sh` from the repository root with a Linux Docker engine. Desktop, keyboard, and
mobile Playwright sessions run in separate containers against one local Worker. An isolated second Worker handles
the HTTP smoke tests and the 360-request burst. Pass an output directory to keep browser screenshots, failure
traces, and the latency and rate-limit report in a known location.

## Deploy

`npm run deploy` builds the site and uses the Cloudflare account authorized in Wrangler. The account needs Workers
Scripts and Workers Routes access for the `ahmershah.dev` zone. Keep the `deletesense.ahmershah.dev` DNS record proxied
through Cloudflare so the Worker route can serve requests on that hostname.

HTML uses a unique CSP nonce per response and is never cached. Built assets are content-addressed and immutable.
Crawler documents revalidate on each visit. Deploy through Workers so a release switches the Worker and assets
together. The platform throttles page renders to 120 requests per minute per IP at each edge location. The rate limit
is approximate and serves as abuse protection.

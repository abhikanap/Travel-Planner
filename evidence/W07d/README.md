# W07d evidence · documentation refresh

Recorded 2026-12-13 on branch `wp/W07d`. Node 26.10.0, npm, Astro 7.4.13, system Google Chrome via `@playwright/test` from `e2e/`.

| File | Command | Result |
| --- | --- | --- |
| `site-build.log` | `cd docs-site && npm ci && npm run build` | Success: 11 pages (`/`, product, architecture, lifecycle, contracts, operations, evaluation, evidence, delivery, progress, ideation). The README screenshots are bundled as WebP |
| `check-links.log` | `cd docs-site && npm run check-links` (`docs-site/scripts/check-links.mjs`) | 116 source links in 11 Markdown files and 205 links in 11 built pages checked. Every page is in the navigation, no absolute local paths. **One expected problem:** `README.md` links to `LICENSE`, which does not exist in the repository yet, so the script exits 1 until that file is added |
| `browser-check.log`, `browser-check.mjs` | `npx astro preview` on `127.0.0.1:4391`, then the script in headless Chrome at 1280 and 390 px | All 11 routes load with no page errors, no broken images and no horizontal overflow. Every Mermaid block rendered to SVG (architecture 3, product, lifecycle, contracts, evaluation and delivery 1 each). No source block was left unrendered |

## What changed

- `README.md` (new): what the project is, screenshots from `evidence/W05a`, quick start, repository map, how it works in 8 steps, the worked example (USD 995 / 1,025 / 1,055 / 1,115; hold 100 outside cash), test and evaluation status with a `<!-- STATUS -->` block for the integrator, docs links and the licence.
- `docs/architecture.md`, `operations.md`, `evaluation.md`, `contracts.md`, `lifecycle.md`, `product.md`, `delivery.md`, `evidence.md`: rewritten to describe the system as built, with unbuilt parts marked **Proposed**.
- `ops/README.md`: neutral examples, plus a link to the operations guide.
- `docs-site`: `README.md` is now the home page and `Ideation.md` moved to `/ideation/`. The navigation lists all 11 pages. A link rewriter maps repo-relative links to site routes; other repository files link to `DOCS_REPO_URL/<path>` when that variable is set and render as plain text otherwise. The lifecycle playback now uses the real stage and sequence numbers. Added the `check-links` script.

## Verified while writing

- Every documented make target exists: `make -n` succeeded for `fixtures fixtures-check db db-down migrate seed-nyc dev-api dev-fixture dev-codex test test-rust test-db test-contracts web web-test web-mock eval-nyc eval-gold eval-codex stack-up stack-down e2e e2e-recovery`. `smoke-staging`, mentioned in the old operations page, does not exist and was removed from the docs.
- Every environment variable name and default was read from the code: `crates/api/src/main.rs`, `crates/worker/src/config.rs`, `crates/adapters/src/{lib,codex}.rs`, `compose.yaml`, `Makefile`, `Dockerfile`, `e2e/`.
- `make test` needs a database. The Makefile always exports `DATABASE_URL`, and with nothing listening `cargo test -p tp-store --test store` failed 15/15 on connect. The docs now say to run `make db` first.

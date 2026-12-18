# Design mocks

Visual references for the openOnyx 0.2.1 front. Each folder is named after the OpenSpec change it supports (`openspec/changes/<id>/`) and holds only that change's mocks plus an `ASSETS.md` (source, date, base commit, requirements, size, sha256). A mock that serves several changes lives in the principal change's folder; the other changes link to it.

**These are design mocks, not the final UI** (the only real captures are the v0.2.0 graph shots in `_mock-src/pwa-0.2.1/before/`, shown on the left of `05`). Base commit of the code they were designed against: `add4345`. Date: 2026-12-06. No GIF, MP4 or WEBM lives in the repo.

## Layout

```
design/
├── README.md                              this index
├── add-collapsible-side-panels/           01, 02, ASSETS.md
├── add-mobile-panels-drawer/              06, 06b, ASSETS.md
├── add-workspace-chat-block/              03, ASSETS.md
├── add-graph-lanes-grid/                  04, 07, 08, ASSETS.md
├── add-graph-view-switcher/               05, ASSETS.md
├── add-graph-list-view/                   09, ASSETS.md
└── _mock-src/pwa-0.2.1/                   sources to regenerate (ASSETS.md inside)
```

## Index

| File | OpenSpec change (folder) | Mock or real | Size (bytes) | sha256 |
|---|---|---|---|---|
| `01-escritorio-plegado.png` | [`add-collapsible-side-panels`](./add-collapsible-side-panels/ASSETS.md) | mock | 948499 | `ecd5ed329d3a3eaf60b84b6009708ebc42a6d25e3ac37e710beb2dc1790da237` |
| `02-escritorio-desplegado.png` | [`add-collapsible-side-panels`](./add-collapsible-side-panels/ASSETS.md) | mock | 960452 | `701e03512664116068b21007527856c60432742119b0ec6b9d78fe4076847931` |
| `03-chat-on-disk.png` | [`add-workspace-chat-block`](./add-workspace-chat-block/ASSETS.md) | mock | 362667 | `6830623788b86f3f1d926c157498beb70ba9139536e2e4ec3f2c000c962d6b2a` |
| `04-grafo-carriles.png` | [`add-graph-lanes-grid`](./add-graph-lanes-grid/ASSETS.md) | mock | 360399 | `8d47086e7e0ae19a719147bc931ec2907f6ece0bf6b0667ba6807357483ca486` |
| `05-grafo-antes-despues.png` | [`add-graph-view-switcher`](./add-graph-view-switcher/ASSETS.md) | mixed (left REAL v0.2.0, right mock) | 716735 | `52b8ac58bfd0a6a40a571c274a139f912ee5052dd22b4a4227b33cf8b496152f` |
| `06-movil-drawer.png` | [`add-mobile-panels-drawer`](./add-mobile-panels-drawer/ASSETS.md) | mock | 177558 | `fd2560d3451782f938250cc50479fc4a14c064df67c02f220e727d2634dc682c` |
| `06b-movil-plegado.png` | [`add-mobile-panels-drawer`](./add-mobile-panels-drawer/ASSETS.md) | mock | 506369 | `4729d877539211d5a98e26943e52465a24fc54dfe75b2c221833af66f534f451` |
| `07-movil-grafo.png` | [`add-graph-lanes-grid`](./add-graph-lanes-grid/ASSETS.md) | mock | 194009 | `0d7172caab31eb871ee02116d1b535f5300e346473ce6312da573b5d4279ae02` |
| `08-grafo-protanopia.png` | [`add-graph-lanes-grid`](./add-graph-lanes-grid/ASSETS.md) | mock (simulated protanopia) | 388168 | `ae58e745caabf2b85277872b62805468d38c3301c08c97edb64d01ad8152c79e` |
| `09-grafo-lista.png` | [`add-graph-list-view`](./add-graph-list-view/ASSETS.md) | mock | 368602 | `50c39ec167d138939a2e8d5af1fcbd365d83d6924096986d4cae0cd9eecd0568` |

Changes without their own mocks link to the closest one from their `proposal.md`: `add-ui-state-storage`, `add-announce-queue`, `add-session-popover`, `add-chat-actions-menu`, `add-topbar-conditional-chips`, `add-forced-open-alerts`, `update-chat-watchdog-timeout` (to `01`/`02`/`06`/`06b`), and `add-graph-layout-model`, `add-graph-run-grouping`, `add-graph-zoom-levels`, `add-graph-inspector-shared`, `add-graph-inspector-neighbors`, `update-graph-sse-reconnect`, `add-graph-live-render-budget`, `add-graph-classic-module`, `add-front-chrome-headless-tests` (to `04`/`05`/`07`).

## File size rule

The repository limit is 1 MB per file inside `design/`. Checked on every file, including `_mock-src/pwa-0.2.1/assets/` and `before/`: the largest is `add-collapsible-side-panels/02-escritorio-desplegado.png` at 960452 bytes (937.9 KiB); 29 binary/mock asset files (5660446 bytes, 5.40 MiB). No file exceeds 1 MB, so no recompression was needed.

## Mock tooling (not part of the product)

The files under `_mock-src/pwa-0.2.1/` listed below are designer tools. They exist only to regenerate the mock PNGs and, in `before/`, the two real v0.2.0 captures. Nothing in the project compiles or executes them. They are not product, CI or test-chain dependencies, and they add no package to the repository.

| File | Role |
|---|---|
| `shoot.js` | Renders every mock PNG from the HTML sources and writes each one into the folder of its owning change (the `OWNER` map at the top of the script). |
| `before/capture.js` | Drives a local Chrome to produce `real-before-graph.png` against a local `openonyx serve`. |
| `before/zoom.js` | Same stack, produces `real-before-zoom.png`. |
| `before/fake.py` | Scripted OpenAI-compatible model server (Python 3, standard library only) used for those real captures. |
| `before/setup.sh` | Builds the scratch git workspace and config under `/tmp` that the real capture uses. |

They need:

- Node.js, to run `shoot.js`, `before/capture.js` and `before/zoom.js`.
- The `puppeteer-core` package installed **outside** the repo. The scripts do `require(process.env.PUPPETEER_CORE || 'puppeteer-core')`.
- A local Chrome binary. The scripts read `CHROME_BIN` and default to `/usr/bin/google-chrome`.
- Python 3 for `fake.py` (stdlib only: `http.server`, `json`, `sys`, `time`). No pip package.

How they are launched (read from the scripts themselves):

```
cd design/_mock-src/pwa-0.2.1
PUPPETEER_CORE=/path/to/node_modules/puppeteer-core CHROME_BIN=/usr/bin/google-chrome node shoot.js          # all ten
PUPPETEER_CORE=... node shoot.js 04                                                                           # only names starting with 04
```

`before/capture.js` and `before/zoom.js` use the same `PUPPETEER_CORE` / `CHROME_BIN` variables and talk to `http://127.0.0.1:18788` (a local `openonyx serve`). Launch them as `node capture.js` and `node zoom.js` from `before/`, with that server already running. `fake.py` takes the listen port as `sys.argv[1]`: `python3 fake.py <port>`.

The PNGs were generated with Chrome 156 headless at 1440x900 @2x (desktop), 360x740 @3x touch (phone) and 1160x900 / 2200x900 @2x for the chat-on-disk and before/after pages. Product front tests use only Chrome headless from Rust (see the change `add-front-test-fixtures`); they do not run these scripts.

## Regenerating the mocks

Further notes for `shoot.js` (launch command is in the section above):

- `05` embeds `../../add-graph-lanes-grid/04-grafo-carriles.png`, so regenerate `04` first (the script does it in order).
- Regeneration was verified byte-identical for all ten PNGs on 2026-12-06.
- `assets/` holds copies of `open-onyx/web/styles.css`, `graph.css` and `logo.jpg` at `add4345` (the design tokens the mocks use). Refresh them from the repo when the tokens change.
- The credentials in `before/capture.js` and `before/zoom.js` are throwaway mock values.

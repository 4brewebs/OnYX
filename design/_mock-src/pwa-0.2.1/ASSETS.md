# Assets of `_mock-src/pwa-0.2.1`

Sources to regenerate the design mocks. Base commit: `add4345`. Date: 2026-12-06. See the [index](../../README.md#regenerating-the-mocks).

| File | What it is | Size | sha256 |
|---|---|---|---|
| `app.html` | Chat mock page (views plegado, desplegado, movil, movil-cerrado). | 12265 B (12.0 KiB) | `f49c01518e4cc7c03a981589ddee3b843a6c23404564ef64c6a6e0b42f16b2d6` |
| `assets/graph.css` | COPY of open-onyx/web/graph.css at add4345 (graph tokens). | 13969 B (13.6 KiB) | `0c9869d3b458f49632cd8b0780a30b495669ee2edaea32397587bc5d44f25d70` |
| `assets/logo.jpg` | COPY of open-onyx/web/logo.jpg at add4345. | 13756 B (13.4 KiB) | `89565196f048f5b67ec923c991d9f9195f8fe814c1e035aa252189948cc66815` |
| `assets/styles.css` | COPY of open-onyx/web/styles.css at add4345 (design tokens). | 45666 B (44.6 KiB) | `aa2cc908bfac4e62a882f00efd826b8af404dde43a4052dfbf5d81c067e45243` |
| `before-after.html` | Before/after comparison page. | 3675 B (3.6 KiB) | `add43a5111503f77c6d775db2f69d1fd362170ae46ee6dc12523e5ebfecfe323` |
| `before/capture.js` | Drives Chrome to produce real-before-graph.png against a local openonyx serve. | 1924 B (1.9 KiB) | `c3a567861c5bce0ca69c8799aa318880073bd48b580df45125ac9788127b2d6a` |
| `before/fake.py` | Scripted OpenAI-compatible model server (Python stdlib) used for the real capture. | 3018 B (2.9 KiB) | `5739dcabaad6cd864eed37d8b057317e0040cd658b272a612c47afcbda9f946f` |
| `before/real-before-graph.png` | REAL capture of the v0.2.0 graph (add4345) at 1440x900 @2x, dark theme, scripted session. | 183383 B (179.1 KiB) | `d79159e662ccf59c0ca60250f83dfa0687bde5e00b2b7de2d90e531e1c974eec` |
| `before/real-before-zoom.png` | REAL capture of the same graph zoomed to 63%. | 323689 B (316.1 KiB) | `79ae32fe8f011411279a844084b321b48fc4de248b54c19e0ad68df196715c35` |
| `before/setup.sh` | Creates the scratch git workspace and config used for the real capture (under /tmp). | 997 B (1.0 KiB) | `cbc3910940bf1f6512d15cd9b68a09f91cdb39537a2258c85aa40b616f5d3ed5` |
| `before/zoom.js` | Drives Chrome to produce real-before-zoom.png. | 1151 B (1.1 KiB) | `ba2edbf27dd64077fdfe5f9bd0df4d64c84049bf95591a7acfcda1dd05be5626` |
| `chat-on-disk.html` | On disk chat mock. | 3213 B (3.1 KiB) | `b8edb53cc6716519c59041dcd6627b5200cc584c9393746c4bb1714a682e1fb5` |
| `graph-data.js` | Fixture data for the graph mock. | 4767 B (4.7 KiB) | `103e0fddca337567455c3b5f6267de630794e24f2d947cecb79926c13541f9c5` |
| `graph-render.js` | Renderer of the graph mock. | 9633 B (9.4 KiB) | `39cb490d3cffbf68c28aa6be8cec227f341a345396b8e6762fef74955d477385` |
| `graph.html` | Graph mock page (lanes, list, protan, mobile). | 5147 B (5.0 KiB) | `96e3f50dc0ee363aab062b6704065d58354d15c3d8ac020a8872ee0f1dcc2625` |
| `lib.js` | Shared helpers for the mock pages. | 4021 B (3.9 KiB) | `22efdaf2efb441c3e897f8e76e4cd80f93d9da57e920bd1bf271a2c5a8d450f3` |
| `mock-graph.css` | Styles of the graph mock. | 21538 B (21.0 KiB) | `25818857055640afe7a90ddb5ad15ab358d61a24e8bed44b975b4c627427d04d` |
| `mock.css` | Styles of the chat mock. | 18904 B (18.5 KiB) | `7762e9913f7deb2677c9b040cf92f3be66df92b3462efff6c185a37a6915fc7f` |
| `shoot.js` | Screenshot script (puppeteer-core + Chrome headless). Writes each PNG to design/<change>/. Designer tool, not part of the product test chain. | 3126 B (3.1 KiB) | `f82c434cffa5dc0983a1db1ed83874348b0bbe39bfa48987b856f8d3d843d59e` |

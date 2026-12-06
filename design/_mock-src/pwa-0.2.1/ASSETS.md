# Assets of `_mock-src/pwa-0.2.1`

Sources to regenerate the design mocks. Base commit: `add4345`. Date: 2026-12-06. See the [index](../../README.md#regenerating-the-mocks).

| File | What it is | Size | sha256 |
|---|---|---|---|
| `app.html` | Chat mock page (views plegado, desplegado, movil, movil-cerrado). | 11892 B (11.6 KiB) | `81e28d8ffbd4ae0baf36a8527f41ad4b89f20ca473cc8927aa4eba369c098540` |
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
| `chat-on-disk.html` | On disk chat mock. | 3161 B (3.1 KiB) | `0b9d87f9d70504ba6595b356b8229f1aa27e20834a8c20d141d721e7f7266428` |
| `graph-data.js` | Fixture data for the graph mock. | 4767 B (4.7 KiB) | `103e0fddca337567455c3b5f6267de630794e24f2d947cecb79926c13541f9c5` |
| `graph-render.js` | Renderer of the graph mock. | 9633 B (9.4 KiB) | `39cb490d3cffbf68c28aa6be8cec227f341a345396b8e6762fef74955d477385` |
| `graph.html` | Graph mock page (lanes, list, protan, mobile). | 5147 B (5.0 KiB) | `96e3f50dc0ee363aab062b6704065d58354d15c3d8ac020a8872ee0f1dcc2625` |
| `lib.js` | Shared helpers for the mock pages. | 4021 B (3.9 KiB) | `22efdaf2efb441c3e897f8e76e4cd80f93d9da57e920bd1bf271a2c5a8d450f3` |
| `mock-graph.css` | Styles of the graph mock. | 20029 B (19.6 KiB) | `5b4e278abc93048c4f823f81cc8f724fcda63d62c1e0e5b10b4544aa5ba48a26` |
| `mock.css` | Styles of the chat mock. | 11960 B (11.7 KiB) | `1816757e87ab0c4b5e31f08904934c91fda0d1ced35e08af90db793a0ac12590` |
| `shoot.js` | Screenshot script (puppeteer-core + Chrome headless). Writes each PNG to design/<change>/. Designer tool, not part of the product test chain. | 3126 B (3.1 KiB) | `f82c434cffa5dc0983a1db1ed83874348b0bbe39bfa48987b856f8d3d843d59e` |

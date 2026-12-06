## 1. Module

- [ ] 1.1 `open-onyx/web/graph-layout.js` (stub from `serve-graph-layout-asset`): `buildModel(frame, prevModel)` with incremental append and full rebuild rules.
- [ ] 1.2 Same file: `pairCalls`, `axis` (ordinal columns, gaps, now column, pruned ghost), `listModel`, `neighbors`.
- [ ] 1.3 Same file: label and tool sanitising; schema check.

## 2. Tests (Chrome headless, level H)

- [ ] 2.1 `open-onyx/web/tests/graph-layout.html` with table tests from fixtures F1 (small), F2 (500 concepts, 2 agents), F3 (2000 concepts, 600+ columns): pairing table, axis, incremental versus rebuild equality, neighbours groups, hostile labels.

## 1. Fixtures and scenarios

- [x] 1.1 `open-onyx/web/tests/fixtures/`: `F1.json`, `F2.json`, `F3.json`, `F-classic.json`, and a hostile-label variant (`<img onerror>`, U+202E, `\u0007`).
- [x] 1.2 `open-onyx/web/tests/scenarios/`: S1 to S5 and S-G as data (scripted turns, expected observable results).

## 2. Shared checks and profiles

- [x] 2.1 `open-onyx/web/tests/checks.js`: contrast check (WCAG formula on computed tokens, both themes), live-region allowlist check, `securitypolicyviolation` counter, `MutationObserver` counter helper.
- [x] 2.2 `open-onyx/web/tests/README.md`: the profile table (E, M, FC, RM, protanopia, achromatopsia, themes) with the exact CDP calls, and how a front change adds a scenario.

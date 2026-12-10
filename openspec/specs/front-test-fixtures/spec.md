# front-test-fixtures Specification

## Purpose
Shared fixtures, scenarios, profiles and checks so every front change is verified the same way.

## Requirements

### Requirement: Shared fixtures
The repository SHALL provide fixtures F1 (small), F2 (500 concepts, 2 agents), F3 (2000 concepts and more than 600 columns) and F-classic for the graph, and a variant with hostile labels, all under `open-onyx/web/tests/fixtures/`.

#### Scenario: Fixture sizes
- **WHEN** the fixtures are loaded at level H
- **THEN** F2 has 500 concepts and 2 agents, F3 has 2000 concepts and builds more than 600 columns, and the hostile variant contains a label with `<img onerror>`, U+202E and `\u0007`

### Requirement: Scripted scenarios as data
The repository SHALL define scenarios S1 (plan and two services), S2 (an `fs_edit` approval with a diff), S3 (a failing subagent), S4 (freeze and scrub), S5 (300 transcript entries) and S-G (graph approval, error, rewind, stream drop and recovery), each as data that declares its scripted turns.

#### Scenario: Catalogue
- **WHEN** the scenario directory is listed
- **THEN** S1 to S5 and S-G exist and each declares its turns and its expected observable results

### Requirement: Standard test profiles
The test documentation and helpers SHALL define profile E (1440x900, DPR 1), profile M (360x740, DPR 3, mobile and touch emulation, optional CPU throttle x4), forced-colors, reduced-motion, protanopia, achromatopsia, and both themes, with the exact emulation calls.

#### Scenario: Profile M
- **WHEN** profile M is applied through CDP
- **THEN** `innerWidth` is 360, `innerHeight` is 740 and `matchMedia('(pointer: coarse)')` matches

#### Scenario: Viewport meta present
- **WHEN** a level H page for profile M is loaded without a viewport `<meta>`
- **THEN** `innerWidth` stays near 980, which is why every test page carries the viewport `<meta>`

### Requirement: Shared accessibility and safety checks
The shared checks SHALL include a contrast check using the WCAG formula on computed tokens in both themes, a closed-allowlist check of live regions, a counter of `securitypolicyviolation` events and a `MutationObserver` counter, and every UI scenario run MUST end with zero CSP or Trusted Types violations.

#### Scenario: Contrast helper
- **GIVEN** a token pair of `#000000` on `#ffffff`
- **WHEN** the contrast helper runs
- **THEN** it returns 21:1, and a pair below 4.5:1 for text is reported as failing

#### Scenario: Violation counter
- **WHEN** any Level C scenario finishes
- **THEN** the violation counter is 0

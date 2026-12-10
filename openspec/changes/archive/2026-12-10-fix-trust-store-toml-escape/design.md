# Design: fix-trust-store-toml-escape

## Context

See proposal.md. At add4345 (unchanged in `develop`):

- `write_trust_records` (`onyx-workspace/src/trust.rs:408-441`) emits `root = "{escape_toml_string(root)}"` (`:419`).
- `escape_toml_string` (`:445-447`) is `raw.replace('\\', "\\\\").replace('"', "\\\"")`.
- `parse_trust_toml` (`:318-`) iterates `text.lines()`, so a raw line break splits the value; `parse_quoted_toml_string` (`:449-`) then fails with `expected quoted string`, and `load_trust_records` (`:309-316`) returns `Err` for the whole file.
- `evaluate_workspace_trust` (`:170-`) turns that `Err` into an empty record list (`.ok()`), so every workspace reads as untrusted; `trust_workspace` and `revoke_workspace_trust` propagate the error.
- `parse_quoted_toml_string` already decodes `\"`, `\\`, `\n`, `\r`, `\t`.

## Decisions

- Escape `\n` as the two characters `\n` and `\r` as `\r` in `escape_toml_string`, after the existing `\` and `"` replacements (order matters: backslash first). No reader change: it already decodes both.
- Do not escape the tab (valid raw inside a TOML basic string, already round-trips) and do not add `\uXXXX` handling (reader change, out of scope).
- Keep `fail closed, never overwrite` for stores that are already corrupt. Do not add automatic repair.

## Risks / Trade-offs

- [Other control characters in a path (e.g. `\x1b`) still produce a TOML-invalid file] → the reader here is lenient and accepts them raw; documented as out of scope.
- [A store written by this code and read by an older `openonyx`] → older readers also decode `\n` and `\r`, so it stays readable.

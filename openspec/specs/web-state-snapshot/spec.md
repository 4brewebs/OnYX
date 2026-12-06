# web-state-snapshot Specification

## Purpose

Describes the `onyx.web.state.v1` session snapshot served by `GET /api/v1/state` and pushed as `event: state` on the chat stream. Baseline written from `open-onyx/src/web.rs` (`WebStateSnapshot`, `publish_snapshot`) at add4345 (v0.2.0).

## Requirements

### Requirement: State snapshot schema

The system SHALL serve the session snapshot with `"schema": "onyx.web.state.v1"` on `GET /api/v1/state` and in `event: state`.

#### Scenario: State endpoint

- **WHEN** an authenticated client requests `GET /api/v1/state`
- **THEN** the JSON body has `"schema": "onyx.web.state.v1"`

### Requirement: Publish only on change

The system SHALL bump the snapshot version and wake chat subscribers only when the snapshot content, ignoring its version, differs from the previous one.

#### Scenario: Unchanged snapshot

- **WHEN** the session publishes a snapshot identical to the previous one
- **THEN** no new `event: state` frame is sent

### Requirement: Root agent flag

The system SHALL mark an agent snapshot with `is_root: true` exactly when the agent has no `agent.parent` link.

#### Scenario: Subagent

- **WHEN** a subagent with a parent link is listed
- **THEN** its `is_root` is `false`

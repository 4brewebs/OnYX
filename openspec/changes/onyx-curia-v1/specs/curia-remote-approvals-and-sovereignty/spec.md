## ADDED Requirements

### Requirement: Uniform Policy Lattice, Honest L4 Sandbox Gates, and Rewind-Safe Approval Frontier

`Onyx Curia` SHALL enforce a strictly monotone Policy Lattice (`Tenant/Org > Team > Project > Mission > Agent`, `Deny > Ask > Allow`). `L4` Bounded-YOLO and Curia Board subgraph `YOLO up to here` MUST be enabled ONLY when all preconditions hold:
1. Explicit `max_usd` and `max_wall_secs` caps with known pricing (`Option<f64>::Some` for remote APIs or explicit `LocalZeroCost` for local `Ollama`/`vLLM`/`LM Studio` endpoints).
2. Kernel FS + network sandbox isolation (`caps.is_hard_fs_net_isolated(mode) == true`: `bwrap` on Linux, `sandbox-exec` on macOS, or `strict-container` everywhere; **hard-refused** on Windows `Win32Job` `env+job (no-FS)` AND on Linux `Landlock`/`None` `env+pgid` without usable `bwrap`).
3. `WorkspaceTrust == Trusted`.
4. Control Plane paths unconditionally `Deny` and merges gated by the hardened Speculative Merge Arbiter.

Because `onyx-soul-agents` rewinds `(agent_birth, request_seq)` counters on snapshot restore, `Onyx Curia`'s external approval deduplication frontier MUST scope uniqueness by `UNIQUE(tenant_id, operation_key, branch_epoch)` (bumping `branch_epoch` on `Rewind`, issuing a new `execution_id` on `Fork`) and MUST store `descriptor_hash` (`blake3` of canonical `(tool, args, route)`) to reject mismatched replays as `descriptor_conflict`.

#### Scenario: Unconfined Linux no-bwrap host or Windows host refuses L4 and subgraph YOLO

- **GIVEN** a host running `sandbox_mode = "workspace-write"` without kernel FS/net confinement (`Win32Job` on Windows or `Landlock`/`None` `env+pgid` on Linux without `bwrap`)
- **WHEN** the operator or a mission attempts to activate `L4` or `YOLO up to here`
- **THEN** `curia-core` refuses `L4` with `"code": "unconfined_auto_approve_refused"` and offers `strict-container` or honest downgrade to `L2` (`AskHighRisk`)

#### Scenario: Rewound worker reuses request_seq under new branch_epoch without colliding

- **GIVEN** approval `(fin-s4-au09:1:5, branch_epoch=0)` was decided before tick 20, and the operator rewinds to tick 10 (`branch_epoch` becomes `1`)
- **WHEN** the rewound continuation emits `fin-s4-au09:1:5` for a different tool under `branch_epoch=1`
- **THEN** `curia-core` records a separate approval row under `(fin-s4-au09:1:5, branch_epoch=1)`, while any replay against `branch_epoch=0` with a mismatched `descriptor_hash` is rejected with `"code": "descriptor_conflict"`

---

### Requirement: Device-Bound Mobile/Smartwatch Approvals, Major-LTS Perpetual Licensing, and Verifiable Agent SBOM

Every escalated approval MUST compute a deterministic `RiskAssessment` (`Low` | `Medium` | `High` | `Critical`, `score_bp 0..=10000`) and enforce:
- Paired device cryptographic signature (`Ed25519` or WebAuthn `P-256` Passkey) + single-use `action_nonce` + `risk_hash` + `now < expires_at_ms` (anti-replay; expired approvals auto-deny).
- Mandatory **biometric/Passkey step-up confirmation** for `Critical` actions and Global Kill Switch.
- Smartwatch 1-tap `Approve` strictly restricted to `Low`/`Medium` risk; `High`/`Critical` MUST escalate to smartphone or desktop with diff inspection.

`Onyx Curia` MUST operate 100 % locally on user-owned compute (Linux/Windows/macOS workstation, Mac Mini, home server, BYO VPS) with user-supplied LLM keys or local Ollama/vLLM, requiring **zero mandatory vendor SaaS subscription**:
- **Major-LTS Perpetual Ownership & Free Maintenance**: Desktop licenses (`Personal & Freelance` at `29 €` for natural persons / solo freelancers without an incorporated legal entity; `Startup / Company` at `300 €` or approved `0.5 %` Equity Warrant for incorporated entities; `Enterprise` custom negotiated) grant perpetual rights to that Major LTS (`v1 LTS`, `v2 LTS`, …). Bug fixes and security patches for a purchased LTS MUST remain free; upgrading to a newer Major LTS MUST be strictly optional with zero forced lockout of previously purchased versions.
- **Offline Cryptographic License Verification (Zero Phone-Home DRM)**: Desktop license keys SHALL verify offline using an embedded `Ed25519` public key (`tier`, `major_lts`, `issued_at`) with zero mandatory online activation check or background telemetry spying. Mobile + Watch companions unlock via one-time store purchase (`9,99 €`, Watch included with Mobile) on App Store / Google Play.
- **Local Connectivity & Agent SBOM**: Mobile and Watch connect over LAN (mDNS), Tailscale/WireGuard, or user HTTPS; any optional push relay MUST carry only end-to-end encrypted (`X25519 + ChaCha20-Poly1305`) wake-up pings with zero plaintext code/diffs. Every accepted merge MUST emit a tamper-evident **Agent SBOM** linked to the `blake3` `audit_events` chain.

#### Scenario: Offline Ed25519 Major-LTS license runs forever without phone-home DRM

- **GIVEN** a user holds a valid offline-signed `Personal & Freelance` `v1 LTS` license and a newer `v2 LTS` is later released
- **WHEN** the user runs `Onyx Curia v1.x` completely offline without purchasing `v2 LTS`
- **THEN** `curia-core` verifies the `v1 LTS` signature locally with zero network calls, applies `v1.x` security/bug patches freely, and never disables or degrades any `v1 LTS` capability

#### Scenario: Watch 1-tap approve on Critical governance merge is rejected and escalated

- **GIVEN** an approval touching `.github/workflows/release.yml` is scored `RiskTier::Critical` (`requires_step_up = true`)
- **WHEN** a watch companion sends a non-step-up 1-tap approve
- **THEN** `curia-daemon` rejects it with `"code": "step_up_required"`, logs an audit event, and escalates to phone/desktop for biometric confirmation

#### Scenario: Full offline consultancy run after one-time purchase

- **GIVEN** a licensed `Onyx Curia` installation running local Ollama models and paired with iPhone/Watch over LAN
- **WHEN** external internet access is disconnected
- **THEN** `Onyx Curia` operates all 4 Altitudes, Curia Board sprints/DAG, parallel `openonyx engine` workers, local `timeline_fts` divergence search, LAN mobile/watch approvals, and Agent SBOM generation with zero vendor cloud calls

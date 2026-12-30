# API and CLI Contract Roadmap

Status: closed

Long-term references:

- `plans/000-long-term-specification.md#2-canonical-api-invariants`
- `plans/000-long-term-specification.md#4-cli-invariants`
- `plans/001-terminology-and-domain-model.md#core-request-model`
- `plans/002-long-term-roadmap.md#phase-3--apicli-consolidation`

Related ADRs:

- `plans/adrs/ADR-0001-canonical-protection-request.md`
- `plans/adrs/ADR-0003-byte-vs-pixel-paths.md`

## 1. Purpose and ownership boundary

Owns the public Rust surface (`ProtectionRequest` convergence, auxiliary
APIs, legacy adapters, module decomposition) and the CLI contract
(commands, flags, exit codes, JSON output, docs). Owns `src/types/`,
`src/lib.rs` orchestration surface, `stegoeggo-cli/` routing. Does not
own carriers, containers, or release binaries.

## 2. Work classification

### Invariants

- New features on `ProtectionRequest` first; legacy translates only.
- CLI protection routes through
  `request::build_protection_request_with_explicit_options` + byte APIs.
- Exit codes 0–5 and `version` first-line contract.

### Capabilities

- `protect`/`inspect`/`verify`/`version`/`update`, `keygen`/`sign`/
  `verify-manifest` (signatures), conformance binary.

### Infrastructure

- Request resolution, plan executors, module facades.

### Polish

- Robustness/CLI polish, binary-size measurement, contract
  consolidation.

## 3. Non-goals

Carrier algorithms, container codecs, updater transport internals,
release publication.

## 4. Current state

Original M1–M6 closed at 0.4.2. `STABILITY.md` freezes stable functions/types/commands;
deprecated adapters retained through 0.x. Evidence:
`tests/request_api.rs`, `tests/request_aux_convergence.rs`,
`tests/robustness.rs`, `tests/plan065_legacy_compat.rs`,
`examples/` compiling.

Source review at `a0c349707aacbad291e523f6b565a65b068df8e6` identified new
corrective work: cross-input batch collisions, full CLI reads before library byte
limits, JSON stdout contamination, and omitted inspection policy facts. It also
identified consumer-admission guidance and private orchestration maintenance.
M007–M011 are implemented and closed on candidate
`57c39bec84107696bb517eda52d8d754abe3695e`. The final required local check,
feature matrix, binding suites, and corrected M011 benchmark passed. Candidate
Check, C, Node 22/24/26, Python, release-drift, and Assurance workflows passed.
The first Linux ARM Assurance attempt hit a transient `Text file busy` process
launch; its targeted rerun passed. PR #5 remains draft and unmerged.

## 5. Target architecture

Preserve the 0.x public API and byte/pixel split; v1 removals remain deferred.
Add one preflighted batch destination plan, bounded CLI ingestion, and compatible
JSON projections. Consumer examples own admission and worker lifetime; the library
keeps its existing concurrency boundary. Private preparation/execution convergence
follows corrective closure and does not introduce extra report work on cheap paths.

## 6. Dependency graph

Rights-metadata M1–M2 + stego-carrier M3 (interface contracts, stable)
→ original API/CLI milestones (hard). All original milestones closed.

New follow-ups:

- M007 batch preservation and M008 bounded reads have no hard dependencies.
- M009 JSON contract has no hard dependencies; sequence after M007/M008 when
  editing shared CLI files to avoid overlapping changes.
- M010 consumer-owned async integration is implemented; it adds no
  production executor or global scheduler.
- M007, M008 and M009 are closed; their required correctness evidence is
  satisfied. M011 implementation and candidate-specific closure evidence are also
  complete.
- Maintenance-quality M007 configuration assurance is an independent evidence
  workstream; required-gate changes remain a separate maintainer decision.

## 7. Milestones

- M1 robustness/CLI polish + default-policy/equivalence correctives —
  flat `012`, `047`. Class: polish/capability.
- M2 API/CLI consolidation + binary size — flat `042`, `043`.
  Class: capability/polish.
- M3 post-corrective evidence closures — flat `050`, `051`.
  Class: polish.
- M4 pre-v1 consolidation + request/verification convergence + module
  decomposition — flat `061`, `081`, `082`, `083`, `084`.
  Class: infrastructure/invariant.
- M5 CLI dependency consolidation + roadmap/fuzz correctives — flat
  `086`–`089` (interface to release-distribution). Class: polish.
- M6 command-surface simplification — flat `098`. Class: capability.

- **M007 — Batch input preservation.** Class: invariant. Resolve and validate all
  destinations against all selected input identities before any worker writes.
- **M008 — Bounded CLI file reads.** Class: invariant. Enforce existing image and
  manifest byte bounds during ingestion, before full buffering.
- **M009 — CLI JSON stream and inspection contract.** Class: capability. Keep
  stdout machine-readable across flags/failures and expose rights facts through
  backward-compatible schema-v1 additions.
- **M010 — Bounded async consumer integration.** Class: capability. Provide a
  compiling, tested consumer recipe for admission before buffering and correct
  worker-owned permit lifetime under cancellation.
- **M011 — Canonical processing orchestration.** Class: infrastructure; implementation
  and local equivalence/performance plus candidate CI evidence complete.
  Share private preparation/execution after M007–M009 correctness closure without
  changing stable projections, error precedence, or cheap-path work.

## 8. Cross-cutting requirements

Compat: 0.x aliases (root positional syntax, `--verify`) retained;
removal tracked in `DEPRECATIONS.md`. Docs: `docs/cli-usage.md`,
`docs/rust-api.md`, `docs/migration-v0.3.md`,
`architecture/cli.md`. MSRV 1.89; `forbid(unsafe_code)`; examples keep
compiling. JSON fields retain names/types/meaning within schema v1; additions
are explicit and nullable where appropriate. No new blanket overwrite default,
global async limit, CI gate, cryptographic algorithm change, or public API removal
is authorized by these follow-up plans.

## 9. Verification strategy

Request/compat/robustness suites + `./scripts/check.sh`; CLI rehearsal
scripts for installer/updater-adjacent claims live in
release-distribution. New milestones require the failing baseline reproduction
where applicable, negative/partial-failure evidence, and their exact targeted
commands before closure. M010 tests permit lifetime under cancellation; M011
requires downstream binding compatibility and no-extra-work/performance evidence.

## 10. Risks and decision points

`has_notice()`-for-any-DMI and `Option<bool>` injection semantics remain documented
gotchas. Batch preflight does not promise protection against hostile external path
mutation. Encoded byte limits are not total RSS limits. Async permits must remain
owned by the worker, not the cancelled waiter. JSON additions must not redefine
old fields. Blanket no-clobber behavior, a public async executor, or required-gate
promotion would require separately reviewed scope/decisions.

## 11. Completion definition

Original M1–M6 completion remains accepted. Each new milestone closes only with its
named accepted closure record, observable acceptance criteria, and exact verification
evidence. The roadmap is closed for the current milestones; infrastructure M011
cannot substitute for the corrective capability/invariant evidence.

## 12. Milestone status table

| Milestone | Status | Implementation plan | Closure record | Blockers |
|---|---|---|---|---|
| M1 polish/policy | closed | flat `012`/`047` | `047-status.md` | — |
| M2 consolidation/size | closed | flat `042`/`043` | `042-status.md`, `043-status.md` | — |
| M3 evidence closure | closed | flat `050`/`051` | `050-status.md`, `051-status.md` | — |
| M4 pre-v1 convergence | closed | flat `081`/`082`/`083`/`084` | `081-status.md`–`084-status.md` (as present) | — |
| M5 dep consolidation | closed | flat `086`–`089` | `086-status.md`–`089-status.md` (as present) | — |
| M6 command surface | closed | flat `098` | `098-status.md` | — |
| M007 batch input preservation | closed | `plans/implementation/api-cli-contract/007-batch-input-preservation.md` | `plans/closure/api-cli-contract/007-status.md` | CI and Assurance passed on candidate `57c39be` |
| M008 bounded CLI reads | closed | `plans/implementation/api-cli-contract/008-bounded-cli-file-reads.md` | `plans/closure/api-cli-contract/008-status.md` | CI and Assurance passed on candidate `57c39be` |
| M009 JSON contract | closed | `plans/implementation/api-cli-contract/009-cli-json-contract.md` | `plans/closure/api-cli-contract/009-status.md` | CI and Assurance passed on candidate `57c39be` |
| M010 bounded async consumer integration | closed | `plans/implementation/api-cli-contract/010-bounded-async-integration.md` | `plans/closure/api-cli-contract/010-status.md` | CI and Assurance passed on candidate `57c39be` |
| M011 processing orchestration | closed | `plans/implementation/api-cli-contract/011-canonical-processing-orchestration.md` | `plans/closure/api-cli-contract/011-status.md` | CI and Assurance passed on candidate `57c39be` |

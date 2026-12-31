# StegoEggo Active Planning Registry

Compact control surface for active interim planning. Detailed requirements
stay in roadmaps, implementation plans, `closure/`, and Git history.

Canonical direction: `plans/000-long-term-specification.md`,
`plans/001-terminology-and-domain-model.md`,
`plans/002-long-term-roadmap.md`, `plans/003-planning-process.md`.
System guide: `plans/README.md`. Flat `001`–`107` are immutable
predecessor history, indexed by the roadmaps below.

## Status vocabulary

- **proposed** — exists but not approved for execution.
- **ready** — dependencies satisfied; may be handed off.
- **active** — implementation or closure work in progress.
- **blocked** — a named dependency or evidence requirement prevents progress.
- **closing** — implementation landed; closure evidence being gathered.
- **closed** — closure record accepted.
- **conditionally closed** — substantial work landed, named evidence outstanding.
- **superseded** — replaced by another document.
- **archived** — inactive; retained for traceability.

## Active subsystem roadmaps

| Subsystem | Status | Roadmap | Current milestone | Dependencies or blockers |
|---|---|---|---|---|
| rights-metadata | closed | `plans/subsystems/rights-metadata-roadmap.md` | all milestones closed | none |
| container-correctness | closed | `plans/subsystems/container-correctness-roadmap.md` | all milestones closed | none |
| stego-carrier | closed | `plans/subsystems/stego-carrier-roadmap.md` | all milestones closed | none |
| verification-conformance | closed | `plans/subsystems/verification-conformance-roadmap.md` | all milestones closed | none |
| api-cli-contract | closed | `plans/subsystems/api-cli-contract-roadmap.md` | original M1–M6 and M007–M011 closed | candidate SHA `57c39be`; required Check, binding, release-drift, and Assurance workflows passed |
| release-distribution | active | `plans/subsystems/release-distribution-roadmap.md` | M004 0.4.3 release ready; M001 blocked pending public B; M002 conditionally closed; M003 closed | M004 is the ordinary stable B handoff intended to supply both M001 and M002 live evidence |
| language-bindings | active | `plans/subsystems/language-bindings-roadmap.md` | M001–M010 complete; M011 closed | All five Python wheel builds and smokes plus sdist build/install smoke passed in artifact run 44565805002; PR #4 remains open/unmerged to land macos-15 runner correction; independent of root-workspace M006 |
| stego-library-evolution | active | `plans/subsystems/stego-library-evolution-roadmap.md` | M001–M005 and M008 closed; M006 blocked; M007 proposed | M006 waits only for ADR-0007 acceptance |
| maintenance-quality | active | `plans/subsystems/maintenance-quality-roadmap.md` | M001, M003–M010 closed; M002 proposed optional polish | M002 and required-gate promotion remain separate maintainer decisions |

## Implementation plans and conditional closures

| Subsystem | Milestone | Status | Plan | Notes |
|---|---|---|---|---|
| release-distribution | M002 Eggpack producer adoption and second-consumer qualification | conditionally closed | `plans/implementation/release-distribution/002-eggpack-producer-adoption-and-second-consumer-qualification.md` | cutover landed at `3b96fae` (Eggpack pin `56ed7e7`); live B > 0.4.2 evidence remains outstanding, shared with M001 |
| release-distribution | M004 0.4.3 release and planning reconciliation | ready | `plans/implementation/release-distribution/004-0.4.3-release-and-planning-reconciliation.md` | ordinary stable release; produces first live Eggpack B and public 0.4.2→0.4.3 updater evidence |
| api-cli-contract | M007 batch input preservation | closed | `plans/implementation/api-cli-contract/007-batch-input-preservation.md` | review finding 1; local reproduction and preservation tests pass; candidate Check/binding/Assurance passed on `57c39be` |
| api-cli-contract | M008 bounded CLI file reads | closed | `plans/implementation/api-cli-contract/008-bounded-cli-file-reads.md` | review finding 2; bounded-reader and oversize tests pass; candidate Check/binding/Assurance passed on `57c39be` |
| api-cli-contract | M009 CLI JSON contract | closed | `plans/implementation/api-cli-contract/009-cli-json-contract.md` | review findings 3–4; stream hygiene and additive inspection facts pass locally; candidate Check/binding/Assurance passed on `57c39be` |
| api-cli-contract | M010 bounded async consumer integration | closed | `plans/implementation/api-cli-contract/010-bounded-async-integration.md` | review finding 6; consumer-owned bound and cancellation tests pass; candidate Check/binding/Assurance passed on `57c39be` |
| maintenance-quality | M007 configuration assurance | closed | `plans/implementation/maintenance-quality/007-configuration-assurance.md` | review finding 5; local matrix and candidate Assurance run `52260192960` passed on `57c39be` |
| maintenance-quality | M008 code comment minimalism and house-style guard | closed | `plans/implementation/maintenance-quality/008-code-comment-minimalism-and-house-style-guard.md` | comment corpus 6,852 → 2,048 lines (70.11%), guard on required check path; see `plans/closure/maintenance-quality/008-status.md` |
| maintenance-quality | M009 code quality review corrective pass | closed | `plans/implementation/maintenance-quality/009-code-quality-review-corrective-pass.md` | review findings implemented/deferred with rationale; required checks and binding suites pass; see `plans/closure/maintenance-quality/009-status.md` |
| maintenance-quality | M010 deferred code-quality follow-through | closed | `plans/implementation/maintenance-quality/010-deferred-code-quality-follow-through.md` | actionable M009 deferrals implemented; required checks, release rehearsals, and C/Node/Python binding suites pass; see `plans/closure/maintenance-quality/010-status.md` |

## Orchestration follow-up

| Subsystem | Milestone | Status | Plan | Dependencies |
|---|---|---|---|---|
| api-cli-contract | M011 canonical processing orchestration | closed | `plans/implementation/api-cli-contract/011-canonical-processing-orchestration.md` | review finding 7; projection equivalence passes; inline executor benchmark is 6.5% faster than baseline; candidate Check/binding/Assurance passed on `57c39be` |

## Repository-review follow-up coverage

Source-reviewed baseline: `a0c349707aacbad291e523f6b565a65b068df8e6`.
Implementation is present; closure is conditional on the named evidence in the milestone records.
All seven review findings are accounted for:

| Finding | Plan ownership | Planning disposition |
|---|---|---|
| 1. Batch output can overwrite another input | API/CLI M007 | corrective; complete input/destination identity preflight |
| 2. CLI buffers before input-size limits | API/CLI M008 | corrective; image and manifest reads bounded at ingestion |
| 3. JSON plus verbose contaminates stdout | API/CLI M009 | corrective; one JSON document, diagnostics on stderr |
| 4. Inspection JSON omits policy information | API/CLI M009 | additive schema-v1 fields; preserve existing compatibility projection |
| 5. Required CI is narrower than supported configurations | Maintenance Quality M007 | improve non-blocking configuration evidence; gate promotion remains a separate maintainer decision |
| 6. Async wrappers do not impose aggregate admission limits | API/CLI M010 | existing consumer-owned boundary preserved; tested admission/cancellation recipe |
| 7. Overlapping processing entry points repeat setup | API/CLI M011 | private orchestration implementation; closure depends on corrective evidence; byte/pixel split retained |

Implementation followed the planned order: API/CLI M007 → M008 → M009; M010
and Maintenance Quality M007 had no hard dependencies. All six plans are closed
with candidate-specific CI evidence.
Existing maintenance M002 drift linting and all prior closure records retain their
independent disposition. No publication or required-CI expansion is authorized.

## Active closure work

No active closure work.

## Blocked work

| Subsystem | Milestone | Blocker |
|---|---|---|
| release-distribution | M001 real eggfetch-to-eggfetch A→B transition (flat `plans/106-real-eggfetch-to-eggfetch-self-update-closure.md`) | Public 0.4.3 not yet published; ready M004 is the authorized ordinary stable B release. Evidence remains in `plans/106-status.md` until the live transition runs. |
| release-distribution | M002 live second-consumer proof (WP9 first Eggpack-produced B + WP10 shared A→B) | Live 0.4.3 Eggpack publication/update evidence not yet recorded; ready M004 owns that shared release event. |
| stego-library-evolution | M006 keyed carrier placement | ADR-0007 acceptance only. |

## Recently closed work

- Maintenance Quality M003–M005: `plans/closure/maintenance-quality/003-status.md`–`005-status.md`.
- Maintenance Quality M006: `plans/closure/maintenance-quality/006-status.md`.
- Stego Library Evolution M008: `plans/closure/stego-library-evolution/008-status.md`.
- Language Bindings M010: `plans/closure/language-bindings/010-status.md`.
- Language Bindings M011: `plans/closure/language-bindings/011-status.md`; five-target Python wheel and smoke qualification passed in run 44565805002.
- Release Distribution M003: `plans/closure/release-distribution/003-status.md`.
- API/CLI Contract M007–M011: `plans/closure/api-cli-contract/007-status.md`–`011-status.md`; candidate Check, bindings, release drift, and Assurance passed at `57c39be`.
- Maintenance Quality M007: `plans/closure/maintenance-quality/007-status.md`; candidate Assurance matrix passed at `57c39be`.
- Maintenance Quality M008: `plans/closure/maintenance-quality/008-status.md`; comment-style guard, 70.11% reduction, and required checks verified locally.
- Maintenance Quality M009: `plans/closure/maintenance-quality/009-status.md`; review findings implemented or deferred; required checks and C/Node/Python binding suites pass locally.
- Maintenance Quality M010: `plans/closure/maintenance-quality/010-status.md`; deferred M009 items implemented; required checks, updater/installer rehearsals, and C/Node/Python binding suites pass locally.

Older closure evidence remains in `plans/closure/`, subsystem roadmaps, and flat predecessor status records.

## Current implementation evidence

- Maintenance Quality M010 working tree (baseline `04fe047d1c423685eb29b00a67fc3ee2177cf3d5`, uncommitted): two-pass tiled LSB peak auxiliary allocation 0 bytes on a 1 MiB image; behavioral release tests and full updater rehearsal pass; unified namespace-aware XMP extraction; canonical legacy metadata path; long-function splits; benchmark live/peak memory metric; Python binding formatting check. `./scripts/check.sh`, rustdoc, release contract scripts, and all C/Node/Python binding suites pass.
- Maintenance Quality M008–M009 working tree (baseline `04fe047d1c423685eb29b00a67fc3ee2177cf3d5`, uncommitted): `./scripts/check.sh` passes including the comment-style guard (227 files); the Rust comment corpus fell from 6,852 to 2,048 lines (70.11%); C binding 27 Rust tests + 174 native checks, Node 57 Rust + 66 package + typecheck + parity tests, and Python 3 Rust + 83 packaged-wheel pytest tests pass. Deferrals and the pre-existing updater-rehearsal mismatch are recorded in the closure records.
- Candidate implementation is based on
  `a0c349707aacbad291e523f6b565a65b068df8e6`. The final
  `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
  ./scripts/check.sh` passed after the projection executor inlining correction.
  Candidate-specific required Check, binding, release-drift, and Assurance workflows passed on `57c39bec84107696bb517eda52d8d754abe3695e` (PR #5, still draft).
- Combined CLI output-contract and bounded-input integration suites passed (16
  and 3 tests respectively). Async example: 3 tests; async integration: 6 tests;
  executable example passed on a WebP fixture.
- Binding checks: C Rust 27 tests and native C 174 checks plus C++ header syntax;
  Node Rust 56, package 65, typecheck and smoke; Python Rust 2 and packaged wheel
  77 passed, 1 skipped. Full platform/release qualification remains outstanding.
- A paired 30-second Criterion comparison on the baseline and corrected candidate
  measured `metadata_only_request/png/256` at 5.5532 µs and 5.3985 µs median
  (`-6.5432%`, `p < 0.05`; 50 samples per run). This required inlining the shared
  private executor after an initial paired run exposed a statistically significant
  regression. Commands and environment are recorded in M011's closure record.
- Initial minimal-feature tests exposed two baseline seed-discovery assertions;
  baseline reproduced both failures. The assertions now distinguish the production
  and `test-seeds` configurations. Optional-API doctests, including the async module’s parallel example, are now
  feature-gated. Targeted crop tests and minimal/async/async+parallel doctests pass; the full isolated
  matrix passed after those corrections (the async suite and corrected doctests
  ran separately). The CLI minimal row also exposed a keygen test requiring its
  signatures feature; the feature-specific tests were gated and the disabled
  behavior was asserted, after which the CLI minimal row passed. Original logs are under `/workspace/config-logs` and new
  row results under `/workspace/config-final` (environment-local, not durable).

# Maintenance Quality Roadmap

Status: active

Repository baseline reviewed: `3d2388638b0d5ed3fb01b76f9b80b2a3f25746cb`

Long-term references:

- `plans/000-long-term-specification.md#5-release-invariants`
- `plans/003-planning-process.md#10-verification-bar`

Related ADRs:

- `plans/adrs/ADR-0004-verified-self-update.md`
- `plans/adrs/ADR-0005-foreign-language-bindings.md`
- `plans/adrs/ADR-0006-versioned-c-abi.md`

## 1. Purpose and ownership boundary

Owns cross-cutting repository maintenance that is not product capability: workflow
duplication, build/bootstrap consistency, immutable third-party action references,
drift guards, and agent guidance (`AGENTS.md`, `.skills/`, `architecture/` index)
currency. It does not change release authority, supported platforms, public API,
or publication policy.

## 2. Work classification

### Invariants

- Manual-only publication remains unchanged.
- Existing five-target release/binding support matrices remain unchanged unless a
  separate support decision says otherwise.
- Required CI remains `scripts/check.sh`; this roadmap does not silently add a new
  required check.
- Release artifacts and binding smoke tests retain their current evidence meaning.

### Infrastructure

- Shared workflow/bootstrap components.
- Immutable third-party action references.
- Machine-checkable workflow contract inventory.

### Polish

- Smaller workflow files and one source of truth for repeated toolchain/platform setup.

## 3. Non-goals

Carrier/API changes, updater semantics, new release targets, automated publication,
organization-wide GitHub policy changes.

## 4. Current state

M001 is closed. The affected Python/Node/C release workflows now pin third-party
actions to full commit SHAs, and verified Zig 0.14.1 plus cargo-zigbuild 0.23.3 setup
used by the C release flow is centralized in local composite actions. The qualified
`release-c` run recorded 11/11 green jobs, and no publication behavior changed.

`release-binaries.yml` remains intentionally large and was not refactored: its
Eggpack-produced byte/workflow shape is owned by the release-distribution contract, so
M001 stopped rather than obscuring or duplicating that ownership.

An existing remaining item in this workstream is optional M002 workflow-contract/drift
linting. It is proposed, not required for closure, and requires a maintainer decision
before any new check is placed in required CI.

M003 is closed. It restored agent-guidance accuracy after the language-bindings and
carrier-surface work outgrew `AGENTS.md` and `.skills/`: it added a `bindings` skill for
the previously undocumented FFI subsystem, corrected `AGENTS.md`'s CI topology (four more
workflows run on push/PR than the old text claimed), corrected drifted counts, and added a
change-area → deep-dive index. No product code, public API, or CI placement changed.

M004 is closed. Executing the README quickstart — rather than only reading it —
exposed a user-facing CLI bug: every bare relative `-o` output path failed because
`Path::parent()` returns `Some("")` for a bare name, defeating the `unwrap_or_else`
fallback in `check_input_output_disjoint`. The CLI test suite only used absolute
`tempfile` paths, so CI could not see it. Fixed with three regression tests (one
confirmed to fail against the pre-fix code), and the README was restructured
quickstart-first with detail delegated to `docs/`.

M005 is closed. It removed the release-contract temp-state flake that M003 first
reported and M004 re-deferred. The test asserted on the shared system temp
directory, so a concurrently running sibling validator's live `stegoeggo-release-smoke-*`
directory was counted as this test's residue; the racer was proven by per-sibling
pairing, and the pre-fix failure rate was 8/60 at default harness parallelism.
The test now observes a private temp root through `TMPDIR` redirection, which
needed no change to the production validator and left the count assertion intact.
Re-verifying the M004 README by execution produced one example fix and confirmed
the rest, including the preset table.

M006 is closed. The root-workspace dependency audit at baseline
`3d2388638b0d5ed3fb01b76f9b80b2a3f25746cb` identified six vulnerabilities and
four warnings, including a yanked dependency release. The root graph has been
refreshed and the final local audit and required Rust checks pass. Candidate-specific
required GitHub Check passed on PR #3 at candidate SHA
`7f5f6a1363ed78b05266f579467cb772e5fb05f7`. See
`plans/closure/maintenance-quality/006-status.md`. Excluded binding lockfiles and
the PyO3 migration remain separately tracked by language-bindings M011.

M007 is implemented and closed following source review at
`a0c349707aacbad291e523f6b565a65b068df8e6`. It adds isolated production-feature
behavioral evidence and CLI default/minimal coverage to existing non-blocking
assurance. Existing binding push/PR workflows supply independent signals; M007
documents them without making them required. The local matrix and candidate-ref
Assurance run `52260192960` passed on SHA `57c39bec84107696bb517eda52d8d754abe3695e`.
The first Linux ARM attempt encountered a transient updater-test process-launch
race; targeted rerun job `161618420831` passed. Required-gate promotion remains a
separate maintainer decision.

## 5. Target architecture

Keep top-level workflows separate by evidence purpose, but factor repeated step-level
bootstrap into local composite actions/scripts and repeated whole-job mechanics into
same-repository reusable workflows only where the logging/runner model remains clear.

Every external action reference in release/binding workflows is pinned to a verified
full commit SHA with an adjacent human-readable version comment or update record.

## 6. Dependency graph

M001 is closed and remained independent of release-distribution's operational stable-B
blocker; its implementation did not alter release-distribution evidence semantics.

M002 has its M001 precondition satisfied but remains proposed optional polish. No
implementation plan exists, and no workflow-contract lint may be added to required CI
without a maintainer decision.

M006 is a separate dependency-security refresh with no hard dependencies. It owns
only the root workspace graph; excluded binding lockfiles and the PyO3 migration
are tracked in language-bindings M011. M006 does not depend on optional M002 or
change required CI.

M007 has no hard dependencies and is separate from M002 drift linting. Its matrix
extends existing scheduled/manual assurance only. Promotion of binding/platform
checks into required CI remains outside this plan and requires a maintainer decision.

## 7. Milestones

- **M001 — Release/binding workflow consolidation and immutable action pinning.**
  Class: infrastructure.
- **M002 — Workflow contract/drift linting.**
  Class: polish, future; only after M001 closure and maintainer review of whether any
  lint belongs in required CI.
- **M003 — Agent guidance and documentation currency.**
  Class: infrastructure; closed. Keeps `AGENTS.md`, `.skills/`, and the
  `architecture/` index accurate as subsystems are added.
- **M004 — CLI relative-path fix and README quickstart verification.**
  Class: bug fix + documentation; closed. Running the documented quickstart
  exposed a bare-relative-output-path failure in the CLI; fixed with regression
  tests, and the README was restructured quickstart-first.
- **M005 — Release-contract test isolation and README re-verification.**
  Class: bug fix (test isolation) + documentation; closed. The
  `validator_temp_state_is_cleaned` flake on the required gate was diagnosed to
  a shared-temp-directory assertion, fixed by observing a private temp root, and
  proven both race-free and still sensitive to a real leak.
- **M006 — Root workspace dependency security refresh.**
  Class: infrastructure; conditionally closed. The root `Cargo.lock` is refreshed
  and local advisory, updater, and required Rust checks pass without changing
  binding lockfiles or required CI placement. Candidate-specific required GitHub
  CI remains outstanding; see `plans/closure/maintenance-quality/006-status.md`.

- **M007 — Configuration assurance coverage.** Class: infrastructure. Add isolated
  default/individual production-feature tests, the async+parallel interaction, and
  CLI default/minimal tests to non-blocking assurance; document the binding/platform
  evidence boundary. No required-gate or publication changes.

## 8. Cross-cutting requirements

No secrets are added to reusable components. Local composite actions receive explicit
inputs and do not perform publication. Pinned SHAs must be verified against the intended
upstream action release. Cross-platform shell assumptions remain explicit.

## 9. Verification strategy

Syntax validation, manual-dispatch dry/qualification paths where feasible, exact
before/after job matrix comparison, and `./scripts/check.sh`. No publication occurs.

M007 requires exact isolated feature-set commands and a candidate-specific
non-publishing assurance run before accepted closure. All-features success or valid
YAML alone is not configuration evidence. Root default features are empty; avoid
presenting default and no-default as distinct root configurations.

## 10. Risks and decision points

Over-abstraction can make workflow logs harder to diagnose. Prefer repeated step
extraction over hiding target-specific build logic. Reusable workflows are appropriate
for whole jobs; composite actions for repeated steps.

## 11. Completion definition

M001 closed with equivalent matrices/smokes and immutable action references. M002 is
optional future polish and does not gate M006. The roadmap remains active only
for the optional M002 decision. M007 closed after its candidate-specific
Assurance matrix passed on SHA `57c39be`; M006 remains closed after its
candidate-specific required Check passed on SHA `7f5f6a1`.

## 12. Milestone status table

| Milestone | Status | Implementation plan | Closure record | Blockers |
|---|---|---|---|---|
| M001 workflow consolidation/pinning | closed | `plans/archive/implementation/maintenance-quality/001-release-workflow-consolidation.md` | `plans/closure/maintenance-quality/001-status.md` | none |
| M002 drift linting | proposed | none | none | maintainer decision on CI placement (M001 precondition satisfied) |
| M003 agent guidance and doc currency | closed | `plans/archive/implementation/maintenance-quality/003-agent-guidance-and-doc-currency.md` | `plans/closure/maintenance-quality/003-status.md` | none |
| M004 CLI relative-path fix + README verification | closed | `plans/archive/implementation/maintenance-quality/004-cli-relative-path-and-readme-verification.md` | `plans/closure/maintenance-quality/004-status.md` | none |
| M005 release-contract test isolation + README re-verification | closed | `plans/archive/implementation/maintenance-quality/005-release-contract-test-isolation-and-readme-reverification.md` | `plans/closure/maintenance-quality/005-status.md` | none |
| M006 root workspace dependency security refresh | closed | `plans/archive/implementation/maintenance-quality/006-root-workspace-dependency-security-refresh.md` | `plans/closure/maintenance-quality/006-status.md` | required `.github/workflows/ci.yml` Check passed on candidate SHA `7f5f6a1`; excludes binding lockfiles (language-bindings M011) |
| M007 configuration assurance | closed | `plans/implementation/maintenance-quality/007-configuration-assurance.md` | `plans/closure/maintenance-quality/007-status.md` | Assurance run `52260192960` passed on `57c39be`; required-gate changes remain a separate maintainer decision |

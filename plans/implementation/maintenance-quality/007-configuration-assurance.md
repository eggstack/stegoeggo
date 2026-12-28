# Maintenance Quality Milestone 007 — Configuration Assurance Coverage

Status: closed; implementation and candidate CI verified (see closure record)
Repository baseline: `a0c349707aacbad291e523f6b565a65b068df8e6`
Source roadmap: `plans/subsystems/maintenance-quality-roadmap.md#7-milestones`
Long-term requirements: `plans/000-long-term-specification.md#5-release-invariants`; `plans/003-planning-process.md#10-verification-bar`
Applicable ADRs: `plans/adrs/ADR-0005-foreign-language-bindings.md`; `plans/adrs/ADR-0006-versioned-c-abi.md`
Primary class: infrastructure

Implementation is integrated. The closure record contains the local configuration
matrix and the candidate-ref GitHub Assurance workflow results.

## 1. Objective

Increase evidence for supported default/individual feature combinations and make
binding/platform qualification requirements explicit. Addresses review finding 5
(medium priority) without changing required merge gates.


## 2. Why this milestone is ready

No hard dependencies. Existing assurance.yml already owns non-blocking scheduled/
manual checks. Maintenance M002 is separate optional workflow-drift linting; this
milestone neither implements it nor depends on it. Required CI changes remain a
separate maintainer decision, not implicit authorization from this plan.


## 3. Current implementation evidence

scripts/check.sh tests the workspace with all features and compiles root minimal
features. Root default features are empty, so default and --no-default-features are
the same configuration. Bindings are excluded from that workspace and already have
path-filtered push/PR checks. assurance.yml checks MSRV/platforms on schedule/manual
and tests root all-features unit tests, leaving individual-feature behavior mostly
unexercised. Do not describe the existing binding checks as absent.


## 4. Invariants that must not regress

One required Check job and scripts/check.sh stay unchanged. Keep scheduled/manual
assurance semantics, bindings outside the root workspace, supported platforms/MSRV,
feature defaults, and manual-only publication. No secrets, branch-protection changes,
new binding implementations or automated release behavior.


## 5. Scope (in / explicitly out)

In: extend existing non-blocking assurance with isolated library feature test jobs,
CLI default/no-default feature coverage, and a documented qualification matrix.
Out: required binding checks, required platform checks, a Cartesian power set of all
features, new workflow-drift linting, or modifying generated release workflows.


## 6. Required production changes

Use separate Cargo invocations/jobs so feature unification cannot mask missing deps.
On stable Linux test root with no defaults, then each production feature individually:
async, parallel, signatures, detached-manifest, iscc, conformance and webp. Add the
async+parallel interaction. Test CLI default and no-default configurations. Exclude
test-only fuzz/test-seeds from the production feature matrix; retain existing
all-features coverage and platform/MSRV jobs. Use --locked. Document the independent
C/Node/Python PR checks and mandatory release qualification versus non-blocking
scheduled evidence. Record a future maintainer decision on gates; do not enact it.


## 7. Ordered work packages (intent, changes, acceptance evidence)

1. Inventory actual Cargo features/workflows; design a minimal isolated matrix and
   validate commands locally for each row, recording configuration-specific failures.
2. Extend assurance.yml only, with bounded job timeouts, read-only permissions and
   cancellation; preserve platform/MSRV jobs and schedule/manual triggers.
3. Update guidance/support evidence mapping and run one non-publishing manual
   candidate-specific assurance dispatch when authorized/available. Record any rows
   blocked by environment/toolchains instead of asserting coverage.


## 8. Failure, cancellation, restart, contention semantics

A red matrix row is failed evidence, not permission to turn off that feature/test.
Record failures by exact feature set/toolchain/runner. Cancel superseded runs without
publishing. No change to merge blocking, required checks, branch protection or
release permissions. Reruns must use the candidate SHA, not unrelated main.


## 9. Compatibility and migration

No public API/support promises change. This adds test evidence, not a new capability
or certification. Existing bindings remain independent signals; making them required
needs an explicit maintainer decision and a path-filter/required-check design that
does not strand unrelated PRs waiting on skipped workflows.


## 10. Required tests

Demonstrate default/no-default root tests, each production feature in isolation,
async+parallel tests, CLI default/no-default tests, unchanged trigger/permission/job
contract, and no publication steps. Validate on stable locally; existing MSRV and
platform rows require their own runs before support evidence is claimed.


## 11. Required verification commands

```bash
cargo test -p stegoeggo --locked --no-default-features
for feature in async parallel signatures detached-manifest iscc conformance webp; do
    cargo test -p stegoeggo --locked --no-default-features --features "$feature"
done
cargo test -p stegoeggo --locked --no-default-features --features async,parallel
cargo test -p stegoeggo-cli --locked
cargo test -p stegoeggo-cli --locked --no-default-features
./scripts/check.sh
```
After implementation, dispatch assurance.yml at the candidate ref through an
available authorized GitHub client. Save its run URL/SHA and row results; unrun
remote qualification stays explicitly outstanding.


## 12. Documentation updates

Update architecture/tooling.md after loading its review skill; update AGENTS.md's
CI description and SUPPORT.md only as warranted by executed evidence. Maintain
maintenance-quality roadmap/registry and create
`plans/closure/maintenance-quality/007-status.md`.


## 13. Acceptance criteria (externally observable)

Isolated production-feature behavior and CLI configurations run in existing
non-blocking assurance. Candidate-specific matrix evidence is recorded and required
CI/publication contracts are unchanged. No "all configurations pass" claim without
results; no closure based solely on YAML validity.


## 14. Stop conditions (report rather than improvise)

Stop if necessary fixes exceed a small workflow/test-enablement corrective, require
new support promises, touch public APIs/binding contracts, or expand required gates.
Register separately scoped corrections for genuine configuration defects; do not
weaken tests or silently close with failing rows.


## 15. Closure evidence required

Record feature/workflow inventory, exact local commands/results, candidate run URL,
SHA/toolchain/runner and each matrix outcome, unchanged required-gate diff, relevant
support claims, outstanding gate-policy decision and accepted closure record.


## 16. Handoff notes

This plan supplies missing evidence while respecting canonical CI policy. Promotion
of optional checks to required remains deferred; no approval question blocks writing
or registering this plan. Do not fold M002 drift linting into this milestone.

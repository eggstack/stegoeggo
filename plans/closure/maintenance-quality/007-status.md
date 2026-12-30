# Maintenance Quality Milestone 007 — Closure Status

Status: closed
Source implementation plan: `plans/implementation/maintenance-quality/007-configuration-assurance.md`
Source subsystem roadmap: `plans/subsystems/maintenance-quality-roadmap.md`
Repository baseline reviewed: `a0c349707aacbad291e523f6b565a65b068df8e6`
Implementation commit: `be7c1018be720de0fa825137fda96019de3cf8a2`; Assurance runner correction: `57c39bec84107696bb517eda52d8d754abe3695e` (PR #5, draft; unmerged).

## 1. Executive finding

Configuration assurance is implemented. Its local matrix and candidate-ref GitHub Assurance workflow passed; the required CI gate remains unchanged.

## 2. Requirement-to-evidence matrix

The existing scheduled/manual, non-blocking workflow now tests isolated library
features, CLI default/minimal, MSRV, and macOS aarch64, Windows x86_64, and Linux
aarch64. Required `ci.yml` remains unchanged.

## 3. Production implementation evidence

`.github/workflows/assurance.yml` adds a nine-row isolated library feature matrix
(minimal, async, parallel, signatures, detached-manifest, iscc, conformance, webp,
async+parallel), a two-row CLI matrix, MSRV compile/tests and three platform jobs.

## 4. Verification executed

`CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
./scripts/check.sh` passed. All nine isolated library rows, both CLI rows, and the
MSRV compile/test equivalents passed locally; the async suite and corrected
feature-gated doctests were run separately. Candidate PR checks on SHA
`57c39bec84107696bb517eda52d8d754abe3695e` all passed: required Check
`52260193882`; C binding `52260193989`; Node binding `52260193874` including
Node 22/24/26 smoke; Python binding `52260193843`; and Eggpack drift + contract
`52260193789`. Assurance run `52260192960` passed its full matrix after the
targeted Linux ARM rerun (job `161618420831`, attempt 2).

The Assurance matrix passed MSRV 1.89, library features minimal, async, parallel,
signatures, detached-manifest, iscc, conformance, webp and async+parallel; CLI
default/minimal; and Linux aarch64, macOS aarch64 (`macos-15`), and Windows x86_64.

## 5. Invariant review

Assurance adds evidence only. The required check in `ci.yml` is not widened, and
workflow publication behavior is unchanged.

## 6. Failure and recovery review

Each matrix row runs separately with `fail-fast: false`; platform or feature
failures remain visible as individual jobs and do not silently suppress other rows.

## 7. Migration and compatibility review

No release, support claim, branch protection or required-gate policy changes were
made. The new workflow is manual/weekly evidence and cannot gate merges.

## 8. Security review

This change neither expands supported features nor claims full platform release
qualification. The matrix provides compile/test evidence for the named rows only.

## 9. Documentation and operations

CI topology and toolchain guidance were updated. PR #5 is draft; no merge, release,
publication or required-gate change was made.

## 10. Unresolved findings

No unresolved findings remain within this milestone. The first Linux ARM Assurance
attempt hit `Text file busy` while an updater test launched its temporary candidate
binary; targeted rerun job `161618420831` passed with no source change. Required-gate
promotion remains a separate maintainer decision.

## 11. Roadmap disposition

M007 is closed with non-blocking candidate-ref assurance evidence. The required
`ci.yml` gate, release policy, support claims, and publication behavior are unchanged.

## 12. Registry updates

`plans/registry.md` and the Maintenance Quality roadmap now record M007 as closed.
PR #5 remains draft and unmerged; no release or publication occurred.

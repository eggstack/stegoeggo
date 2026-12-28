# Api Cli Contract Milestone 011 — Closure Status

Status: closed
Source implementation plan: `plans/implementation/api-cli-contract/011-canonical-processing-orchestration.md`
Source subsystem roadmap: `plans/subsystems/api-cli-contract-roadmap.md`
Repository baseline reviewed: `a0c349707aacbad291e523f6b565a65b068df8e6`
Implementation commit: `be7c1018be720de0fa825137fda96019de3cf8a2`; Assurance runner correction: `57c39bec84107696bb517eda52d8d754abe3695e` (PR #5, draft; unmerged).

## 1. Executive finding

Canonical processing orchestration is implemented, equivalence tests pass, and the corrected paired metadata-only benchmark improved over baseline. Candidate-specific GitHub checks and the complete Assurance matrix passed at the unmerged PR #5 SHA.

## 2. Requirement-to-evidence matrix

A private shared executor centralizes validation and pipeline execution; the report
projection keeps report-only collection. Cross-format, degradation and error-
precedence tests pass. C, Node and Python compatibility checks pass locally.

## 3. Production implementation evidence

`src/lib.rs::execute_request_bytes` shares input validation, plan resolution, legal
metadata validation, resource observer setup and pipeline execution. It is private
and `#[inline]`, so bytes-only/warnings projections optimize out unused result state.

## 4. Verification executed

`CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
./scripts/check.sh` passed; `request_aux_convergence` passed 27/27. C binding Rust
tests passed 27/27 and native C consumer checks 174/174 plus C++ header syntax;
Node Rust tests passed 56/56, package tests 65/65, typecheck and smoke passed;
Python Rust tests passed 2/2 and packaged wheel tests 77 passed, 1 skipped.

Criterion on Linux x86_64, Xeon Platinum 8573C, Rust 1.101.0, 50 samples and
30-second measurement per version: baseline median 5.5532 µs; corrected candidate
median 5.3985 µs (`-6.5432%`, `p < 0.05`). The first un-inlined helper measured
7.4973 µs and regressed; `#[inline]` removed that regression. Candidate PR checks on SHA
`57c39bec84107696bb517eda52d8d754abe3695e` all passed: required Check
`52260193882`; C binding `52260193989`; Node binding `52260193874` including
Node 22/24/26 smoke; Python binding `52260193843`; and Eggpack drift + contract
`52260193789`. Assurance run `52260192960` passed its full matrix after the
targeted Linux ARM rerun (job `161618420831`, attempt 2). Assurance covered MSRV 1.89, all nine isolated library feature rows, both CLI
feature rows, Linux aarch64, macOS aarch64 (`macos-15`), and Windows x86_64.

The paired runs used Criterion's `metadata_only_request/png/256` filter,
`--warm-up-time 10 --measurement-time 30`, the same target directory, and
`CARGO_PROFILE_BENCH_LTO=false CARGO_PROFILE_BENCH_CODEGEN_UNITS=16`. Baseline
`a0c349707aacbad291e523f6b565a65b068df8e6` saved `m011-baseline`; candidate
`be7c1018be720de0fa825137fda96019de3cf8a2` used `--baseline m011-baseline`.

```bash
CARGO_TARGET_DIR=/workspace/stegoeggo/target CARGO_PROFILE_BENCH_LTO=false CARGO_PROFILE_BENCH_CODEGEN_UNITS=16 cargo bench --manifest-path /workspace/stego-bench-base/Cargo.toml -p stegoeggo --bench bench -- --noplot metadata_only_request/png/256 --warm-up-time 10 --measurement-time 30 --save-baseline m011-baseline
CARGO_TARGET_DIR=/workspace/stegoeggo/target CARGO_PROFILE_BENCH_LTO=false CARGO_PROFILE_BENCH_CODEGEN_UNITS=16 cargo bench --manifest-path /workspace/stegoeggo/Cargo.toml -p stegoeggo --bench bench -- --noplot metadata_only_request/png/256 --warm-up-time 10 --measurement-time 30 --baseline m011-baseline
```

## 5. Invariant review

Public request signatures, byte/pixel semantics, error precedence and warning
projections are unchanged. Report-only metadata and resource finalization remain
inside the report projection.

## 6. Failure and recovery review

Invalid input, unsupported format and request-validation errors preserve their
existing precedence. No new retries, locks, cached plans or hidden state were added.

## 7. Migration and compatibility review

No public or legacy API was removed. The three byte-processing projections continue
to return the same public output types and results.

## 8. Security review

No carrier, cryptographic, verification or binding ABI code changed. Benchmark
evidence is specific to this Linux runner and metadata-only PNG workload.

## 9. Documentation and operations

Pipeline/API documentation was updated. PR #5 is draft; no merge, release,
publication, or branch-protection change was made.

## 10. Unresolved findings

No unresolved findings remain within this milestone. The first Linux ARM Assurance
attempt hit `Text file busy` while an updater test launched its temporary candidate
binary; targeted rerun job `161618420831` passed with no source change. The paired
benchmark supports the selected metadata-only PNG workload only; broader performance
claims are not made.

## 11. Roadmap disposition

Close this milestone against the candidate SHA and successful local and GitHub
evidence above. Assurance remains non-blocking; this closure does not promote a
new required gate or broaden release qualification.

## 12. Registry updates

`plans/registry.md` and the API/CLI roadmap now record this milestone as closed.
PR #5 remains draft and unmerged; no release or publication occurred.

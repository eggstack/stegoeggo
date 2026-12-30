# Api Cli Contract Milestone 008 — Closure Status

Status: closed
Source implementation plan: `plans/implementation/api-cli-contract/008-bounded-cli-file-reads.md`
Source subsystem roadmap: `plans/subsystems/api-cli-contract-roadmap.md`
Repository baseline reviewed: `a0c349707aacbad291e523f6b565a65b068df8e6`
Implementation commit: `be7c1018be720de0fa825137fda96019de3cf8a2`; Assurance runner correction: `57c39bec84107696bb517eda52d8d754abe3695e` (PR #5, draft; unmerged).

## 1. Executive finding

Bounded CLI reads are implemented and locally verified. Candidate-specific GitHub checks and the complete Assurance matrix passed at the unmerged PR #5 SHA.

## 2. Requirement-to-evidence matrix

Images and detached-manifest inputs use incremental limit-plus-one reads before
buffering. The bounded-reader unit tests passed 3/3, including a never-ending
reader, and CLI oversize integration tests passed 3/3.

## 3. Production implementation evidence

`stegoeggo-cli/src/bounded_read.rs` enforces each configured maximum while reading;
protect, inspect, verify and manifest image/JSON routes use it before parsing.

## 4. Verification executed

`CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
./scripts/check.sh` passed on the final implementation tree. Bounded-reader unit
tests passed 3/3; `stegoeggo-cli --all-features --test bounded_input` passed 3/3. Candidate PR checks on SHA
`57c39bec84107696bb517eda52d8d754abe3695e` all passed: required Check
`52260193882`; C binding `52260193989`; Node binding `52260193874` including
Node 22/24/26 smoke; Python binding `52260193843`; and Eggpack drift + contract
`52260193789`. Assurance run `52260192960` passed its full matrix after the
targeted Linux ARM rerun (job `161618420831`, attempt 2).

Assurance covered MSRV 1.89, all nine isolated library feature rows, both CLI
feature rows, Linux aarch64, macOS aarch64 (`macos-15`), and Windows x86_64.

## 5. Invariant review

The reader consumes at most `limit + 1` bytes to distinguish an exact-limit input
from an oversized one. Existing parser and operation-level limits remain in force.

## 6. Failure and recovery review

Oversize inputs return an error before image or manifest processing. Each route
keeps its existing error classification and exits without creating output.

## 7. Migration and compatibility review

No public library API or accepted input format was removed. The CLI now rejects
oversize data during ingestion instead of after full buffering.

## 8. Security review

Input byte consumption is bounded. This does not bound decoded pixel memory or total
process RSS; image dimensions and existing resource limits address those separate
costs. Updater downloads and key-file paths remain outside this plan.

## 9. Documentation and operations

CLI/resource-limit guidance was updated. PR #5 is draft; no merge, release,
publication, or branch-protection change was made.

## 10. Unresolved findings

No unresolved findings remain within this milestone. The first Linux ARM Assurance
attempt hit `Text file busy` while an updater test launched its temporary candidate
binary; targeted rerun job `161618420831` passed with no source change.

## 11. Roadmap disposition

Close this milestone against the candidate SHA and successful local and GitHub
evidence above. Assurance remains non-blocking; this closure does not promote a
new required gate or broaden release qualification.

## 12. Registry updates

`plans/registry.md` and the subsystem roadmaps now record this milestone as closed.
PR #5 remains draft and unmerged; no release or publication occurred.

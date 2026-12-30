# Api Cli Contract Milestone 010 — Closure Status

Status: closed
Source implementation plan: `plans/implementation/api-cli-contract/010-bounded-async-integration.md`
Source subsystem roadmap: `plans/subsystems/api-cli-contract-roadmap.md`
Repository baseline reviewed: `a0c349707aacbad291e523f6b565a65b068df8e6`
Implementation commit: `be7c1018be720de0fa825137fda96019de3cf8a2`; Assurance runner correction: `57c39bec84107696bb517eda52d8d754abe3695e` (PR #5, draft; unmerged).

## 1. Executive finding

The bounded consumer integration is implemented and locally verified. Candidate-specific GitHub checks and the complete Assurance matrix passed at the unmerged PR #5 SHA.

## 2. Requirement-to-evidence matrix

The example acquires a semaphore permit before reading and moves the owned permit
into the blocking worker. Example tests passed 3/3; async integration tests passed
6/6 in the dedicated feature run; the example compiled and processed a WebP fixture.

## 3. Production implementation evidence

`examples/bounded_async_integration.rs` demonstrates admission before buffering,
blocking-worker execution, and permit lifetime through worker completion. No new
library executor or global scheduler was added.

## 4. Verification executed

`CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
./scripts/check.sh` passed on the final implementation tree. Dedicated example
tests passed 3/3, the async integration suite passed 6/6, and the example processed
a WebP fixture. Candidate PR checks on SHA
`57c39bec84107696bb517eda52d8d754abe3695e` all passed: required Check
`52260193882`; C binding `52260193989`; Node binding `52260193874` including
Node 22/24/26 smoke; Python binding `52260193843`; and Eggpack drift + contract
`52260193789`. Assurance run `52260192960` passed its full matrix after the
targeted Linux ARM rerun (job `161618420831`, attempt 2).

Assurance covered MSRV 1.89, all nine isolated library feature rows, both CLI
feature rows, Linux aarch64, macOS aarch64 (`macos-15`), and Windows x86_64.

## 5. Invariant review

The example uses the existing async wrapper and standard Tokio semaphore APIs.
It does not change public APIs or promise a library-wide admission limit.

## 6. Failure and recovery review

Cancellation while awaiting a worker does not release that worker's owned permit.
If the request future is cancelled before spawning work, the local permit drops
normally. Worker completion releases the moved permit.

## 7. Migration and compatibility review

No public async API, cancellation behavior, or legacy wrapper changed. The sample
is an integration recipe for consumer-owned concurrency.

## 8. Security review

Semaphore admission bounds concurrent work only for consumers using this pattern.
It is not a body-size or process-memory bound; consumers must impose their own
request-body and image limits.

## 9. Documentation and operations

Async API guidance and the compiling example are included. PR #5 is draft; no
merge, release, publication, or branch-protection change was made.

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

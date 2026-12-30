# Api Cli Contract Milestone 007 — Closure Status

Status: closed
Source implementation plan: `plans/implementation/api-cli-contract/007-batch-input-preservation.md`
Source subsystem roadmap: `plans/subsystems/api-cli-contract-roadmap.md`
Repository baseline reviewed: `a0c349707aacbad291e523f6b565a65b068df8e6`
Implementation commit: `be7c1018be720de0fa825137fda96019de3cf8a2`; Assurance runner correction: `57c39bec84107696bb517eda52d8d754abe3695e` (PR #5, draft; unmerged).

## 1. Executive finding

Batch input preservation is implemented, its regression checks pass, and candidate-specific GitHub verification is green at the unmerged PR #5 SHA.

## 2. Requirement-to-evidence matrix

Batch preflight resolves destinations and input identities before dispatch; Unix
device/inode checks cover hard links. `cli_output_contracts` passed 17/17, including
serial and parallel collisions, and the alias unit tests passed in the required check.

## 3. Production implementation evidence

`stegoeggo-cli/src/protect.rs` builds the complete batch output plan and checks
canonical paths plus Unix device/inode aliases before worker dispatch. The baseline
executable reproduced the overwrite with exit 0: the second input
SHA-256 changed from `967d64f0f29003a85e4906e299f377cfdc7575fa915a0fd7a56ead9e38a89146`
to `8d620db936f5dcc32c6bd668b635c558c53392b5512be61d5cabf8cfb2ac7756`. The
integrated CLI returned exit 2 and preserved the original hash.

## 4. Verification executed

`CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
./scripts/check.sh` passed on the final implementation tree. The CLI output-contract
suite passed 17/17, including serial and parallel collision cases. Candidate PR checks on SHA
`57c39bec84107696bb517eda52d8d754abe3695e` all passed: required Check
`52260193882`; C binding `52260193989`; Node binding `52260193874` including
Node 22/24/26 smoke; Python binding `52260193843`; and Eggpack drift + contract
`52260193789`. Assurance run `52260192960` passed its full matrix after the
targeted Linux ARM rerun (job `161618420831`, attempt 2).

The Assurance run covered MSRV 1.89, all nine isolated library feature rows, both
CLI feature rows, Linux aarch64, macOS aarch64 (`macos-15`), and Windows x86_64.

## 5. Invariant review

Preflight rejects the whole colliding batch before writes. Non-colliding batch
processing and partial per-file errors retain their previous behavior.

## 6. Failure and recovery review

Preflight reports a collision before any worker writes. Per-file failures after a
valid preflight retain existing partial-success semantics.

## 7. Migration and compatibility review

No public API or CLI option was removed. The existing output naming contract is
unchanged for non-colliding inputs.

## 8. Security review

Preflight detects canonical aliases and Unix hard links. It does not provide an
atomic filesystem transaction against hostile concurrent path replacement. No
marker or authentication algorithm changed.

## 9. Documentation and operations

CLI and architecture guidance was updated. PR #5 is draft; no merge, release,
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

# Api Cli Contract Milestone 009 — Closure Status

Status: closed
Source implementation plan: `plans/implementation/api-cli-contract/009-cli-json-contract.md`
Source subsystem roadmap: `plans/subsystems/api-cli-contract-roadmap.md`
Repository baseline reviewed: `a0c349707aacbad291e523f6b565a65b068df8e6`
Implementation commit: `be7c1018be720de0fa825137fda96019de3cf8a2`; Assurance runner correction: `57c39bec84107696bb517eda52d8d754abe3695e` (PR #5, draft; unmerged).

## 1. Executive finding

CLI JSON behavior is implemented and locally verified. Candidate-specific GitHub checks and the complete Assurance matrix passed at the unmerged PR #5 SHA.

## 2. Requirement-to-evidence matrix

JSON stdout stays one document with verbose enabled; dry-run and runtime errors
have structured envelopes. Inspection adds policy, rights, and conflict fields.
The CLI output-contract suite passed 17/17, including single/batch, verbose,
dry-run, error and canonical/legacy conflict cases.

## 3. Production implementation evidence

`stegoeggo-cli/src/output.rs`, `main.rs` and `verify.rs` keep diagnostics off JSON
stdout, represent errors as JSON, and add inspected policy and rights facts to the
existing schema-v1 projection. `emit_json` propagates writer errors.

## 4. Verification executed

`CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
./scripts/check.sh` passed on the final implementation tree. The output-contract
suite passed 17/17. Candidate PR checks on SHA
`57c39bec84107696bb517eda52d8d754abe3695e` all passed: required Check
`52260193882`; C binding `52260193989`; Node binding `52260193874` including
Node 22/24/26 smoke; Python binding `52260193843`; and Eggpack drift + contract
`52260193789`. Assurance run `52260192960` passed its full matrix after the
targeted Linux ARM rerun (job `161618420831`, attempt 2).

Assurance covered MSRV 1.89, all nine isolated library feature rows, both CLI
feature rows, Linux aarch64, macOS aarch64 (`macos-15`), and Windows x86_64.

## 5. Invariant review

Existing schema-v1 field names and meanings remain unchanged; new inspection fields
are additive. JSON errors and dry-run responses follow the same single-document rule.

## 6. Failure and recovery review

Errors before inspection use the documented generic error envelope because no
inspection result exists yet. A failed JSON write returns an error rather than
panicking.

## 7. Migration and compatibility review

No prior JSON field is renamed or retyped. Existing consumers can ignore new
fields while the schema version remains 1.

## 8. Security review

The change does not alter verification semantics, marker handling, or authentication.
It prevents CLI text diagnostics from corrupting machine-readable stdout.

## 9. Documentation and operations

CLI JSON behavior is documented. PR #5 is draft; no merge, release, publication,
or branch-protection change was made.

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

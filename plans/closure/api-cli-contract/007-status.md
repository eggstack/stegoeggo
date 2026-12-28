# Api Cli Contract Milestone 007 — Closure Status

Status: conditionally closed
Source implementation plan: `plans/implementation/api-cli-contract/007-batch-input-preservation.md`
Source subsystem roadmap: `plans/subsystems/api-cli-contract-roadmap.md`
Repository baseline reviewed: `a0c349707aacbad291e523f6b565a65b068df8e6`
Implementation commits: uncommitted integrated working tree; isolated contributions were reviewed and applied locally.

## 1. Executive finding

Batch input preservation is implemented in the working tree. Closure remains conditional on the
explicit evidence listed in section 10.

## 2. Requirement-to-evidence matrix

Batch preflight resolves destinations and input identities before dispatch; Unix device/inode checks cover hard links.

CLI output-contract batch collision tests passed for sequential and parallel workers; alias unit tests passed in the required check.

## 3. Production implementation evidence

Inspect the working-tree diff against the baseline and the source plan for exact
scope. The implementation retains the canonical request and byte-path contracts.

The baseline executable reproduced the overwrite with exit 0: the second input
SHA-256 changed from `967d64f0f29003a85e4906e299f377cfdc7575fa915a0fd7a56ead9e38a89146`
to `8d620db936f5dcc32c6bd668b635c558c53392b5512be61d5cabf8cfb2ac7756`. The
integrated CLI returned exit 2 and preserved the original hash.

## 4. Verification executed

`CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
./scripts/check.sh` passed on the integrated tree after the feature-specific test
and documentation corrections. CLI output-contract batch collision tests passed for sequential and parallel workers; alias unit tests passed in the required check. Environment-local logs are under
`/workspace`; these are not durable repository artifacts.

## 5. Invariant review

The implementation preserves the public request API, byte/pixel distinction,
exit-code classes and existing JSON v1 fields. Feature assurance remains
non-blocking and publication remains manual.

## 6. Failure and recovery review

Per-file errors and the existing batch partial-success behavior remain explicit;
preflight collisions reject the batch before output. Async admission stays owned
by the worker after caller cancellation. Refer to the source plan for boundaries.

## 7. Migration and compatibility review

No legacy API was removed. Additive JSON fields preserve existing field names and
meanings. The crop tests now reflect feature-gated seed discovery; production
seed search was not expanded.

## 8. Security review

Bounded file ingestion limits bytes consumed; it does not bound decoded memory.
Preflight is not a guarantee against hostile concurrent path mutation. No marker
or authentication algorithm was changed.

## 9. Documentation and operations

Relevant CLI, Rust API, format, architecture and CI guidance was updated. No
remote publication, branch-protection change, or GitHub workflow dispatch occurred.

## 10. Unresolved findings

A candidate commit is not recorded.

## 11. Roadmap disposition

Keep this milestone conditionally closed until the named evidence is accepted;
this record must not imply downstream platform qualification.

## 12. Registry updates

`plans/registry.md` records the current implementation evidence and pending work.

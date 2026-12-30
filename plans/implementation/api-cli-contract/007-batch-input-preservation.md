# Api Cli Contract Milestone 007 — Batch Input Preservation

Status: closed; implementation and candidate CI verified (see closure record)
Repository baseline: `a0c349707aacbad291e523f6b565a65b068df8e6`
Source roadmap: `plans/subsystems/api-cli-contract-roadmap.md#7-milestones`
Long-term requirements: `plans/000-long-term-specification.md#4-cli-invariants`; `plans/002-long-term-roadmap.md#phase-3--apicli-consolidation`
Applicable ADRs: `plans/adrs/ADR-0001-canonical-protection-request.md`; `plans/adrs/ADR-0003-byte-vs-pixel-paths.md`
Primary class: invariant

Implementation is integrated. The closure record contains runtime reproduction,
test and candidate-specific workflow evidence; platform limits remain explicit.

## 1. Objective

Prevent any output in a protect batch from replacing any selected input,
independent of worker count or input spelling. Addresses review finding 1 (high priority).


## 2. Why this milestone is ready

No hard dependencies. This is a corrective to the existing same-file protection,
not a new overwrite policy. Original API/CLI milestones M1–M6 remain closed.


## 3. Current implementation evidence

`stegoeggo-cli/src/main.rs` resolves parallel destinations up front but resolves
sequential destinations during processing. Both eventually call
`protect::check_input_output_disjoint` for only the current input/output pair.
`protect::write_atomic` persists over an existing destination. A directory containing
`photo.png` and `photo_protected.png`, with output in that directory, exposes a
cross-input collision. This is a source-derived scenario; WP1 must reproduce it.


## 4. Invariants that must not regress

- Every selected input remains byte-for-byte unchanged on rejection.
- Bare relative output names, existing-directory detection, magic-byte format detection,
  deterministic naming, duplicate stems, and atomic per-file writes keep working.
- Root positional compatibility syntax routes through the same protection logic.
- No change to payload, metadata, policy, authentication, or exit-code meanings.


## 5. Scope (in / explicitly out)

In: batch destination preflight and input identity checks for sequential and parallel
protect. Out: a new `--overwrite` flag, changing replacement of non-input outputs,
recursive discovery, whole-batch rollback, and filesystem sandboxing.


## 6. Required production changes

Build one deterministic list of input/destination pairs before dispatch or writing.
Validate unique destination identities and compare every destination against the
complete selected input set using canonical paths and existing same-file identity
checks (including Unix device/inode aliases). Resolve missing destinations through
their canonical existing ancestor; do not create output trees before collision
validation. Reject collisions as configuration errors (exit 2), naming both paths.
Both worker modes consume the same validated list; retain the final per-file check.


## 7. Ordered work packages (intent, changes, acceptance evidence)

1. Reproduce the same-directory collision with distinguishable input bytes; show the
   regression test fails on the baseline and record which original is replaced.
2. Introduce a private batch plan/preflight, reused by jobs=1 and jobs>1. Assert a
   detected collision causes zero protected outputs and zero changed inputs.
3. Cover aliases, duplicate inputs/stems, missing output directories and healthy
   batches, then run CLI regressions. Keep any helper private to the CLI.


## 8. Failure, cancellation, restart, contention semantics

A preflight collision fails the entire batch before any output write. Later I/O or
processing failures retain existing partial-success behavior; no all-or-nothing batch
transaction is promised. Re-running collision rejection changes nothing. Filesystem
identity can change externally after preflight; retain the final check and document
that hostile concurrent directory mutation is outside this corrective's guarantee.


## 9. Compatibility and migration

Rejecting a cross-input overwrite is a data-preservation correction. Preserve naming
and replacement behavior for destinations that are not selected inputs. A safer
default for all existing outputs requires a separate compatibility decision.


## 10. Required tests

Use `stegoeggo-cli/tests/cli_output_contracts.rs`: same-directory directory input;
explicit multiple inputs; jobs 1 and 2; relative/absolute aliases; Unix symlinks and
hard links; duplicate input spellings; same stem in distinct directories; missing
output parent; safe separate output directory. Check bytes of every input and
absence of partial outputs after preflight failure. Avoid process-global cwd changes.


## 11. Required verification commands

```bash
cargo test -p stegoeggo-cli --test cli_output_contracts
cargo test -p stegoeggo-cli --test cli
./scripts/check.sh
```


## 12. Documentation updates

Update `docs/cli-usage.md` batch collision behavior and, after loading the architecture
review skill, `architecture/cli.md`. Update this roadmap/registry at implementation
closure; create `plans/closure/api-cli-contract/007-status.md`.


## 13. Acceptance criteria (externally observable)

The reproduction fails with exit 2 and preserves all inputs with both worker modes;
safe batches retain existing outputs/naming. All targeted checks and required checks
pass. No new overwrite flag or unrelated CLI behavior is introduced.


## 14. Stop conditions (report rather than improvise)

Stop if correctness needs removing 0.x aliases, changing default non-input overwrite
behavior, broadening into platform-specific hostile-race containment, or changing
library semantics. Report unsupported alias detection on a platform explicitly.


## 15. Closure evidence required

Record baseline and candidate SHAs, exact reproduction, before/after input digests,
worker/alias matrix with platform skips justified, commands/results, compatibility
impact, and accepted closure record; update roadmap and registry together.


## 16. Handoff notes

The batch preflight is implemented before worker dispatch. See the closure record for
the reproduced overwrite, preserved input digest, and candidate verification.

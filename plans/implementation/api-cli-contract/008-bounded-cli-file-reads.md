# Api Cli Contract Milestone 008 — Bounded CLI File Reads

Status: closed; implementation and candidate CI verified (see closure record)
Repository baseline: `a0c349707aacbad291e523f6b565a65b068df8e6`
Source roadmap: `plans/subsystems/api-cli-contract-roadmap.md#7-milestones`
Long-term requirements: `plans/000-long-term-specification.md#4-cli-invariants`; `plans/002-long-term-roadmap.md#phase-3--apicli-consolidation`; `plans/000-long-term-specification.md#2-canonical-api-invariants`; `plans/000-long-term-specification.md#3-execution-invariants`
Applicable ADRs: `plans/adrs/ADR-0001-canonical-protection-request.md`; `plans/adrs/ADR-0003-byte-vs-pixel-paths.md`
Primary class: invariant

Implementation is integrated. The closure record contains bounded-reader tests,
oversize CLI behavior, and candidate-specific workflow evidence.

## 1. Objective

Enforce image input-size bounds while the CLI reads files, before allocating an
unbounded buffer. Addresses review finding 2 (high priority).


## 2. Why this milestone is ready

No hard dependency; coordinate edits to main/protect with M007 and implement in
separate commits. Existing ResourceLimits supply the limits; no new public library
limit or CLI size flag is needed.


## 3. Current implementation evidence

`main.rs` reads complete images in single/sequential/parallel protect paths;
`protect::process_single_file` and `verify::run_report` also use `fs::read`.
`manifest::run_verify_manifest` reads image and manifest bytes before bounded parsing.
`ResourceLimits::default().max_input_bytes()` is 100 MiB; the library checks length
after the caller already owns the allocation. Small magic-prefix discovery is already
bounded and should stay that way.


## 4. Invariants that must not regress

Keep request-specific limits where available; use default ResourceLimits for inspect,
verify, and manifest inputs. Preserve I/O versus size/config/integrity error meanings,
legacy verify behavior on valid readable files, metadata fidelity and worker-count
bounds. Do not claim that encoded byte bounds cap decoded image or process RSS.


## 5. Scope (in / explicitly out)

In: private bounded CLI reader and all production image reads; manifest JSON uses
its existing max_detached_manifest_bytes while sharing the reader. Out: key-file
policy, updater transport/candidate handling, carrier limits, public APIs, and global
memory accounting. Inventory all `fs::read` call sites and explain each exclusion.


## 6. Required production changes

Read through one opened handle using a fixed-size incremental buffer and at most
limit+1 bytes; detect oversize with a structured existing error. Do not reserve from
untrusted metadata length. A metadata check may reject early but must not replace the
bounded loop because a file can grow. Use checked length arithmetic and handle
Interrupted reads. For manifests map to the existing manifest-limit diagnostic rather
than inventing image semantics. Keep workers reading only their own input at dispatch.


## 7. Ordered work packages (intent, changes, acceptance evidence)

1. Inventory reads and add a private reader with small-limit unit tests; validate
   max, max+1, zero, short reads, Interrupted and read errors without giant fixtures.
2. Route protect (all modes), inspect/verify/legacy verify, and manifest image/JSON
   reads through the helper with the correct limit. Preserve magic-prefix discovery.
3. Add CLI boundary regressions and demonstrate rejection before consuming an
   oversized source beyond the sentinel, then verify normal files remain equivalent.


## 8. Failure, cancellation, restart, contention semantics

Oversize or read error closes the file and never writes that input's output. Batch
partial failures retain existing behavior. Use the same open handle throughout;
metadata races cannot cause unbounded reads. No retry loop except Interrupted and
no automatic increase in limits. Retain existing partial-success batch reporting.


## 9. Compatibility and migration

Normal-size input outputs and exit meanings remain unchanged. CLI now rejects before
full buffering, including large manifest JSON that was already outside the parser's
accepted size domain. Do not silently tighten key or update-download contracts.


## 10. Required tests

Test below/at/above limit, empty and truncated files, exact-limit EOF, injected
Interrupted/read errors, growing/unknown-length reader, and bounded sentinel reads.
Exercise single, jobs=1, jobs=2, inspect, verify, legacy verify and manifest image/JSON
routes. Use sparse files only where supported and avoid large resident allocations.
Assert no output on oversize and unchanged valid output.


## 11. Required verification commands

```bash
cargo test -p stegoeggo-cli
cargo test -p stegoeggo-cli --test cli_output_contracts
cargo test -p stegoeggo-cli --test cli_detached_verification
./scripts/check.sh
```


## 12. Documentation updates

Document pre-buffering limits in `docs/cli-usage.md`. Update `architecture/cli.md`
and `architecture/resource-limits.md` after loading the architecture review skill.
Record closure in `plans/closure/api-cli-contract/008-status.md`.


## 13. Acceptance criteria (externally observable)

Every production CLI image read and manifest JSON read is bounded during ingestion;
size failure cannot produce that file's output. Small-limit tests prove the consumed
byte bound rather than relying solely on eventual library rejection.


## 14. Stop conditions (report rather than improvise)

Stop if implementation requires changing public ResourceLimits defaults, rejecting
previously accepted key formats, modifying updater downloads, or claiming full RSS
containment. Resolve manifest error classification against existing tests first.


## 15. Closure evidence required

Record the read-call inventory and exclusions, helper byte-consumption evidence,
route/error matrix, commands/results, baseline/candidate SHAs and closure acceptance;
update registry/roadmap without marking unexecuted downstream work closed.


## 16. Handoff notes

Read `architecture/resource-limits.md` and `architecture/cli.md`; use the existing
CLI tests. This work complements per-operation limits, it does not replace them.

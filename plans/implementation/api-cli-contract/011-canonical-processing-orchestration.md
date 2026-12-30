# Api Cli Contract Milestone 011 — Canonical Processing Orchestration

Status: closed; implementation and candidate CI verified (see closure record)
Repository baseline: `a0c349707aacbad291e523f6b565a65b068df8e6`
Source roadmap: `plans/subsystems/api-cli-contract-roadmap.md#7-milestones`
Long-term requirements: `plans/000-long-term-specification.md#2-canonical-api-invariants`; `plans/000-long-term-specification.md#3-execution-invariants`
Applicable ADRs: `plans/adrs/ADR-0001-canonical-protection-request.md`; `plans/adrs/ADR-0003-byte-vs-pixel-paths.md`
Primary class: infrastructure

Implementation is integrated after the three CLI correctness dependencies. The
closure record documents equivalence, benchmark and candidate-specific CI evidence.

## 1. Objective

Remove repeated setup in the three canonical process_request_bytes entry points
while preserving their output, warnings, errors and performance characteristics.
Addresses review finding 7 (lower priority); retain the byte/pixel split.


## 2. Why this milestone is ready

The hard dependencies M007–M009 are implemented and locally verified in the same
candidate. Remote candidate-specific CI remains part of closure evidence.


## 3. Current implementation evidence

`src/lib.rs` repeats input-size checks, format detection, request resolution,
legal metadata validation, budget creation and pipeline dispatch in bytes-only,
warnings and report operations. Report mode additionally scans output metadata and
finishes resource usage. Async, Rayon, legacy and foreign frontends consume these
functions, so routing every call to full report mode could add work or alter errors.


## 4. Invariants that must not regress

One resolution and one pipeline execution per operation. Preserve early-error
precedence, seed/timestamp resolution, warning order/deduplication, resource reports,
metadata-only/JPEG fast paths, and no-extra-report-work behavior for cheap projections.
All public signatures, symbols, feature gates and legacy adapters remain available.


## 5. Scope (in / explicitly out)

In: private preparation/execution result and projection helpers, equivalence guards
and guide cross-links. Out: moving carrier algorithms, rewriting verification,
public API removal, changing pixel-path semantics, broad module decomposition,
or routing bytes-only calls through unnecessary report scans.


## 6. Required production changes

Extract shared validated preparation and a single private pipeline-execution helper.
Retain projection-specific warning/report collection behind explicit internal needs;
keep report-only metadata detection and budget finalization where required. Do not
add a public "everything result". Bindings need no API updates; verify consumers
before touching functions they call. Keep errors in their existing validation order.


## 7. Ordered work packages (intent, changes, acceptance evidence)

1. Enumerate the three call paths and freeze byte/error/
   warning/report equivalence with explicit seeds and timestamps.
2. Extract private preparation/execution and thin public projections without new
   decoding/metadata passes; review the cheap-path call graph.
3. Verify legacy/async/parallel/binding consumers, examples and targeted benchmarks;
   update docs with byte APIs first, then prepare accepted closure.


## 8. Failure, cancellation, restart, contention semantics

No persistent state or new retries/locks/queues. Failed preparation must never reach
the executor. Requests remain safe for concurrent calls as before; no cached mutable
plan, implicit timestamp reuse or seed reuse between previously separate requests.
Cancellation and worker behavior remain those of existing wrappers.


## 9. Compatibility and migration

This is private infrastructure through 0.x: no deprecations or removals. Keep the
intentional metadata-free DynamicImage path per ADR-0003; documenting that split is
appropriate, disguising it behind implicit container synthesis is not.


## 10. Required tests

Use fixed seed/timestamp cases for PNG/JPEG/WebP same-format and conversion,
metadata-only/full/tiled/seed-only, capacity degradation, invalid format/metadata,
input/dimension limits, legacy warning adapters, and report resource fields. Verify
bytes-only and warning projections do not run report-only scans. Reuse established
fixtures and meaningful regressions rather than tests of helper structure.


## 11. Required verification commands

```bash
cargo test -p stegoeggo --all-features --test request_api
cargo test -p stegoeggo --all-features --test request_aux_convergence
cargo test -p stegoeggo --all-features --test output_domain_routing
cargo test -p stegoeggo --all-features --test container_accounting
cargo test -p stegoeggo --all-features --test async_integration
cargo bench -p stegoeggo --bench bench -- --noplot metadata_only
./scripts/check.sh
```
Also run relevant C/Node/Python compatibility suites per the bindings skill for any
changed function they call. Record exact commands and downstream workflow run IDs;
root workspace tests alone do not qualify bindings.


## 12. Documentation updates

Update `docs/rust-api.md` only where examples/navigation need improvement. Update
`architecture/pipeline.md` after its review skill is loaded. No removal schedule
changes. Closure: `plans/closure/api-cli-contract/011-status.md`.


## 13. Acceptance criteria (externally observable)

Dependencies have accepted closure; one shared private preparation/execution path
serves the three projections. Stable outputs/errors/warnings/report facts and cheap
paths match baseline; relevant binding contracts pass. No user-facing capability is
claimed merely because code was deduplicated.


## 14. Stop conditions (report rather than improvise)

Stop on performance regression, new output scan on bytes-only mode, error/warning
changes, binding ABI/type drift, or temptation to remove legacy APIs. Prefer leaving
some repetition over a helper that weakens an established contract.


## 15. Closure evidence required

Record dependency closure links, candidate/base SHAs, equivalence matrix, call-graph
review, before/after targeted benchmark evidence with environment, exact root and
binding checks/results, and accepted closure. Keep implementation and closure status
distinct until all candidate-specific evidence is recorded.


## 16. Handoff notes

Read .skills/stegoeggo-conventions/SKILL.md and .skills/bindings/SKILL.md before
implementation. This optional work must not delay the high-priority CLI corrections.
